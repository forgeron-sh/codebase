//! The limits of a download and of an extraction, and the options of a call.

use std::time::Duration;

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
const GIB: u64 = 1024 * MIB;

/// What a download and an extraction may use. A limit that is hit is an error that names the
/// limit, its value and how to raise it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Bytes downloaded for one file. Default 1 GiB.
    pub max_download_bytes: u64,
    /// Time to connect, TLS included. Default 30 s.
    pub connect_timeout: Duration,
    /// Time without a byte, while waiting for the response or for the next part of the body.
    /// Default 120 s.
    pub idle_timeout: Duration,
    /// Entries (files, directories and links) of one archive. Default 100 000.
    pub max_entries: u64,
    /// Bytes produced by one archive, counted as they are written. Default 4 GiB.
    pub max_extracted_bytes: u64,
    /// Bytes of one entry path. Default 4096.
    pub max_path_bytes: usize,
    /// Components of one entry path. Default 64.
    pub max_depth: usize,
    /// Bytes of a checksum file. Default 1 MiB.
    pub max_checksums_bytes: u64,
    /// Redirects followed for one download. Default 5.
    pub max_redirects: u32,
    /// Bytes of one GNU long-name, long-link or pax record of a tar: the `tar` crate holds a
    /// record whole in memory. Default 64 KiB.
    pub max_record_bytes: u64,
    /// Bytes of the names and link targets an extraction keeps in memory to compare the entries
    /// of one archive: each component of a path once as spelled and once folded, and each link
    /// target. Default 32 MiB.
    pub max_names_bytes: u64,
    /// Bytes of the central directory of a zip, which the zip reader holds in memory, checked
    /// before it is read. Default 32 MiB.
    pub max_central_directory_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_download_bytes: GIB,
            connect_timeout: Duration::from_secs(30),
            idle_timeout: Duration::from_secs(120),
            max_entries: 100_000,
            max_extracted_bytes: 4 * GIB,
            max_path_bytes: 4096,
            max_depth: 64,
            max_checksums_bytes: MIB,
            max_redirects: 5,
            max_record_bytes: 64 * KIB,
            max_names_bytes: 32 * MIB,
            max_central_directory_bytes: 32 * MIB,
        }
    }
}

/// The name of the variable that turns the network off.
pub const OFFLINE_VARIABLE: &str = "CODEBASE_OFFLINE";

/// What a call to [`crate::fetch`] or [`crate::create_entry`] is given besides its arguments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub limits: Limits,
    /// Refuse any network access. `CODEBASE_OFFLINE=1` in the environment has the same effect,
    /// whatever this says.
    pub offline: bool,
}

impl Options {
    /// The defaults, offline when `CODEBASE_OFFLINE=1`.
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            limits: Limits::default(),
            offline: offline_in_env(),
        }
    }
}

/// True when `CODEBASE_OFFLINE` is `1`.
#[must_use]
pub fn offline_in_env() -> bool {
    std::env::var(OFFLINE_VARIABLE).is_ok_and(|value| value == "1")
}
