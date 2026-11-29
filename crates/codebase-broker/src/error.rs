//! The errors of the broker, with the fields of a diagnostic (DEC-0039): what, why, fix, and
//! where (a file, a key, a line).

/// An error of the broker; its fields are those of [`Detail`]. The binary renders it as a
/// diagnostic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokerError(Box<Detail>);

/// What a [`BrokerError`] says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detail {
    pub code: &'static str,
    pub what: String,
    pub why: &'static str,
    pub fix: String,
    /// The file it is about, as it may be shown.
    pub file: String,
    /// The key, when the error is about one (`resources.class.heavy.max_concurrent`).
    pub key: String,
    /// The line (from 1), when the error is about one.
    pub line: Option<usize>,
}

impl From<Detail> for BrokerError {
    fn from(detail: Detail) -> Self {
        Self(Box::new(detail))
    }
}

impl std::ops::Deref for BrokerError {
    type Target = Detail;

    fn deref(&self) -> &Detail {
        &self.0
    }
}

impl std::fmt::Display for BrokerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.what)
    }
}

impl std::error::Error for BrokerError {}
