//! The latest release of a tool whose versions come from GitHub releases (design/05 section 4):
//! what `codebase tool add <name>@latest` writes and what `codebase tool outdated` compares
//! with. The answer of the releases API is read for three fields only, `tag_name`,
//! `prerelease` and `draft`. No token is read or sent: the requests are anonymous.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use codebase_fetch::{Transport, fetch_limited};
use serde_json::Value;

use crate::error::{StoreError, codes, io_error};
use crate::home::check_home;
use crate::install::Options;
use crate::layout;
use crate::tree::unique;

/// The variable that moves the base URL of the releases API.
pub const GITHUB_API_VARIABLE: &str = "CODEBASE_GITHUB_API";

/// The base URL of the releases API when nothing moves it.
pub const DEFAULT_GITHUB_API: &str = "https://api.github.com";

/// The base URL of the releases API: the argument of the command, else `CODEBASE_GITHUB_API`,
/// else [`DEFAULT_GITHUB_API`]; without a final `/`. It is checked as any URL is, when it is
/// used.
#[must_use]
pub fn github_api_from_env(argument: Option<&str>) -> String {
    let chosen = argument.map(str::to_owned).or_else(|| {
        std::env::var(GITHUB_API_VARIABLE)
            .ok()
            .filter(|value| !value.is_empty())
    });
    chosen
        .as_deref()
        .unwrap_or(DEFAULT_GITHUB_API)
        .trim_end_matches('/')
        .to_owned()
}

/// `text` with every control character (an ESC, a newline, a NUL...) written as its escape
/// `\u{..}`: a text a server sent is shown, never interpreted by the terminal.
#[must_use]
pub fn escape_control(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// An exact version (`codebase_tools::is_exact_version`) whose dot-separated parts are none
/// empty: `1.2.0.` and `1..2` name no release, and would go into a URL and a path.
#[must_use]
pub fn is_plain_version(text: &str) -> bool {
    codebase_tools::is_exact_version(text) && !text.split('.').any(str::is_empty)
}

/// Whether `build`, what follows the `+` of a version, is semantic versioning's build metadata:
/// dot-separated identifiers, none empty, each of `[0-9A-Za-z-]` (MIS-0036, NB-0049). A
/// version with other build metadata (`2.0.0+a+b`) is never `latest`: it is not a candidate of
/// `newest_release` (`json-index`, `git-tags`), and as the latest release of a
/// `github-releases` source it is refused (MIS-0038). The lock and an explicit pin do not
/// apply this rule.
pub(crate) fn is_semver_build(build: &str) -> bool {
    build.split('.').all(|identifier| {
        !identifier.is_empty()
            && identifier
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// Whether `version` has build metadata that [`is_semver_build`] refuses.
fn has_other_build(version: &str) -> bool {
    version
        .split_once('+')
        .is_some_and(|(_, build)| !is_semver_build(build))
}

/// The latest release of a repository, as the manifest names its versions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// The tag, as the API gave it: `v1.3.0`.
    pub tag: String,
    /// The version the manifest's `tag` template reads in it: `1.3.0`.
    pub version: String,
}

/// The latest release of `repo` (`owner/name`) that is neither a draft nor a prerelease,
/// asked of `<api>/repos/<repo>/releases/latest`, with the version read from its tag by the
/// manifest's `tag` template (`v{version}`). The answer is written in a temporary name of
/// `tools/.downloads/` and removed before the call returns.
///
/// # Errors
///
/// The repository is not `owner/name`, or the answer cannot be read or names a tag that is not
/// one of the template ([`codes::RELEASE_UNREADABLE`]); the repository has no such release, or
/// the version of its latest release has build metadata that is not semantic versioning's
/// (`v2.0.0+a+b`, `is_semver_build`; [`codes::NO_RELEASE`]); the rate limit of the API is
/// reached ([`codes::RATE_LIMITED`]); the request fails (the code of `codebase-fetch`; offline,
/// its code of the network that is off).
pub fn latest_release(
    home: &Path,
    api: &str,
    repo: &str,
    tag_template: &str,
    transport: &dyn Transport,
    options: &Options,
) -> Result<Release, StoreError> {
    check_home(home)?;
    if !is_repo(repo) {
        return Err(unreadable(
            repo,
            format!("`{repo}` is not a GitHub repository written `owner/name`"),
        ));
    }
    let url = format!("{}/repos/{repo}/releases/latest", api.trim_end_matches('/'));
    let scratch = layout::downloads(home).join(unique("tmp-api-"));
    let fetch_options = codebase_fetch::Options {
        limits: options.limits.clone(),
        offline: options.offline,
    };
    let fetched = fetch_limited(
        &url,
        &scratch,
        &fetch_options,
        transport,
        options.limits.max_checksums_bytes,
        "max_checksums_bytes",
    );
    let bytes = fetched
        .map_err(|error| request_failed(&error, home, repo))
        .and_then(|file| fs::read(&file.path).map_err(|e| io_error(home, "read", &file.path, &e)));
    if scratch.exists() {
        drop(fs::remove_dir_all(&scratch));
    }
    let tag = tag_of(&bytes?, repo)?;
    let version = version_of(&tag, tag_template).ok_or_else(|| {
        unreadable(
            repo,
            format!(
                "the latest release of `{repo}` is tagged `{}`, which is not a tag `{tag_template}` of the manifest",
                escape_control(&tag)
            ),
        )
    })?;
    if has_other_build(&version) {
        // No other release to fall back on: the API names one.
        return Err(StoreError::new(
            codes::NO_RELEASE,
            format!(
                "the latest release of `{repo}`, `{}`, has build metadata that is not semantic versioning's",
                escape_control(&tag)
            ),
            "`latest` is the newest release that is neither a draft nor a prerelease, and whose build metadata (`+...`), if any, is semantic versioning's: dot-separated identifiers, none empty, each of `[0-9A-Za-z-]`",
            "pin an exact version",
            repo,
            "versions.repo",
        ));
    }
    Ok(Release { tag, version })
}

/// How long [`latest_release_cached`] keeps an answer: 24 hours (design/05 section 4).
pub const RELEASE_CACHE_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// [`latest_release`], from an answer kept under `cache/releases/` of the home when it is
/// younger than `max_age`, and keeping the answer it asks for. The second value says whether
/// the answer came from the cache. Offline, a kept answer is used and no other is asked for.
/// A kept answer that cannot be read, or one dated in the future, is asked for again; an
/// answer that cannot be kept is not an error.
///
/// # Errors
///
/// Those of [`latest_release`].
pub fn latest_release_cached(
    home: &Path,
    api: &str,
    repo: &str,
    tag_template: &str,
    transport: &dyn Transport,
    options: &Options,
    max_age: Duration,
) -> Result<(Release, bool), StoreError> {
    check_home(home)?;
    let api = api.trim_end_matches('/');
    let file = cache_file(home, api, repo);
    let now = now();
    if let Some(tag) = kept(&file, now, max_age) {
        // The template may have changed since: the version is read from the tag again. A tag
        // `latest_release` would refuse is not used.
        if let Some(version) = version_of(&tag, tag_template).filter(|v| !has_other_build(v)) {
            return Ok((Release { tag, version }, true));
        }
    }
    let release = latest_release(home, api, repo, tag_template, transport, options)?;
    keep(&file, now, &release.tag);
    Ok((release, false))
}

/// `cache/releases/<sha256 of the base URL and the repository>`.
fn cache_file(home: &Path, api: &str, repo: &str) -> PathBuf {
    cache_path(home, &format!("{api}\n{repo}"))
}

/// `cache/releases/<sha256 of key>`: the one place of the answers of every source of versions.
pub(crate) fn cache_path(home: &Path, key: &str) -> PathBuf {
    let digest = codebase_tools::manifest_digest(key.as_bytes());
    let name = digest.strip_prefix("sha256:").unwrap_or(&digest).to_owned();
    home.join("cache").join("releases").join(name)
}

/// Seconds since the Unix epoch.
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// The tag kept in `file`, when it was kept less than `max_age` before `now`.
pub(crate) fn kept(file: &Path, now: u64, max_age: Duration) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    let mut lines = text.lines();
    let at: u64 = lines.next()?.parse().ok()?;
    let tag = lines.next()?.to_owned();
    let young = at <= now && now - at < max_age.as_secs();
    (young && !tag.is_empty() && lines.next().is_none()).then_some(tag)
}

/// Keeps the answer, written under a temporary name and renamed, so that a reader never sees
/// half of it. A failure leaves the cache as it was: the next run asks again.
pub(crate) fn keep(file: &Path, now: u64, tag: &str) {
    let Some(dir) = file.parent() else {
        return;
    };
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let temporary = dir.join(unique("tmp-"));
    if fs::write(&temporary, format!("{now}\n{tag}\n")).is_err()
        || fs::rename(&temporary, file).is_err()
    {
        drop(fs::remove_file(&temporary));
    }
}

/// `owner/name`, each part a plain name.
fn is_repo(repo: &str) -> bool {
    let plain = |part: &str| {
        !part.is_empty()
            && !part.chars().all(|c| c == '.')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    matches!(repo.split_once('/'), Some((owner, name)) if plain(owner) && plain(name))
}

fn request_failed(error: &codebase_fetch::FetchError, home: &Path, repo: &str) -> StoreError {
    match error.http_status() {
        Some(404) => StoreError::new(
            codes::NO_RELEASE,
            format!("`{repo}` has no release that is neither a draft nor a prerelease"),
            "`latest` is the newest release that is neither a draft nor a prerelease",
            "check `versions.repo` of the manifest, or pin an exact version",
            repo,
            "versions.repo",
        ),
        Some(status @ (403 | 429)) => StoreError::new(
            codes::RATE_LIMITED,
            format!(
                "the releases API refused the request for `{repo}` (status {status}): the rate limit of anonymous requests is reached"
            ),
            "the releases API is asked without a token, and limits the requests of an address",
            "wait until the limit resets, or pin an exact version",
            repo,
            "versions.repo",
        ),
        Some(_) | None => StoreError::from_fetch(error, home),
    }
}

fn unreadable(repo: &str, what: String) -> StoreError {
    StoreError::new(
        codes::RELEASE_UNREADABLE,
        what,
        "the version of `latest` is read from the `tag_name` of the release the API names, with the `tag` of the manifest",
        "check `versions.repo` and `versions.tag` of the manifest, or pin an exact version",
        repo,
        "versions",
    )
}

/// The tag of the answer, which must be a release that is neither a draft nor a prerelease.
fn tag_of(bytes: &[u8], repo: &str) -> Result<String, StoreError> {
    let value: Value = serde_json::from_slice(bytes).map_err(|error| {
        unreadable(
            repo,
            format!(
                "the answer of the releases API for `{repo}` is not JSON: {}",
                escape_control(&error.to_string())
            ),
        )
    })?;
    let field = |name: &str| value.get(name);
    let missing = |name: &str, kind: &str| {
        unreadable(
            repo,
            format!("the answer of the releases API for `{repo}` has no {kind} `{name}`"),
        )
    };
    let tag = field("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| missing("tag_name", "string"))?;
    let prerelease = field("prerelease")
        .and_then(Value::as_bool)
        .ok_or_else(|| missing("prerelease", "boolean"))?;
    let draft = field("draft")
        .and_then(Value::as_bool)
        .ok_or_else(|| missing("draft", "boolean"))?;
    if prerelease || draft {
        let kind = if draft { "a draft" } else { "a prerelease" };
        return Err(StoreError::new(
            codes::NO_RELEASE,
            format!(
                "the latest release of `{repo}`, `{}`, is {kind}",
                escape_control(tag)
            ),
            "`latest` is the newest release that is neither a draft nor a prerelease",
            "pin an exact version",
            repo,
            "versions.repo",
        ));
    }
    Ok(tag.to_owned())
}

/// The version that the template `prefix{version}suffix` reads in `tag`, when it is an exact
/// version.
fn version_of(tag: &str, template: &str) -> Option<String> {
    let (prefix, suffix) = template.split_once("{version}")?;
    let version = tag.strip_prefix(prefix)?.strip_suffix(suffix)?;
    is_plain_version(version).then(|| version.to_owned())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        Options, cache_file, escape_control, is_plain_version, is_repo, keep, kept,
        latest_release_cached, now, tag_of, version_of,
    };

    #[test]
    fn control_characters_are_escaped_and_versions_have_no_empty_part() {
        assert_eq!(
            escape_control("v1\u{1b}[31m\nx\u{0}"),
            "v1\\u{1b}[31m\\u{a}x\\u{0}"
        );
        assert_eq!(escape_control("plain é"), "plain é");
        for bad in ["1.2.0.", "1..2", ".1", "1.2 ", ""] {
            assert!(!is_plain_version(bad), "{bad:?}");
        }
        assert!(is_plain_version("1.2.0-rc.1"));
    }

    #[test]
    fn the_version_is_what_the_template_leaves_of_the_tag() {
        assert_eq!(version_of("v1.3.0", "v{version}").as_deref(), Some("1.3.0"));
        assert_eq!(version_of("1.3.0", "{version}").as_deref(), Some("1.3.0"));
        assert_eq!(
            version_of("acme-1.3.0-final", "acme-{version}-final").as_deref(),
            Some("1.3.0")
        );
        assert_eq!(version_of("1.3.0", "v{version}"), None);
        assert_eq!(version_of("v", "v{version}"), None);
        assert_eq!(version_of("vnext", "v{version}"), None);
        assert_eq!(version_of("v1.3.0", "v"), None);
    }

    #[test]
    fn a_kept_answer_is_used_while_it_is_young() {
        let dir = std::env::temp_dir().join(format!("cbk-releases-{}", std::process::id()));
        drop(std::fs::create_dir_all(&dir));
        let file = dir.join("kept");
        let day = Duration::from_secs(86_400);
        assert!(std::fs::write(&file, "1000\nv1.3.0\n").is_ok());
        assert_eq!(kept(&file, 1000, day).as_deref(), Some("v1.3.0"));
        assert_eq!(kept(&file, 1000 + 86_399, day).as_deref(), Some("v1.3.0"));
        assert_eq!(kept(&file, 1000 + 86_400, day), None);
        assert_eq!(kept(&file, 999, day), None, "dated in the future");
        for broken in ["", "x\nv1\n", "1000\n", "1000\nv1\nmore\n"] {
            assert!(std::fs::write(&file, broken).is_ok());
            assert_eq!(kept(&file, 1000, day), None, "{broken:?}");
        }
        assert_eq!(kept(&dir.join("absent"), 1000, day), None);
        drop(std::fs::remove_dir_all(&dir));
    }

    /// MIS-0038 J2: a kept tag whose version has build metadata that is not semantic
    /// versioning's (`v2.0.0+a+b`) is not used: offline, the answer is asked for again and the
    /// network is off. A kept `v1.0.0+build.7` is still used, read as `1.0.0+build.7`.
    #[test]
    fn a_kept_tag_with_build_metadata_outside_semver_is_not_used() {
        let home = std::env::temp_dir().join(format!("cbk-releases-build-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&home));
        let api = "https://api.acme.example";
        let repo = "acme/acme";
        let offline = Options {
            offline: true,
            ..Options::default()
        };
        let transport = codebase_fetch::HttpTransport::new();
        let day = Duration::from_secs(86_400);
        keep(&cache_file(&home, api, repo), now(), "v2.0.0+a+b");
        let refused =
            latest_release_cached(&home, api, repo, "v{version}", &transport, &offline, day);
        assert_eq!(
            refused.err().map(|e| e.code()),
            Some(codebase_fetch::codes::OFFLINE)
        );
        keep(&cache_file(&home, api, repo), now(), "v1.0.0+build.7");
        let used = latest_release_cached(&home, api, repo, "v{version}", &transport, &offline, day);
        assert_eq!(
            used.ok().map(|(r, cached)| (r.tag, r.version, cached)),
            Some((
                "v1.0.0+build.7".to_owned(),
                "1.0.0+build.7".to_owned(),
                true
            ))
        );
        drop(std::fs::remove_dir_all(&home));
    }

    #[test]
    fn a_repository_is_owner_slash_name() {
        assert!(is_repo("acme/acme"));
        assert!(is_repo("acme-org/acme.cli"));
        assert!(!is_repo("acme"));
        assert!(!is_repo("acme/acme/x"));
        assert!(!is_repo("/acme"));
        assert!(!is_repo("acme/../x"));
        assert!(!is_repo("acme/.."));
        assert!(!is_repo("./acme"));
        assert!(!is_repo("acme/a?b"));
    }

    #[test]
    fn only_three_fields_of_the_answer_are_read() {
        let answer = br#"{"tag_name":"v1.3.0","prerelease":false,"draft":false}"#;
        assert_eq!(tag_of(answer, "acme/acme").ok().as_deref(), Some("v1.3.0"));
        for (answer, code) in [
            (
                &br#"{"tag_name":"v1","prerelease":true,"draft":false}"#[..],
                "CBK-0502",
            ),
            (
                &br#"{"tag_name":"v1","prerelease":false,"draft":true}"#[..],
                "CBK-0502",
            ),
            (&br#"{"tag_name":"v1","draft":false}"#[..], "CBK-0501"),
            (
                &br#"{"tag_name":1,"prerelease":false,"draft":false}"#[..],
                "CBK-0501",
            ),
            (&b"not json"[..], "CBK-0501"),
        ] {
            assert_eq!(
                tag_of(answer, "acme/acme").err().map(|e| e.code()),
                Some(code)
            );
        }
    }
}
