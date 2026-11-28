//! The locks of the store, in `tools/.locks/`: one per tool, and `.downloads.lock`, which every
//! install holds shared and `gc_downloads` exclusive, so that no kept archive is removed while
//! an install may read it.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::error::{StoreError, codes, io_error, shown};
use crate::layout;

/// The name of the lock of the kept downloads. A tool name never starts with `.`.
const DOWNLOADS: &str = ".downloads";

/// A lock of the store, held until it is dropped. The operating system releases it when the
/// process ends, however it ends. The files are never removed: a process that removed one could
/// not know that no other one opened it meanwhile.
pub(crate) struct Held {
    _file: File,
}

/// How often a waiting install tries a lock again.
const POLL: Duration = Duration::from_millis(25);

#[derive(Clone, Copy)]
enum Kind {
    Exclusive,
    Shared,
}

/// Takes the per-tool lock, waiting for at most `wait` while another process holds it.
pub(crate) fn tool(home: &Path, name: &str, wait: Duration) -> Result<Held, StoreError> {
    let (file, path) = open(home, name)?;
    waiting(home, file, &path, Kind::Exclusive, wait).map_err(|waited| {
        waited.unwrap_or_else(|| {
            timeout(
                home,
                &path,
                format!(
                    "another install of `{name}` held the lock `{}` for more than {} s",
                    shown(home, &path),
                    wait.as_secs_f64()
                ),
                name,
            )
        })
    })
}

/// Takes the per-tool lock if no other process holds it, without waiting.
pub(crate) fn try_tool(home: &Path, name: &str) -> Result<Option<Held>, StoreError> {
    let (file, path) = open(home, name)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(Held { _file: file })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(io_error(home, "lock", &path, &error)),
    }
}

/// Takes the lock of the kept downloads shared, as an install does, waiting for at most `wait`
/// while `gc_downloads` runs.
pub(crate) fn downloads_shared(home: &Path, wait: Duration) -> Result<Held, StoreError> {
    let (file, path) = open(home, DOWNLOADS)?;
    waiting(home, file, &path, Kind::Shared, wait).map_err(|waited| {
        waited.unwrap_or_else(|| {
            timeout(
                home,
                &path,
                format!(
                    "the kept downloads were being collected for more than {} s (lock `{}`)",
                    wait.as_secs_f64(),
                    shown(home, &path)
                ),
                DOWNLOADS,
            )
        })
    })
}

/// Takes the lock of the kept downloads exclusive, as `gc_downloads` does, without waiting: an
/// install that runs is a reason to collect nothing now.
pub(crate) fn downloads_exclusive(home: &Path) -> Result<Held, StoreError> {
    let (file, path) = open(home, DOWNLOADS)?;
    match file.try_lock() {
        Ok(()) => Ok(Held { _file: file }),
        Err(TryLockError::WouldBlock) => Err(timeout(
            home,
            &path,
            format!(
                "an install holds the lock `{}`: no kept download was collected",
                shown(home, &path)
            ),
            DOWNLOADS,
        )),
        Err(TryLockError::Error(error)) => Err(io_error(home, "lock", &path, &error)),
    }
}

/// Polls until the lock is taken. `Err(None)` when `wait` ran out.
fn waiting(
    home: &Path,
    file: File,
    path: &Path,
    kind: Kind,
    wait: Duration,
) -> Result<Held, Option<StoreError>> {
    let start = Instant::now();
    loop {
        let tried = match kind {
            Kind::Exclusive => file.try_lock(),
            Kind::Shared => file.try_lock_shared(),
        };
        match tried {
            Ok(()) => return Ok(Held { _file: file }),
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Error(error)) => {
                return Err(Some(io_error(home, "lock", path, &error)));
            }
        }
        let waited = start.elapsed();
        if waited >= wait {
            return Err(None);
        }
        std::thread::sleep(POLL.min(wait.saturating_sub(waited)));
    }
}

fn timeout(home: &Path, path: &Path, what: String, key: &str) -> StoreError {
    StoreError::new(
        codes::LOCK_TIMEOUT,
        what,
        "an install of a tool, and the collection of the kept downloads, take turns with what reads or removes the same files",
        "wait for the other process to finish and try again, or raise `Options::lock_wait`; a lock of a process that ended is released by the system",
        shown(home, path),
        key,
    )
}

fn open(home: &Path, name: &str) -> Result<(File, PathBuf), StoreError> {
    let dir = layout::locks(home);
    fs::create_dir_all(&dir).map_err(|e| io_error(home, "create", &dir, &e))?;
    let path = layout::lock_file(home, name);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| io_error(home, "open", &path, &e))?;
    Ok((file, path))
}
