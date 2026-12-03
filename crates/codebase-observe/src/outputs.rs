//! The declared outputs of a task, matched against the paths it wrote.

/// The `outputs` of a task, as the contract writes them.
#[derive(Clone, Debug, Default)]
pub struct Outputs {
    written: Vec<String>,
    unreadable: Vec<String>,
}

impl Outputs {
    /// The patterns of a task whose project directory is `project_dir` (repository-relative,
    /// `.` for the root).
    #[must_use]
    pub fn new(project_dir: &str, patterns: &[String]) -> Self {
        let _ = project_dir;
        Self {
            written: patterns.to_vec(),
            unreadable: Vec::new(),
        }
    }

    /// Whether the outputs cover the repository-relative `path`.
    #[must_use]
    pub fn covers(&self, path: &str) -> bool {
        let _ = path;
        false
    }

    /// The patterns the matcher cannot read, as written.
    #[must_use]
    pub fn unreadable(&self) -> &[String] {
        &self.unreadable
    }

    /// The patterns as written.
    #[must_use]
    pub fn written(&self) -> &[String] {
        &self.written
    }
}
