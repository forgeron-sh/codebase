//! `latest` for the sources of versions other than GitHub releases (design/05 section 4,
//! MIS-0031): a JSON index (`json-index`, Node's `index.json`) and the tags of a git repository
//! (`git-tags`). One rule says which version is the latest, whatever the source
//! ([`newest_release`], `docs/tools.md`).

use std::path::Path;
use std::time::Duration;

use codebase_fetch::Transport;

use crate::error::StoreError;
use crate::install::Options;
use crate::releases::Release;

/// The size an index may have: Node's `index.json` was about 0.3 MB on 2026-11-30.
pub const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;

/// The newest release among `names`, by the rule of `docs/tools.md`.
#[must_use]
pub fn newest_release<'a>(
    names: impl IntoIterator<Item = &'a str>,
    template: Option<&str>,
) -> Option<Release> {
    drop(names.into_iter());
    drop(template);
    None
}

/// The latest release of a JSON index, and how many of its entries had no string version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexAnswer {
    pub release: Release,
    pub skipped: usize,
}

/// The latest release listed by the JSON index at `url`.
///
/// # Errors
///
/// Not written yet.
pub fn latest_in_index(
    home: &Path,
    url: &str,
    path: &str,
    transport: &dyn Transport,
    options: &Options,
) -> Result<IndexAnswer, StoreError> {
    drop((home, path, transport, options));
    Err(not_yet(url))
}

/// [`latest_in_index`], from a kept answer.
///
/// # Errors
///
/// Not written yet.
pub fn latest_in_index_cached(
    home: &Path,
    url: &str,
    path: &str,
    transport: &dyn Transport,
    options: &Options,
    max_age: Duration,
) -> Result<(Release, bool), StoreError> {
    drop(max_age);
    latest_in_index(home, url, path, transport, options).map(|answer| (answer.release, false))
}

fn read_index(bytes: &[u8], url: &str, path: &str) -> Result<IndexAnswer, StoreError> {
    drop((bytes, path));
    Err(not_yet(url))
}

fn not_yet(url: &str) -> StoreError {
    StoreError::new(
        crate::error::codes::VERSION_NOT_EXACT,
        format!("`latest` of {url} is not resolved yet"),
        "",
        "",
        url,
        "",
    )
}

#[cfg(test)]
mod tests {
    use super::{newest_release, read_index};

    fn newest(names: &[&str], template: Option<&str>) -> Option<(String, String)> {
        newest_release(names.iter().copied(), template).map(|r| (r.tag, r.version))
    }

    fn pair(tag: &str, version: &str) -> Option<(String, String)> {
        Some((tag.to_owned(), version.to_owned()))
    }

    #[test]
    fn the_newest_stable_version_wins_whatever_the_order_of_the_source() {
        let names = [
            "v27.0.0-alpha.0.2.0",
            "v26.0.0-rc.1",
            "v25.2.0",
            "v24.22.3",
            "v25.10.0",
            "v25.9.1",
        ];
        assert_eq!(newest(&names, None), pair("v25.10.0", "25.10.0"));
        // Numbers are compared as numbers, not as text.
        assert_eq!(
            newest(&["1.9.0", "1.10.0", "1.2.0"], None),
            pair("1.10.0", "1.10.0")
        );
        assert_eq!(newest(&["9.0.0", "10.0.0"], None), pair("10.0.0", "10.0.0"));
    }

    #[test]
    fn a_leading_v_is_removed_and_nothing_else_is_rewritten() {
        assert_eq!(newest(&["v1.2.3"], None), pair("v1.2.3", "1.2.3"));
        assert_eq!(newest(&["1.2.3"], None), pair("1.2.3", "1.2.3"));
        for not_a_release in [
            "V1.2.3",
            "vv1.2.3",
            "release-1.2.3",
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.02.3",
            "1.2.x",
            "1..2",
            "1.2.3.",
            "latest",
            "",
            "v",
        ] {
            assert_eq!(newest(&[not_a_release], None), None, "{not_a_release:?}");
        }
    }

    #[test]
    fn a_pre_release_is_never_chosen() {
        assert_eq!(
            newest(&["2.0.0-rc.1", "2.0.0-alpha", "1.9.9"], None),
            pair("1.9.9", "1.9.9")
        );
        // A `-` after the core numbers, in the build metadata too, is not a release.
        assert_eq!(
            newest(&["2.0.0+build-1", "1.0.0"], None),
            pair("1.0.0", "1.0.0")
        );
        assert_eq!(newest(&["v2.0.0-rc.1", "v2.0.0-beta"], None), None);
    }

    #[test]
    fn build_metadata_is_ignored_for_order_and_loses_to_the_same_version_without_it() {
        assert_eq!(
            newest(&["1.2.3+b.2", "1.2.3", "1.2.3+b.1"], None),
            pair("1.2.3", "1.2.3")
        );
        assert_eq!(
            newest(&["1.2.3", "1.2.3+b.1"], None),
            pair("1.2.3", "1.2.3")
        );
        // A higher version with build metadata beats a lower one without.
        assert_eq!(
            newest(&["1.2.3", "1.2.4+b.1"], None),
            pair("1.2.4+b.1", "1.2.4+b.1")
        );
        // Between two equal versions that both have it, the first by byte order: the choice
        // does not depend on the order of the source.
        assert_eq!(
            newest(&["1.2.3+b.2", "1.2.3+b.1"], None),
            pair("1.2.3+b.1", "1.2.3+b.1")
        );
        assert_eq!(
            newest(&["1.2.3+b.1", "1.2.3+b.2"], None),
            pair("1.2.3+b.1", "1.2.3+b.1")
        );
    }

    #[test]
    fn an_empty_or_all_pre_release_source_has_no_latest() {
        assert_eq!(newest(&[], None), None);
        assert_eq!(
            newest(&["1.0.0-rc.1", "v2.0.0-alpha.1", "next"], None),
            None
        );
    }

    #[test]
    fn a_template_keeps_only_its_own_tags() {
        let tags = [
            "bun-v1.1.0",
            "bun-v1.2.0",
            "bun-v1.3.0-canary.1",
            "v9.9.9",
            "9.9.9",
            "bun-v1.2.0^{}",
            "bun-1.5.0",
        ];
        assert_eq!(
            newest(&tags, Some("bun-v{version}")),
            pair("bun-v1.2.0", "1.2.0")
        );
        assert_eq!(
            newest(&["acme-1.0.0-final"], Some("acme-{version}-final")),
            pair("acme-1.0.0-final", "1.0.0")
        );
        assert_eq!(newest(&tags, Some("none-{version}")), None);
        // A template without `{version}` matches nothing.
        assert_eq!(newest(&tags, Some("bun-v")), None);
    }

    #[test]
    fn an_index_is_an_array_of_objects_whose_key_holds_the_version() {
        let index = br#"[
            {"version": "v3.0.0-alpha.1", "lts": false},
            {"version": "v2.10.0+build.7"},
            {"version": "v2.10.0"},
            {"date": "2026-11-30"},
            {"version": 2},
            {"version": "v2.9.1", "lts": "Argon"},
            {"version": null}
        ]"#;
        let Ok(answer) = read_index(index, "https://acme.example/index.json", "version") else {
            panic!("the index was not read");
        };
        assert_eq!(answer.release.tag, "v2.10.0");
        assert_eq!(answer.release.version, "2.10.0");
        assert_eq!(
            answer.skipped, 3,
            "a missing key or a value that is not a string"
        );
        // The key is a name, not a path: a dotted name is looked up as it is written.
        let dotted = br#"[{"a": {"b": "1.0.0"}, "a.b": "2.0.0"}]"#;
        let read = read_index(dotted, "https://acme.example/i.json", "a.b");
        assert_eq!(
            read.ok().map(|a| a.release.version),
            Some("2.0.0".to_owned())
        );
    }

    #[test]
    fn an_index_that_is_not_an_array_of_objects_or_has_no_release_is_an_error_naming_it() {
        let url = "https://acme.example/index.json";
        for (bytes, code) in [
            (&b"{}"[..], "CBK-0501"),
            (&b"not json"[..], "CBK-0501"),
            (&b"[1, 2]"[..], "CBK-0501"),
            (&br#"[{"version": "1.0.0"}, "2.0.0"]"#[..], "CBK-0501"),
            (&b"[]"[..], "CBK-0502"),
            (
                &br#"[{"version": "v1.0.0-rc.1"}, {"version": "2.0.0-alpha"}]"#[..],
                "CBK-0502",
            ),
            (&br#"[{"other": "1.0.0"}]"#[..], "CBK-0502"),
        ] {
            let Err(error) = read_index(bytes, url, "version") else {
                panic!("{:?} was read", String::from_utf8_lossy(bytes));
            };
            assert_eq!(error.code(), code, "{}", error.render());
            assert!(error.diagnostic().what.contains(url), "{}", error.render());
        }
    }
}
