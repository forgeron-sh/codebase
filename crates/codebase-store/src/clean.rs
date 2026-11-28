//! Removing what a process that is gone left behind.

use std::path::Path;

use crate::error::{StoreError, codes};
use crate::install::Options;

/// Removes the stale temporary names of the store.
///
/// # Errors
///
/// A name cannot be removed.
pub fn clean_temporary(home: &Path, options: &Options) -> Result<Vec<String>, StoreError> {
    let _ = (home, options);
    Err(StoreError::new(
        codes::IO,
        "not written yet",
        "",
        "",
        "",
        "",
    ))
}
