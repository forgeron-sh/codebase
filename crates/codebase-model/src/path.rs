//! Paths and globs of the model: always relative to the root of the repository, always
//! separated by `/`, whatever the operating system.

/// The directory of a file path; `.` for a file at the root.
#[must_use]
pub fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(".", |(dir, _)| dir)
}

/// `rel` resolved against the directory `base`, without `.` and `..` segments. `None`
/// when it leaves the repository or is absolute.
#[must_use]
pub fn join(base: &str, rel: &str) -> Option<String> {
    if rel.starts_with('/') || rel.contains('\\') {
        return None;
    }
    let mut parts: Vec<&str> = base
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    })
}

/// The 1-based line of a byte offset: the number of `\n` before it, plus one. Lines end
/// with `\n` or `\r\n` alike.
#[must_use]
pub fn line_at(text: &str, offset: usize) -> u32 {
    let end = offset.min(text.len());
    let count = text
        .as_bytes()
        .iter()
        .take(end)
        .filter(|byte| **byte == b'\n')
        .count();
    u32::try_from(count + 1).unwrap_or(u32::MAX)
}

/// Whether `path` matches the glob `pattern`. `*` matches any run of characters inside one
/// segment, `?` one character, `**` any number of segments (also none). A leading `./` and
/// a trailing `/` are ignored; `.` is the root.
#[must_use]
pub fn glob_matches(pattern: &str, path: &str) -> bool {
    let pattern: Vec<&str> = segments(pattern);
    let path: Vec<&str> = segments(path);
    segments_match(&pattern, &path)
}

fn segments(text: &str) -> Vec<&str> {
    text.split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect()
}

fn segments_match(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => {
            segments_match(rest, path)
                || path
                    .split_first()
                    .is_some_and(|(_, tail)| segments_match(pattern, tail))
        }
        Some((first, rest)) => path
            .split_first()
            .is_some_and(|(head, tail)| segment_matches(first, head) && segments_match(rest, tail)),
    }
}

fn segment_matches(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    chars_match(&pattern, &text)
}

fn chars_match(pattern: &[char], text: &[char]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some(('*', rest)) => {
            chars_match(rest, text)
                || text
                    .split_first()
                    .is_some_and(|(_, tail)| chars_match(pattern, tail))
        }
        Some(('?', rest)) => text
            .split_first()
            .is_some_and(|(_, tail)| chars_match(rest, tail)),
        Some((c, rest)) => text
            .split_first()
            .is_some_and(|(t, tail)| t == c && chars_match(rest, tail)),
    }
}

#[cfg(test)]
mod tests {
    use super::{dir_of, glob_matches, join, line_at};

    #[test]
    fn globs() {
        assert!(glob_matches("apps/*", "apps/web"));
        assert!(!glob_matches("apps/*", "apps/web/src"));
        assert!(!glob_matches("apps/*", "apps"));
        assert!(glob_matches("apps/**", "apps/web/src"));
        assert!(glob_matches("apps/**", "apps"));
        assert!(glob_matches("crates/fonderie-*", "crates/fonderie-core"));
        assert!(!glob_matches("crates/fonderie-*", "crates/fonderie"));
        assert!(glob_matches("crates", "crates"));
        assert!(glob_matches("./crates/", "crates"));
        assert!(glob_matches(".", "."));
        assert!(glob_matches("a?c", "abc"));
        assert!(glob_matches("**/x", "x"));
        assert!(glob_matches("**/x", "a/b/x"));
    }

    #[test]
    fn paths() {
        assert_eq!(dir_of("a/b/c.json"), "a/b");
        assert_eq!(dir_of("c.json"), ".");
        assert_eq!(
            join("apps/web", "../../packages/x").as_deref(),
            Some("packages/x")
        );
        assert_eq!(join(".", "crates/a").as_deref(), Some("crates/a"));
        assert_eq!(join("a", "..").as_deref(), Some("."));
        assert_eq!(join("a", "../.."), None);
        assert_eq!(join("a", "/etc"), None);
    }

    #[test]
    fn lines() {
        assert_eq!(line_at("a\nb\nc", 0), 1);
        assert_eq!(line_at("a\nb\nc", 2), 2);
        assert_eq!(line_at("a\r\nb\r\nc", 6), 3);
        assert_eq!(line_at("a", 99), 1);
    }
}
