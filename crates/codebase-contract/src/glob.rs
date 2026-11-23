//! Do two path globs match a common path? Used to refuse overlapping kinds.
//!
//! Exact for globs made of literal segments and one `*` per segment, and for `**`
//! segments; a segment with several stars is compared by its first prefix and last suffix,
//! which can only report an overlap that does not exist, never miss one.

/// Whether some path matches both globs.
pub(crate) fn overlap(a: &str, b: &str) -> bool {
    let a: Vec<&str> = segments(a);
    let b: Vec<&str> = segments(b);
    segments_overlap(&a, &b)
}

fn segments(glob: &str) -> Vec<&str> {
    glob.trim_start_matches("./")
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect()
}

fn segments_overlap(a: &[&str], b: &[&str]) -> bool {
    match (a.split_first(), b.split_first()) {
        (None, None) => true,
        (Some((first, rest)), _) if *first == "**" => {
            segments_overlap(rest, b)
                || b.split_first()
                    .is_some_and(|(_, tail)| segments_overlap(a, tail))
        }
        (_, Some((first, rest))) if *first == "**" => {
            segments_overlap(a, rest)
                || a.split_first()
                    .is_some_and(|(_, tail)| segments_overlap(tail, b))
        }
        (Some((x, a_rest)), Some((y, b_rest))) => {
            segment_overlap(x, y) && segments_overlap(a_rest, b_rest)
        }
        (None, Some(_)) | (Some(_), None) => false,
    }
}

fn segment_overlap(a: &str, b: &str) -> bool {
    match (a.contains('*'), b.contains('*')) {
        (false, false) => a == b,
        (true, false) => matches(a, b),
        (false, true) => matches(b, a),
        (true, true) => {
            let (a_head, a_tail) = ends(a);
            let (b_head, b_tail) = ends(b);
            (a_head.starts_with(b_head) || b_head.starts_with(a_head))
                && (a_tail.ends_with(b_tail) || b_tail.ends_with(a_tail))
        }
    }
}

/// The text before the first `*` and after the last one.
fn ends(pattern: &str) -> (&str, &str) {
    let head = pattern.split('*').next().unwrap_or("");
    let tail = pattern.rsplit('*').next().unwrap_or("");
    (head, tail)
}

/// Whether `text` matches `pattern`, where `*` matches any run of characters.
fn matches(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((head, rest)) => {
            let Some(after) = text.strip_prefix(head) else {
                return false;
            };
            if rest.is_empty() {
                return true;
            }
            after
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(after.len()))
                .any(|i| after.get(i..).is_some_and(|tail| matches(rest, tail)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::overlap;

    #[test]
    fn literals_and_stars() {
        assert!(overlap("apps/*", "apps/web"));
        assert!(overlap("apps/web", "apps/*"));
        assert!(!overlap("apps/*", "packages/*"));
        assert!(!overlap("crates/fonderie-*", "crates/fonderie"));
        assert!(overlap("crates/fonderie-*", "crates/*-core"));
        assert!(!overlap("crates/a-*", "crates/b-*"));
        assert!(overlap("crates", "crates"));
        assert!(!overlap("crates", "crates/x"));
    }

    #[test]
    fn double_star() {
        assert!(overlap("**", "apps/web"));
        assert!(overlap("apps/**", "apps/web/src"));
        assert!(overlap("apps/**", "apps"));
        assert!(!overlap("apps/**", "packages/x"));
    }
}
