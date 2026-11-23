//! Where the files come from. The model never touches the disk or git: it asks a
//! [`FileSource`] for the list of files and for the bytes of one of them.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// A file source that failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceError {
    /// What failed, one line.
    pub message: String,
    /// The path does not exist in the source.
    pub not_found: bool,
}

impl SourceError {
    /// An error that is not a missing file.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            not_found: false,
        }
    }

    /// The file is not in the source.
    #[must_use]
    pub fn not_found(path: &str) -> Self {
        Self {
            message: format!("`{path}` is not in the repository"),
            not_found: true,
        }
    }
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for SourceError {}

/// The files of a repository: a list and a way to read one.
///
/// Paths are relative to the root of the repository and use `/` on every operating
/// system. Only regular files are listed.
pub trait FileSource {
    /// Every file of the repository, as paths. The order is not significant: the model
    /// sorts what it needs.
    ///
    /// # Errors
    ///
    /// The source cannot list its files.
    fn files(&self) -> Result<Vec<String>, SourceError>;

    /// The bytes of one file.
    ///
    /// # Errors
    ///
    /// The file is not in the source, or cannot be read.
    fn read(&self, path: &str) -> Result<Vec<u8>, SourceError>;
}

/// A source held in memory: for tests, and for callers that already have the bytes.
#[derive(Clone, Debug, Default)]
pub struct MemorySource {
    files: BTreeMap<String, Vec<u8>>,
}

impl MemorySource {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a file, replacing one with the same path.
    pub fn insert(&mut self, path: impl Into<String>, bytes: impl Into<Vec<u8>>) {
        self.files.insert(path.into(), bytes.into());
    }

    /// [`MemorySource::insert`], for building a source in one expression.
    #[must_use]
    pub fn with(mut self, path: impl Into<String>, bytes: impl Into<Vec<u8>>) -> Self {
        self.insert(path, bytes);
        self
    }
}

impl FileSource for MemorySource {
    fn files(&self) -> Result<Vec<String>, SourceError> {
        Ok(self.files.keys().cloned().collect())
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, SourceError> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| SourceError::not_found(path))
    }
}
