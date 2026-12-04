//! `codebase cache gc [--max <size>]` (MIS-0056, DEC-0061 6): the collection of the store of the
//! local task cache, by hand.
//!
//! Exit codes: 0 done (also when there is no store); 1 something could not be removed; 2 a
//! usage error, or `[cache]` of `config.toml` is not understood (CBK-0537); 4 the store cannot be
//! used (a home that is not absolute, a store that is a link: CBK-0605) or is held for ten
//! minutes (CBK-0610).

use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, SystemTime};

use codebase_cache::size;
use codebase_cache::store::stats::{Counters, Report};
use codebase_cache::store::{DEFAULT_MAX_BYTES, Options, Problem, Store, Usage};

use crate::workspace::{EXIT_CONTRACT, EXIT_ENVIRONMENT};

/// How long a collection waits for the runs that hold the store, as installs wait.
const LOCK_WAIT: Duration = Duration::from_secs(600);

/// After this long it says that it waits.
const LOCK_NOTICE_AFTER: Duration = Duration::from_secs(2);

/// What `cache gc` was given.
pub(crate) struct GcOptions {
    /// `--max <size>`, in bytes.
    pub(crate) max: Option<u64>,
}

/// The home of the store, or the exit code of the error printed.
pub(crate) fn home() -> Result<std::path::PathBuf, ExitCode> {
    codebase_store::home_from_env(None).map_err(|error| {
        crate::print::stderr(&crate::tool_common::rendered(
            &crate::exec::store_diagnostic(&error),
        ));
        ExitCode::from(EXIT_ENVIRONMENT)
    })
}

/// The limit of the store: `[cache] max_size` of the configuration of `home`, else 10 GiB. A
/// configuration with a `[cache]` table that is not understood is CBK-0537.
pub(crate) fn configured_limit(home: &Path) -> Result<u64, ExitCode> {
    codebase_broker::Config::load_for_cache(home)
        .map(|config| config.cache_max_size().unwrap_or(DEFAULT_MAX_BYTES))
        .map_err(|error| {
            crate::print::stderr(&crate::run::config_error(&error));
            ExitCode::from(EXIT_CONTRACT)
        })
}

/// The line that says a problem of the store, with its code.
pub(crate) fn problem_line(problem: &Problem) -> String {
    format!(
        "error[{}]: {}\n",
        problem.code,
        codebase_store::escape_control(&problem.what)
    )
}

fn plural(count: u64, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// `codebase cache gc`.
pub(crate) fn gc(options: &GcOptions) -> ExitCode {
    match collect(options) {
        Ok(code) | Err(code) => code,
    }
}

fn collect(options: &GcOptions) -> Result<ExitCode, ExitCode> {
    let home = home()?;
    let limit = match options.max {
        Some(max) => max,
        None => configured_limit(&home)?,
    };
    let unusable = |problem: Problem| {
        crate::print::stderr(&problem_line(&problem));
        ExitCode::from(EXIT_ENVIRONMENT)
    };
    let store = Store::new(&home, Options::default()).map_err(unusable)?;
    // Nothing is made: a home with no store has nothing to collect, and a store that is a link
    // is not taken a lock in, nor read, nor removed through.
    if !store.exists().map_err(unusable)? {
        crate::print::stdout(&format!(
            "there is no task cache at `{}`: nothing to collect\n",
            codebase_store::escape_control(&store.root().to_string_lossy())
        ));
        return Ok(ExitCode::SUCCESS);
    }
    let lock = store
        .lock_exclusive_noticing(LOCK_WAIT, LOCK_NOTICE_AFTER, &mut || {
            crate::print::stderr(
                "codebase: waiting for the task cache store (a run holds it; up to 10 minutes)\n",
            );
        })
        .map_err(unusable)?;
    let done = store
        .gc(&lock, limit, SystemTime::now())
        .map_err(unusable)?;
    let mut text = format!(
        "removed {}, {}, {}\nkept {}, {}, {} (limit {})\n",
        plural(done.records, "record", "records"),
        plural(done.blobs, "blob", "blobs"),
        plural(done.bytes, "byte", "bytes"),
        plural(done.after.records, "record", "records"),
        plural(done.after.blobs, "blob", "blobs"),
        plural(done.after.bytes, "byte", "bytes"),
        plural(limit, "byte", "bytes"),
    );
    if done.last + done.stats + done.temporary > 0 {
        text.push_str(&format!(
            "also removed {}, {}, {}\n",
            plural(done.last, "dangling last entry", "dangling last entries"),
            plural(done.stats, "old counter file", "old counter files"),
            plural(done.temporary, "temporary name", "temporary names"),
        ));
    }
    text.push_str(&format!(
        "that is {} of a limit of {}\n",
        size::human(done.after.bytes),
        size::human(limit)
    ));
    crate::print::stdout(&text);
    if done.failed > 0 {
        crate::print::stderr(&format!(
            "codebase: warning[{}]: {} could not be removed (a directory of the store that the owner cannot write?); see docs/cache.md\n",
            codebase_cache::store::codes::UNUSABLE,
            plural(done.failed, "name", "names")
        ));
        return Ok(ExitCode::from(1));
    }
    Ok(ExitCode::SUCCESS)
}

/// What `cache stats` was given.
pub(crate) struct StatsOptions {
    /// `--format json`.
    pub(crate) json: bool,
}

/// `codebase cache stats`: the store and the runs of the last 30 days. Writes nothing, makes no
/// store, takes the lock shared (so that a collection is not in the middle of what it counts).
pub(crate) fn stats(options: &StatsOptions) -> ExitCode {
    match report(options) {
        Ok(code) | Err(code) => code,
    }
}

fn report(options: &StatsOptions) -> Result<ExitCode, ExitCode> {
    let home = home()?;
    let limit = configured_limit(&home)?;
    let unusable = |problem: Problem| {
        crate::print::stderr(&problem_line(&problem));
        ExitCode::from(EXIT_ENVIRONMENT)
    };
    let store = Store::new(&home, Options::default()).map_err(unusable)?;
    let path = codebase_store::escape_control(&store.root().to_string_lossy());
    let exists = store.exists().map_err(unusable)?;
    if !exists && !options.json {
        crate::print::stdout(&format!(
            "there is no task cache at `{path}`: nothing to report\n"
        ));
        return Ok(ExitCode::SUCCESS);
    }
    let report = if exists {
        let _lock = store
            .lock_shared_noticing(LOCK_WAIT, LOCK_NOTICE_AFTER, &mut || {
                crate::print::stderr(
                    "codebase: waiting for the task cache store (a collection holds it; up to 10 minutes)\n",
                );
            })
            .map_err(unusable)?;
        let usage = store.usage().map_err(unusable)?;
        let counters = store.read_stats(SystemTime::now());
        Report::build(&path, usage, limit, &counters)
    } else {
        Report::build(&path, Usage::default(), limit, &Counters::default())
    };
    crate::print::stdout(&if options.json {
        report.to_json()
    } else {
        report.to_text()
    });
    Ok(ExitCode::SUCCESS)
}
