//! Extract an archive, refusing every hostile one.

use std::path::Path;

use codebase_tools::Archive;

use crate::error::{FetchError, codes};
use crate::limits::Limits;

/// Extracts `archive_file` of `kind` into `destination`, which must be empty or absent, and
/// checks that `bin_path` is there.
///
/// # Errors
///
/// The archive breaks a rule of `design/07` section 6, goes over a limit, cannot be read, or
/// lacks `bin_path`. Nothing is left in `destination`.
pub fn extract(
    archive_file: &Path,
    _kind: Archive,
    bin_path: &str,
    _destination: &Path,
    _limits: &Limits,
) -> Result<(), FetchError> {
    Err(FetchError::new(
        codes::IO,
        "not implemented yet",
        "",
        "",
        archive_file.display().to_string(),
        bin_path,
    ))
}
