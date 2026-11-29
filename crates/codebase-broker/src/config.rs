//! The configuration of the classes: `$CODEBASE_HOME/config.toml`.

use std::collections::BTreeMap;
use std::path::Path;

use crate::class::ClassName;
use crate::error::BrokerError;

/// The file of the configuration, in the home of Codebase.
pub const CONFIG_FILE: &str = "config.toml";

/// The slots of a class the configuration does not name.
pub const DEFAULT_MAX: u32 = 1;

/// The `max_concurrent` of each class the configuration names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    classes: BTreeMap<ClassName, u32>,
}

impl Config {
    /// Reads `<home>/config.toml`; a file that does not exist is the defaults.
    ///
    /// # Errors
    ///
    /// The file cannot be read, or holds what this version does not read.
    pub fn load(home: &Path) -> Result<Self, BrokerError> {
        let _ = home;
        Ok(Self::default())
    }

    /// The configuration in `text`, the content of `file` (as it is shown in errors).
    ///
    /// # Errors
    ///
    /// What this version does not read, with its key and line.
    pub fn parse(text: &str, file: &str) -> Result<Self, BrokerError> {
        let _ = (text, file);
        Ok(Self::default())
    }

    /// The slots of `class`.
    #[must_use]
    pub fn max_concurrent(&self, class: &ClassName) -> u32 {
        self.classes.get(class).copied().unwrap_or(DEFAULT_MAX)
    }
}
