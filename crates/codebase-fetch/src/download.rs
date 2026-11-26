//! Download a file over HTTPS to disk, hashing it as it is written.

use std::path::{Path, PathBuf};

use crate::error::{FetchError, io_error};
use crate::limits::Options;
use crate::transport::Transport;

/// A file written by [`fetch`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Downloaded {
    /// Where the bytes are, in the directory given to [`fetch`].
    pub path: PathBuf,
    /// 64 lowercase hex digits.
    pub sha256: String,
    pub size: u64,
}

/// Downloads `url` into `dir`.
///
/// # Errors
///
/// The URL is refused, the network is off, the download fails or goes over a limit.
pub fn fetch(
    url: &str,
    _dir: &Path,
    _options: &Options,
    _transport: &dyn Transport,
) -> Result<Downloaded, FetchError> {
    Err(io_error(
        "fetch",
        url,
        &std::io::Error::other("not implemented yet"),
    ))
}
