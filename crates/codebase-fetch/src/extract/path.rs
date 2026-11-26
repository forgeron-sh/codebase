//! The paths of an archive: what is refused, how they are compared, and how they are shown.

use crate::error::{FetchError, codes};
use crate::limits::Limits;

/// A path that passed every check: its components, in order, and how to show it.
#[derive(Debug)]
pub(super) struct Parsed {
    pub comps: Vec<String>,
    /// The path as the archive spells it, safe to print.
    pub shown: String,
}

impl Parsed {
    /// The path with `/` between the components.
    pub fn joined(&self) -> String {
        self.comps.join("/")
    }
}

/// The path as the archive spells it, for a message: control characters are escaped, a very
/// long path is cut.
pub(super) fn show(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    let mut out = String::new();
    for (count, c) in text.chars().enumerate() {
        if count >= 256 {
            out.push_str("...");
            break;
        }
        if c.is_control() {
            out.push_str(&format!("\\x{:02x}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// Checks the path of an entry. `Ok(None)` is the root of the archive (`./`), which has
/// nothing to extract.
///
/// The rules of `design/07` section 6, on every platform: no NUL, no `\`, no absolute path, no
/// drive letter (and so no colon: Windows reads it as a drive or a stream), no `..`; and the
/// limits of path bytes and depth.
pub(super) fn parse(
    raw: &[u8],
    is_dir: bool,
    limits: &Limits,
    archive: &str,
) -> Result<Option<Parsed>, FetchError> {
    let shown = show(raw);
    let refuse = |code: &'static str, what: &str, why: &str, fix: &str| {
        Err(FetchError::new(
            code,
            format!("the entry `{shown}` of {archive}: {what}"),
            why,
            fix,
            archive,
            shown.as_str(),
        ))
    };
    if raw.contains(&0) {
        return refuse(
            codes::PATH_NUL,
            "its path has a NUL",
            "a NUL ends a path in C code, so the path means something else there (design/07 section 6)",
            "do not install this archive: it was made to be hostile or is corrupt",
        );
    }
    let Ok(text) = std::str::from_utf8(raw) else {
        return refuse(
            codes::PATH_INVALID,
            "its path is not valid UTF-8",
            "paths are compared and written as text, and a path that is not text is not extracted",
            "do not install this archive: a tool archive has plain names",
        );
    };
    if text.contains('\\') {
        return refuse(
            codes::PATH_BACKSLASH,
            "its path has a backslash",
            "a backslash separates directories on Windows: the path would mean something else there (design/07 section 6)",
            "do not install this archive: a tool archive uses `/` only",
        );
    }
    if text.starts_with('/') {
        return refuse(
            codes::PATH_ABSOLUTE,
            "its path is absolute",
            "an entry is written inside the destination, never at a path of its own (design/07 section 6)",
            "do not install this archive: it would write outside the destination",
        );
    }
    let mut comps = Vec::new();
    for comp in text.split('/') {
        match comp {
            "" | "." => {}
            ".." => {
                return refuse(
                    codes::PATH_PARENT,
                    "its path has a `..` component",
                    "`..` leaves the destination: this is the zip-slip attack (design/07 section 6)",
                    "do not install this archive: it would write outside the destination",
                );
            }
            other if other.contains(':') => {
                return refuse(
                    codes::PATH_DRIVE,
                    "its path has a drive letter or a colon",
                    "Windows reads `C:` as a drive and `name:stream` as a hidden stream (design/07 section 6)",
                    "do not install this archive: it would write outside the destination on Windows",
                );
            }
            other => comps.push(other.to_owned()),
        }
    }
    if comps.is_empty() {
        if is_dir && !text.is_empty() {
            return Ok(None);
        }
        return refuse(
            codes::PATH_INVALID,
            "its path is empty",
            "an entry needs a name inside the destination",
            "do not install this archive: it is corrupt or hostile",
        );
    }
    if raw.len() > limits.max_path_bytes {
        return refuse(
            codes::LIMIT_PATH,
            &format!(
                "its path has {} bytes, over the limit of {} (limit `max_path_bytes`)",
                raw.len(),
                limits.max_path_bytes
            ),
            "paths have a length limit so that a hostile archive cannot make the file system fail in odd ways",
            "raise `Limits::max_path_bytes` if the archive is trusted",
        );
    }
    if comps.len() > limits.max_depth {
        return refuse(
            codes::LIMIT_DEPTH,
            &format!(
                "its path has {} levels, over the limit of {} (limit `max_depth`)",
                comps.len(),
                limits.max_depth
            ),
            "paths have a depth limit so that a hostile archive cannot build a tree that tools cannot walk",
            "raise `Limits::max_depth` if the archive is trusted",
        );
    }
    Ok(Some(Parsed { comps, shown }))
}

/// A component as a case-insensitive file system sees it: each character upper-cased then
/// lower-cased, which folds `K` (Kelvin), the final sigma and the eszett (`ss`) with their
/// plain forms.
pub(super) fn fold(comp: &str) -> String {
    comp.chars()
        .flat_map(char::to_uppercase)
        .flat_map(char::to_lowercase)
        .collect()
}

/// The folded key of a list of components.
pub(super) fn key(comps: &[String]) -> String {
    comps
        .iter()
        .map(|comp| fold(comp))
        .collect::<Vec<_>>()
        .join("/")
}
