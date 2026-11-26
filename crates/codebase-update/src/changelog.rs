//! The changelog of a layer: `CHANGELOG.md` at the root of the layer (MIS-0016).
//!
//! It is an optional file of the layer format. A section starts at a line `## <version>` or
//! `## [<version>]` (what follows the version on the line, such as a date, is ignored) and runs
//! to the next line that starts with `## `, outside a fenced block.

use crate::version::release;

/// The version a heading names: `1.2.0`, `[1.2.0]`, `v1.2.0` or `[1.2.0] - 2026-03-01`.
fn heading_version(line: &str) -> Option<(u64, u64, u64)> {
    let rest = line.strip_prefix("## ")?.trim();
    let token = rest.split_whitespace().next()?;
    let token = match token.strip_prefix('[') {
        Some(inner) => inner.split(']').next()?,
        None => token,
    };
    release(token)
}

fn is_fence(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("```") || line.starts_with("~~~")
}

/// The sections of `text` whose heading is `## <version>` or `## [<version>]` with a version
/// in `(from, to]`, in file order, separated by one blank line; empty when there is none, or
/// when `from` or `to` is not a release version. Line ends are LF in the result.
#[must_use]
pub fn changelog_excerpt(text: &str, from: &str, to: &str) -> String {
    let (Some(from), Some(to)) = (release(from), release(to)) else {
        return String::new();
    };
    let mut sections: Vec<Vec<&str>> = Vec::new();
    let mut keeping = false;
    let mut fenced = false;
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if is_fence(line) {
            fenced = !fenced;
        }
        if !fenced && line.starts_with("## ") {
            keeping = heading_version(line).is_some_and(|version| version > from && version <= to);
            if keeping {
                sections.push(Vec::new());
            }
        }
        if keeping && let Some(section) = sections.last_mut() {
            section.push(line);
        }
    }
    let texts: Vec<String> = sections
        .into_iter()
        .map(|mut lines| {
            while lines.last().is_some_and(|line| line.trim().is_empty()) {
                lines.pop();
            }
            lines.join("\n")
        })
        .collect();
    if texts.is_empty() {
        String::new()
    } else {
        texts.join("\n\n") + "\n"
    }
}
