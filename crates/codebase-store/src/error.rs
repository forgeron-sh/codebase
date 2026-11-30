//! The error standard of DEC-0039 for the store: a code, what, why, how to fix, a docs link and
//! a location. Every code is described once in `docs/store.md`. An error of `codebase-fetch` or
//! `codebase-tools` keeps its own code.

use std::error::Error;
use std::fmt;
use std::path::Path;

use codebase_fetch::FetchError;
use codebase_tools::Diagnostic;

/// The error codes of this crate, `CBK-0493` onwards.
pub mod codes {
    /// The home of the store cannot be found, or is not an absolute path.
    pub const HOME: &str = "CBK-0493";
    /// A file or directory of the store cannot be read, written, renamed, removed or locked.
    pub const IO: &str = "CBK-0494";
    /// Another install of the same tool held its lock for longer than the wait allowed.
    pub const LOCK_TIMEOUT: &str = "CBK-0495";
    /// Offline, and the archive of the tool is not among the kept downloads.
    pub const OFFLINE_MISSING: &str = "CBK-0496";
    /// The tool is not installed in the store.
    pub const NOT_INSTALLED: &str = "CBK-0497";
    /// A tool name, version, platform or lock entry that cannot name a place in the store.
    pub const INVALID_INPUT: &str = "CBK-0498";
    /// The archive holds the name of the marker of a complete install at its root.
    pub const RESERVED_NAME: &str = "CBK-0499";
    /// A version that is not exact and cannot be resolved: an alias, a range, or `latest` for
    /// a source this version does not resolve.
    pub const VERSION_NOT_EXACT: &str = "CBK-0500";
    /// The answer of the releases API cannot be read, or its tag is not one of the manifest.
    pub const RELEASE_UNREADABLE: &str = "CBK-0501";
    /// The repository has no release that is neither a draft nor a prerelease.
    pub const NO_RELEASE: &str = "CBK-0502";
    /// The releases API refused the request because of its rate limit.
    pub const RATE_LIMITED: &str = "CBK-0503";
    /// This system is not one of the platforms of the tools.
    pub const UNKNOWN_PLATFORM: &str = "CBK-0504";
    /// The manifest of a tool of the contract is not in `tools/<name>.toml`.
    pub const NO_MANIFEST: &str = "CBK-0505";
    /// `codebase.toml` cannot take the pin of the tool without being rewritten.
    pub const CONTRACT_EDIT: &str = "CBK-0506";

    /// Every code of this crate, in order.
    pub const ALL: [&str; 14] = [
        HOME,
        IO,
        LOCK_TIMEOUT,
        OFFLINE_MISSING,
        NOT_INSTALLED,
        INVALID_INPUT,
        RESERVED_NAME,
        VERSION_NOT_EXACT,
        RELEASE_UNREADABLE,
        NO_RELEASE,
        RATE_LIMITED,
        UNKNOWN_PLATFORM,
        NO_MANIFEST,
        CONTRACT_EDIT,
    ];
}

/// An error of the store: a [`Diagnostic`] of DEC-0039. Its location is a path relative to the
/// home of the store, or the URL of a download: never an absolute path of the machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreError(Box<Diagnostic>);

impl StoreError {
    pub(crate) fn new(
        code: &'static str,
        what: impl Into<String>,
        why: impl Into<String>,
        fix: impl Into<String>,
        location: impl Into<String>,
        key: impl Into<String>,
    ) -> Self {
        Self(Box::new(Diagnostic::new(
            code, what, why, fix, location, key, None,
        )))
    }

    /// An error a caller of the store made with its own code, for a function of the store that
    /// takes a fallible step of the caller (the listing of the tags of `latest_in_tags`).
    #[must_use]
    pub fn from_diagnostic(diagnostic: Diagnostic) -> Self {
        Self(Box::new(diagnostic))
    }

    /// An error of `codebase-fetch`, with every mention of `home` taken out of its text so that
    /// the paths it names are relative to the home.
    pub(crate) fn from_fetch(error: &FetchError, home: &Path) -> Self {
        Self::relative(error.diagnostic().clone(), home)
    }

    /// An error of `codebase-tools` (a manifest or a version it refuses), with its own code.
    pub(crate) fn from_tools(diagnostic: &Diagnostic, home: &Path) -> Self {
        Self::relative(diagnostic.clone(), home)
    }

    fn relative(mut diagnostic: Diagnostic, home: &Path) -> Self {
        let shown = home.display().to_string();
        if !shown.is_empty() {
            for text in [
                &mut diagnostic.what,
                &mut diagnostic.manifest,
                &mut diagnostic.key,
            ] {
                for prefix in [
                    format!("{shown}{}", std::path::MAIN_SEPARATOR),
                    format!("{shown}/"),
                ] {
                    *text = text.replace(&prefix, "");
                }
                *text = text.replace(&shown, "");
            }
        }
        Self(Box::new(diagnostic))
    }

    /// `CBK-04xx`.
    #[must_use]
    pub fn code(&self) -> &'static str {
        self.0.code
    }

    /// The full diagnostic.
    #[must_use]
    pub fn diagnostic(&self) -> &Diagnostic {
        &self.0
    }

    /// The text for a terminal (see [`Diagnostic::render`]).
    #[must_use]
    pub fn render(&self) -> String {
        self.0.render()
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.render())
    }
}

impl Error for StoreError {}

/// A path of the store as it is shown: relative to the home, `/`-separated.
pub(crate) fn shown(home: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(home).unwrap_or(path);
    let parts: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.join("/")
}

/// A file operation of the store that failed.
pub(crate) fn io_error(
    home: &Path,
    action: &str,
    path: &Path,
    error: &std::io::Error,
) -> StoreError {
    let place = shown(home, path);
    StoreError::new(
        codes::IO,
        format!("cannot {action} `{place}` in the tool store: {error}"),
        "an install writes the tools, the kept downloads and the locks under the home of the store",
        "check the permissions and the free space of the home of the store (`CODEBASE_HOME`), then try again",
        place,
        "",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_of_codebase_fetch_loses_the_home_from_its_paths() {
        let home = std::env::temp_dir().join("codebase-store-no-such-home");
        let file = home.join("tools").join(".downloads").join("x");
        let entry = codebase_tools::LockedPlatform::new(
            "linux-x64-gnu",
            "https://acme.example/x",
            "0".repeat(64),
            vec!["tofu".to_owned()],
        );
        let Err(error) = codebase_fetch::verify_against_lock(&file, "acme", &entry) else {
            unreachable!("a missing file was verified");
        };
        let shown = home.display().to_string();
        assert!(error.render().contains(&shown), "{}", error.render());
        let relative = StoreError::from_fetch(&error, &home);
        assert_eq!(relative.code(), error.code());
        assert!(!relative.render().contains(&shown), "{}", relative.render());
        assert!(
            relative.render().contains(".downloads"),
            "{}",
            relative.render()
        );
    }
}
