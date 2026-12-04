//! The counters of the runs and the report of `codebase cache stats` (MIS-0056 J3, DEC-0061 7).
//! This commit holds the types and signatures only; the next one holds the code.

use std::time::SystemTime;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Problem, Store, Usage};

pub const RUN_SCHEMA: &str = "codebase-cache-run/1";
pub const REPORT_SCHEMA: &str = "codebase-cache-stats/1";
pub const WINDOW_DAYS: u64 = 30;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunStats {
    pub schema: String,
    pub run: String,
    pub time: u64,
    pub worktree: String,
    pub name: String,
    pub hits: u64,
    pub misses: u64,
    pub uncacheable: u64,
    pub bytes_restored: u64,
    pub bytes_stored: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    pub runs: Vec<RunStats>,
    pub unreadable: u64,
}

impl Store {
    /// # Errors
    ///
    /// Not written yet.
    pub fn write_stats(&self, _run: &RunStats) -> Result<(), Problem> {
        Err(Problem::unusable("not written yet"))
    }

    #[must_use]
    pub fn read_stats(&self, _now: SystemTime) -> Counters {
        Counters::default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Report {
    pub schema: String,
}

impl Report {
    #[must_use]
    pub fn build(_path: &str, _usage: Usage, _limit_bytes: u64, _counters: &Counters) -> Self {
        Self {
            schema: REPORT_SCHEMA.to_owned(),
        }
    }

    #[must_use]
    pub fn to_json(&self) -> String {
        String::new()
    }

    #[must_use]
    pub fn to_text(&self) -> String {
        String::new()
    }
}

#[must_use]
pub fn json_schema() -> String {
    String::new()
}
