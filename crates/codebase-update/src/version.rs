//! Release tags: `X.Y.Z` or `vX.Y.Z`. A tag with a pre-release or build part, or that is not
//! three numbers, is not a release. (The semver code of `codebase-ecosystems` is for
//! version requirements and this crate may not depend on it, `deny.toml`.)

use codebase_template::{LayerSource, TemplateError, codes};

use crate::Result;

/// The numbers of a release tag.
pub(crate) fn release(tag: &str) -> Option<(u64, u64, u64)> {
    let text = tag.strip_prefix('v').unwrap_or(tag);
    let mut parts = text.split('.');
    let mut number = || -> Option<u64> {
        let part = parts.next()?;
        let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if !digits || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        part.parse().ok()
    };
    let version = (number()?, number()?, number()?);
    if parts.next().is_some() {
        return None;
    }
    Some(version)
}

/// Whether `tag` is a release tag: `X.Y.Z` or `vX.Y.Z`.
#[must_use]
pub fn is_release_tag(tag: &str) -> bool {
    release(tag).is_some()
}

/// The highest release tag among `tags` (the names of the tags of the source's repository).
///
/// # Errors
///
/// No tag is a release (`CBK-0407`); the message names the source.
pub fn latest_tag(source: &LayerSource, tags: &[String]) -> Result<String> {
    tags.iter()
        .filter_map(|tag| release(tag).map(|version| (version, tag)))
        .max()
        .map(|(_, tag)| tag.clone())
        .ok_or_else(|| {
            TemplateError::new(
                codes::SOURCE,
                format!("`{source}` has no release tag, so its latest version is unknown"),
                "the latest version of a layer is its highest `X.Y.Z` or `vX.Y.Z` tag; tags with a pre-release or build part are ignored",
                "tag a release in the repository, or name a version with `<layer>@<tag>`",
            )
        })
}

#[cfg(test)]
mod tests {
    use super::release;

    #[test]
    fn what_is_a_release() {
        assert_eq!(release("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(release("1.2.3"), Some((1, 2, 3)));
        assert_eq!(release("v0.0.0"), Some((0, 0, 0)));
        for no in [
            "1.2",
            "1.2.3.4",
            "v1.2.3-rc.1",
            "1.2.3+b",
            "01.2.3",
            "v",
            "latest",
            "1.2.x",
            "",
        ] {
            assert_eq!(release(no), None, "{no}");
        }
    }
}
