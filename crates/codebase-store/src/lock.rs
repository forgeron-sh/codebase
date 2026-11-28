//! The per-tool lock, `tools/.locks/<name>.lock`.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::error::{StoreError, codes, io_error, shown};
use crate::layout;

/// The per-tool lock, `tools/.locks/<name>.lock`, held until it is dropped. The operating system
/// releases it when the process ends, however it ends. The file is never removed: a process that
/// removed it could not know that no other one opened it meanwhile.
pub(crate) struct ToolLock {
    _file: File,
}

/// How often a waiting install tries the lock again.
const POLL: Duration = Duration::from_millis(25);

impl ToolLock {
    /// Takes the lock, waiting for at most `wait` while another process holds it.
    pub(crate) fn acquire(home: &Path, name: &str, wait: Duration) -> Result<Self, StoreError> {
        let (file, path) = open(home, name)?;
        let start = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Self { _file: file }),
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(error)) => {
                    return Err(io_error(home, "lock", &path, &error));
                }
            }
            let waited = start.elapsed();
            if waited >= wait {
                return Err(lock_timeout(home, &path, name, wait));
            }
            std::thread::sleep(POLL.min(wait.saturating_sub(waited)));
        }
    }

    /// Takes the lock if no other process holds it, without waiting.
    pub(crate) fn try_acquire(home: &Path, name: &str) -> Result<Option<Self>, StoreError> {
        let (file, path) = open(home, name)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(io_error(home, "lock", &path, &error)),
        }
    }
}

fn lock_timeout(home: &Path, path: &Path, name: &str, wait: Duration) -> StoreError {
    let place = shown(home, path);
    StoreError::new(
        codes::LOCK_TIMEOUT,
        format!(
            "another install of `{name}` held the lock `{place}` for more than {} s",
            wait.as_secs_f64()
        ),
        "two installs of the same tool take turns, so that the tool is downloaded and extracted once",
        "wait for the other install to finish and try again, or raise `Options::lock_wait`; a lock of a process that ended is released by the system",
        place,
        name,
    )
}

fn open(home: &Path, name: &str) -> Result<(File, std::path::PathBuf), StoreError> {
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
