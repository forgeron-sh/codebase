//! The subset of npm's semver ranges needed to tell whether a registry range of a
//! dependency is satisfied by the version of a package of the repository (`^1.2.3`, `~1.2`,
//! `>=1 <3`, `1.x`, `1.2.3 - 2.0.0`, `a || b`, `*`). It is a comparison of two strings, not
//! a resolver: no registry is involved.

use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Version {
    numbers: [u64; 3],
    pre: Vec<String>,
}

impl Version {
    fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            numbers: [major, minor, patch],
            pre: Vec::new(),
        }
    }

    fn parse(text: &str) -> Option<Self> {
        let text = text.trim().trim_start_matches(['v', '=']);
        let text = text.split_once('+').map_or(text, |(core, _)| core);
        let (core, pre) = text.split_once('-').map_or((text, ""), |(c, p)| (c, p));
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            numbers: [major, minor, patch],
            pre: if pre.is_empty() {
                Vec::new()
            } else {
                pre.split('.').map(str::to_owned).collect()
            },
        })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.numbers.cmp(&other.numbers).then_with(|| {
            match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => compare_pre(&self.pre, &other.pre),
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_pre(a: &[String], b: &[String]) -> Ordering {
    for (x, y) in a.iter().zip(b) {
        let ordering = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => x.cmp(y),
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    a.len().cmp(&b.len())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Gte,
    Gt,
    Lt,
    Lte,
    Eq,
}

type Comparator = (Op, Version);

/// A version with the parts that may be missing or wildcards.
struct Partial {
    numbers: [Option<u64>; 3],
    pre: Vec<String>,
}

fn partial(text: &str) -> Option<Partial> {
    let text = text.trim().trim_start_matches(['v', '=']);
    let text = text.split_once('+').map_or(text, |(core, _)| core);
    let (core, pre) = text.split_once('-').map_or((text, ""), |(c, p)| (c, p));
    let mut numbers = [None; 3];
    let mut count = 0;
    for (slot, part) in numbers.iter_mut().zip(core.split('.')) {
        count += 1;
        *slot = match part {
            "" => return None,
            "x" | "X" | "*" => None,
            digits => Some(digits.parse().ok()?),
        };
    }
    if core.split('.').count() > 3 || count == 0 {
        return None;
    }
    // A number after a wildcard is meaningless: `1.x.3` is `1.x`.
    let [major, minor, patch] = numbers;
    let minor = if major.is_some() { minor } else { None };
    let patch = if minor.is_some() { patch } else { None };
    Some(Partial {
        numbers: [major, minor, patch],
        pre: if pre.is_empty() {
            Vec::new()
        } else {
            pre.split('.').map(str::to_owned).collect()
        },
    })
}

fn bump(p: &Partial, level: usize) -> Version {
    // The smallest version above everything the partial denotes, at `level` 0 (major),
    // 1 (minor) or 2 (patch).
    let [major, minor, patch] = p.numbers.map(|n| n.unwrap_or(0));
    match level {
        0 => Version::new(major + 1, 0, 0),
        1 => Version::new(major, minor + 1, 0),
        _ => Version::new(major, minor, patch + 1),
    }
}

fn floor(p: &Partial) -> Version {
    let [major, minor, patch] = p.numbers.map(|n| n.unwrap_or(0));
    let mut v = Version::new(major, minor, patch);
    v.pre.clone_from(&p.pre);
    v
}

/// How many leading parts of the partial are given: 0 for `*`, 3 for `1.2.3`.
fn given(p: &Partial) -> usize {
    p.numbers.iter().take_while(|n| n.is_some()).count()
}

fn expand(op: &str, text: &str) -> Option<Vec<Comparator>> {
    let p = partial(text)?;
    let n = given(&p);
    let v = floor(&p);
    Some(match op {
        "^" => {
            if n == 0 {
                vec![]
            } else {
                let [major, minor, patch] = p.numbers.map(|x| x.unwrap_or(0));
                let upper = if major > 0 || n == 1 {
                    bump(&p, 0)
                } else if minor > 0 || n == 2 {
                    bump(&p, 1)
                } else {
                    Version::new(0, 0, patch + 1)
                };
                vec![(Op::Gte, v), (Op::Lt, upper)]
            }
        }
        "~" => {
            if n == 0 {
                vec![]
            } else {
                vec![(Op::Gte, v), (Op::Lt, bump(&p, usize::from(n > 1)))]
            }
        }
        ">=" => vec![(Op::Gte, v)],
        ">" => {
            if n == 3 {
                vec![(Op::Gt, v)]
            } else if n == 0 {
                vec![(Op::Lt, Version::new(0, 0, 0))]
            } else {
                vec![(Op::Gte, bump(&p, n - 1))]
            }
        }
        "<" => vec![(Op::Lt, v)],
        "<=" => {
            if n == 3 {
                vec![(Op::Lte, v)]
            } else if n == 0 {
                vec![]
            } else {
                vec![(Op::Lt, bump(&p, n - 1))]
            }
        }
        _ => {
            if n == 3 {
                vec![(Op::Eq, v)]
            } else if n == 0 {
                vec![]
            } else {
                vec![(Op::Gte, v), (Op::Lt, bump(&p, n - 1))]
            }
        }
    })
}

/// The comparators of one `||` alternative; `None` when it is not valid semver range syntax.
fn alternative(text: &str) -> Option<Vec<Comparator>> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    // Hyphen range: `1.2.3 - 2.3.4`.
    if let [low, "-", high] = tokens.as_slice() {
        let low = partial(low)?;
        let high = partial(high)?;
        let upper = if given(&high) == 3 {
            (Op::Lte, floor(&high))
        } else if given(&high) == 0 {
            return Some(vec![(Op::Gte, floor(&low))]);
        } else {
            (Op::Lt, bump(&high, given(&high) - 1))
        };
        return Some(vec![(Op::Gte, floor(&low)), upper]);
    }
    let mut out = Vec::new();
    let mut pending: Option<&str> = None;
    for token in tokens {
        let (op, rest) = split_op(token);
        let (op, rest) = match (pending.take(), rest.is_empty()) {
            (Some(op), false) => (op, rest),
            (None, true) => {
                pending = Some(op);
                continue;
            }
            (Some(_), true) => return None,
            (None, false) => (op, rest),
        };
        out.extend(expand(op, rest)?);
    }
    if pending.is_some() {
        return None;
    }
    Some(out)
}

fn split_op(token: &str) -> (&str, &str) {
    for op in ["^", "~", ">=", "<=", ">", "<", "="] {
        if let Some(rest) = token.strip_prefix(op) {
            return (if op == "=" { "" } else { op }, rest);
        }
    }
    ("", token)
}

fn holds(version: &Version, (op, bound): &Comparator) -> bool {
    match op {
        Op::Gte => version >= bound,
        Op::Gt => version > bound,
        Op::Lt => version < bound,
        Op::Lte => version <= bound,
        Op::Eq => version == bound,
    }
}

/// Whether `version` satisfies `range`. `None` when `range` is not a semver range (a tag
/// such as `latest`, a URL, garbage) or `version` is not a version.
pub(crate) fn satisfies(range: &str, version: &str) -> Option<bool> {
    let version = Version::parse(version)?;
    let mut any_valid = false;
    for text in range.split("||") {
        let comparators = alternative(text)?;
        any_valid = true;
        let allowed_pre = |c: &Comparator| !c.1.pre.is_empty() && c.1.numbers == version.numbers;
        let pre_ok = version.pre.is_empty() || comparators.iter().any(allowed_pre);
        if pre_ok && comparators.iter().all(|c| holds(&version, c)) {
            return Some(true);
        }
    }
    any_valid.then_some(false)
}

#[cfg(test)]
mod tests {
    use super::satisfies;

    fn yes(range: &str, version: &str) {
        assert_eq!(satisfies(range, version), Some(true), "{range} {version}");
    }

    fn no(range: &str, version: &str) {
        assert_eq!(satisfies(range, version), Some(false), "{range} {version}");
    }

    #[test]
    fn carets_and_tildes() {
        yes("^1.2.3", "1.9.0");
        no("^1.2.3", "2.0.0");
        no("^1.2.3", "1.2.2");
        yes("^0.2.3", "0.2.9");
        no("^0.2.3", "0.3.0");
        yes("^0.0.3", "0.0.3");
        no("^0.0.3", "0.0.4");
        yes("^1", "1.5.5");
        yes("^0.0", "0.0.9");
        no("^0.0", "0.1.0");
        yes("~1.2.3", "1.2.9");
        no("~1.2.3", "1.3.0");
        yes("~1.2", "1.2.7");
        yes("~1", "1.9.9");
        no("~1", "2.0.0");
    }

    #[test]
    fn comparators_and_wildcards() {
        yes("*", "5.0.0");
        yes("", "5.0.0");
        yes("x", "0.0.1");
        yes("1.x", "1.4.0");
        no("1.x", "2.0.0");
        yes("1.2.x", "1.2.5");
        yes(">=1.2.3 <2", "1.9.9");
        no(">=1.2.3 <2", "2.0.0");
        yes(">= 1.2.3", "3.0.0");
        yes(">1.2", "1.3.0");
        no(">1.2", "1.2.9");
        yes("<=1.2", "1.2.9");
        yes("=1.2.3", "1.2.3");
        yes("1.2.3", "1.2.3");
        no("1.2.3", "1.2.4");
        yes("1.2.3 - 2.3.4", "2.3.4");
        yes("1.2.3 - 2.3", "2.3.9");
        no("1.2.3 - 2.3", "2.4.0");
        yes("^1 || ^3", "3.1.0");
        no("^1 || ^3", "2.0.0");
    }

    #[test]
    fn prereleases() {
        no("^1.0.0", "1.1.0-beta.1");
        yes("^1.0.0-beta.1", "1.0.0-beta.2");
        no("*", "1.0.0-rc.1");
        yes(">=1.0.0-rc.1", "1.0.0-rc.2");
    }

    #[test]
    fn not_a_range() {
        assert_eq!(satisfies("latest", "1.0.0"), None);
        assert_eq!(satisfies("^1.0.0", "not-a-version"), None);
        assert_eq!(satisfies("github:a/b", "1.0.0"), None);
        assert_eq!(satisfies(">=", "1.0.0"), None);
    }
}
