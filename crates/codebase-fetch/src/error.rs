//! The error standard of DEC-0039 for fetching, verifying and extracting: a code, what, why,
//! how to fix, a docs link and a location. Every code is described once in `docs/fetch.md`.

use std::error::Error;
use std::fmt;

use codebase_tools::Diagnostic;

/// The error codes of this crate, `CBK-0456` onwards.
pub mod codes {
    /// A URL that is not acceptable: not `https://`, a control character or a space, an
    /// empty host, userinfo.
    pub const URL_REFUSED: &str = "CBK-0456";
    /// `CODEBASE_OFFLINE=1`, or an offline call: no network access.
    pub const OFFLINE: &str = "CBK-0457";
    /// A redirect to a URL that is refused, or without a target.
    pub const REDIRECT_REFUSED: &str = "CBK-0458";
    /// More redirects than the limit.
    pub const TOO_MANY_REDIRECTS: &str = "CBK-0459";
    /// The connection failed: DNS, proxy, TLS, reset.
    pub const NETWORK: &str = "CBK-0460";
    /// The server answered with a status that is not a success.
    pub const HTTP_STATUS: &str = "CBK-0461";
    /// No connection within the connect timeout, or no byte within the idle timeout.
    pub const TIMEOUT: &str = "CBK-0462";
    /// The download is over the byte limit.
    pub const LIMIT_DOWNLOAD: &str = "CBK-0463";
    /// The archive has more entries than the limit.
    pub const LIMIT_ENTRIES: &str = "CBK-0464";
    /// The archive produced more bytes than the limit.
    pub const LIMIT_EXTRACTED: &str = "CBK-0465";
    /// An entry path longer than the limit.
    pub const LIMIT_PATH: &str = "CBK-0466";
    /// An entry path deeper than the limit.
    pub const LIMIT_DEPTH: &str = "CBK-0467";
    /// A file could not be read, written or removed.
    pub const IO: &str = "CBK-0468";
    /// The SHA-256 of a download is not the one of the lock.
    pub const HASH_MISMATCH: &str = "CBK-0469";
    /// A line of the checksum file is not in the `sha256sum` format.
    pub const CHECKSUMS_UNREADABLE: &str = "CBK-0470";
    /// The checksum file lacks the artifact's name, or lists it twice.
    pub const CHECKSUMS_NAME: &str = "CBK-0471";
    /// The SHA-256 of the artifact is not the one of the checksum file.
    pub const CHECKSUMS_MISMATCH: &str = "CBK-0472";
    /// The manifest has no artifact for the platform.
    pub const NO_ARTIFACT: &str = "CBK-0473";
    /// An absolute path in an archive.
    pub const PATH_ABSOLUTE: &str = "CBK-0474";
    /// A `..` component in an archive path.
    pub const PATH_PARENT: &str = "CBK-0475";
    /// A drive letter (or a colon) in an archive path.
    pub const PATH_DRIVE: &str = "CBK-0476";
    /// A backslash in an archive path.
    pub const PATH_BACKSLASH: &str = "CBK-0477";
    /// A NUL in an archive path or a link target.
    pub const PATH_NUL: &str = "CBK-0478";
    /// An archive path that is empty or not UTF-8.
    pub const PATH_INVALID: &str = "CBK-0479";
    /// Two entries whose paths differ only by case.
    pub const CASE_COLLISION: &str = "CBK-0480";
    /// A symlink whose target resolves outside the root.
    pub const LINK_OUTSIDE: &str = "CBK-0481";
    /// A hard link.
    pub const HARD_LINK: &str = "CBK-0482";
    /// A device file, FIFO, socket or other entry that is not a file, directory or symlink.
    pub const SPECIAL_FILE: &str = "CBK-0483";
    /// A setuid or setgid bit.
    pub const SETID: &str = "CBK-0484";
    /// An entry written through a symlink the archive created.
    pub const THROUGH_LINK: &str = "CBK-0485";
    /// A path listed twice with different content or kind.
    pub const DUPLICATE_ENTRY: &str = "CBK-0486";
    /// The archive cannot be read: truncated, corrupt or of an unsupported kind.
    pub const ARCHIVE_UNREADABLE: &str = "CBK-0487";
    /// `bin_path` is missing from the extracted files, or not a regular file.
    pub const BIN_MISSING: &str = "CBK-0488";
    /// The destination of an extraction is not an empty directory or an absent path.
    pub const DESTINATION: &str = "CBK-0489";
    /// An archive of a kind outside `EXTRACTABLE` (today `tar.xz`): `extract` refuses it, and
    /// `codebase tool add` and `codebase setup` refuse to lock it.
    pub const NOT_EXTRACTABLE: &str = "CBK-0490";
    /// A tar long-name, long-link or pax record over the record limit.
    pub const LIMIT_RECORD: &str = "CBK-0491";
    /// What an extraction keeps in memory about an archive is over its limit: the names and
    /// link targets (`max_names_bytes`) or a zip's central directory
    /// (`max_central_directory_bytes`).
    pub const LIMIT_INDEX: &str = "CBK-0492";

    /// Every code of this crate, in order.
    pub const ALL: [&str; 37] = [
        URL_REFUSED,
        OFFLINE,
        REDIRECT_REFUSED,
        TOO_MANY_REDIRECTS,
        NETWORK,
        HTTP_STATUS,
        TIMEOUT,
        LIMIT_DOWNLOAD,
        LIMIT_ENTRIES,
        LIMIT_EXTRACTED,
        LIMIT_PATH,
        LIMIT_DEPTH,
        IO,
        HASH_MISMATCH,
        CHECKSUMS_UNREADABLE,
        CHECKSUMS_NAME,
        CHECKSUMS_MISMATCH,
        NO_ARTIFACT,
        PATH_ABSOLUTE,
        PATH_PARENT,
        PATH_DRIVE,
        PATH_BACKSLASH,
        PATH_NUL,
        PATH_INVALID,
        CASE_COLLISION,
        LINK_OUTSIDE,
        HARD_LINK,
        SPECIAL_FILE,
        SETID,
        THROUGH_LINK,
        DUPLICATE_ENTRY,
        ARCHIVE_UNREADABLE,
        BIN_MISSING,
        DESTINATION,
        NOT_EXTRACTABLE,
        LIMIT_RECORD,
        LIMIT_INDEX,
    ];
}

/// An error of this crate: a [`Diagnostic`] of DEC-0039.
///
/// For a download or a verification, `location` is the URL or the file; for an extraction it
/// is the archive file name and `key` is the path of the entry as the archive spells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchError {
    diagnostic: Box<Diagnostic>,
    /// The status of an answer that was not a success, for [`codes::HTTP_STATUS`].
    status: Option<u16>,
}

impl FetchError {
    pub(crate) fn new(
        code: &'static str,
        what: impl Into<String>,
        why: impl Into<String>,
        fix: impl Into<String>,
        location: impl Into<String>,
        key: impl Into<String>,
    ) -> Self {
        Self {
            diagnostic: Box::new(Diagnostic::new(code, what, why, fix, location, key, None)),
            status: None,
        }
    }

    /// The same error, for an answer with `status`.
    pub(crate) fn with_status(self, status: u16) -> Self {
        Self {
            status: Some(status),
            ..self
        }
    }

    /// The HTTP status of an answer that was not a success ([`codes::HTTP_STATUS`]), so that a
    /// caller can tell a missing release (`404`) from a rate limit (`403`, `429`).
    #[must_use]
    pub fn http_status(&self) -> Option<u16> {
        self.status
    }

    /// `CBK-04xx`.
    #[must_use]
    pub fn code(&self) -> &'static str {
        self.diagnostic.code
    }

    /// The entry path of an extraction error, or the key of another one (a limit name).
    #[must_use]
    pub fn key(&self) -> &str {
        &self.diagnostic.key
    }

    /// The full diagnostic.
    #[must_use]
    pub fn diagnostic(&self) -> &Diagnostic {
        &self.diagnostic
    }

    /// The text for a terminal (see [`Diagnostic::render`]).
    #[must_use]
    pub fn render(&self) -> String {
        self.diagnostic.render()
    }
}

impl From<Box<Diagnostic>> for FetchError {
    fn from(diagnostic: Box<Diagnostic>) -> Self {
        Self {
            diagnostic,
            status: None,
        }
    }
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.diagnostic.render())
    }
}

impl Error for FetchError {}

/// A file operation that failed, as an error that says which one.
pub(crate) fn io_error(action: &str, what: &str, error: &std::io::Error) -> FetchError {
    FetchError::new(
        codes::IO,
        format!("cannot {action} `{what}`: {error}"),
        "a download and an extraction read and write files in the directories they are given",
        "check the permissions and the free space of that directory, then try again",
        what,
        "",
    )
}
