//! The slots and their holder files.
//!
//! A slot is the file `<class>.<n>.lock` of `$CODEBASE_HOME/locks/slots`, held by an exclusive
//! advisory lock on an open handle of it (spike S1: `flock` on Linux and macOS, which locks an
//! open file description, `LockFileEx` on Windows, which locks a handle). Each take opens its
//! own handle and none is ever cloned, so a second take of a held slot, also in the same
//! process, is refused. Slot files are never removed: on Unix a new file at the path of a
//! removed one could be locked while the old one still is, and two processes would hold one
//! slot.
//!
//! The holder file `<class>.<n>.holder` beside it says who holds the slot, for the waiting
//! message only. On Windows a locked range cannot be read through another handle, so it is a
//! file of its own. It is trusted only while the lock of its slot is held, is never removed
//! (a holder that removed it as it left could remove the file of the next holder) and is
//! overwritten by the next holder.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::class::ClassName;
use crate::codes;
use crate::config::shown;
use crate::error::{BrokerError, Detail};

/// The longest value kept from a holder file, in characters: a file anyone can write cannot
/// make a message of any length.
const VALUE_LIMIT: usize = 200;

/// The most read of a holder file.
const HOLDER_LIMIT: u64 = 4_096;

/// Who holds a slot, as its holder file says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holder {
    pub pid: u32,
    /// The last component of the directory of the repository, never a full path.
    pub worktree: String,
    pub task: String,
    /// When it took the slot, in seconds since the Unix epoch.
    pub started: u64,
}

/// A value as a holder file keeps it: control characters escaped (no value can end its line or
/// drive a terminal), at most [`VALUE_LIMIT`] characters.
fn kept(text: &str) -> String {
    shown(text).chars().take(VALUE_LIMIT).collect()
}

impl Holder {
    /// `held by pid 4312, worktree feat-x, task test, 2m10s`, the time since it took the slot
    /// at `now` (seconds since the Unix epoch; a start after `now` is no time).
    #[must_use]
    pub fn describe(&self, now: u64) -> String {
        format!(
            "held by pid {}, worktree {}, task {}, {}",
            self.pid,
            kept(&self.worktree),
            kept(&self.task),
            elapsed_text(now.saturating_sub(self.started))
        )
    }

    fn text(&self) -> String {
        format!(
            "pid={}\nworktree={}\ntask={}\nstarted={}\n",
            self.pid,
            kept(&self.worktree),
            kept(&self.task),
            self.started
        )
    }

    /// The holder a holder file describes; `None` unless every field is there and valid.
    fn parse(text: &str) -> Option<Self> {
        let (mut pid, mut worktree, mut task, mut started) = (None, None, None, None);
        for line in text.lines() {
            let (key, value) = line.split_once('=')?;
            let field = match key {
                "pid" => &mut pid,
                "worktree" => &mut worktree,
                "task" => &mut task,
                "started" => &mut started,
                _ => return None,
            };
            if field.replace(value).is_some() {
                return None;
            }
        }
        Some(Self {
            pid: pid?.parse().ok()?,
            worktree: kept(worktree?),
            task: kept(task?),
            started: started?.parse().ok()?,
        })
    }
}

/// A slot held: the lock is held by its open file until it is dropped, and by nothing else.
#[derive(Debug)]
pub struct Slot {
    _file: File,
    index: u32,
}

impl Slot {
    /// Its number, from 0.
    #[must_use]
    pub fn index(&self) -> u32 {
        self.index
    }
}

/// What [`try_take`] got.
#[derive(Debug)]
pub enum Taken {
    Held(Slot),
    /// Every slot is held; the holder of the first one whose holder file can be read.
    Busy(Option<Holder>),
}

/// `<home>/locks/slots`.
#[must_use]
pub fn slots_dir(home: &Path) -> PathBuf {
    home.join("locks").join("slots")
}

/// `<home>/locks/slots/<class>.<index>.lock`.
#[must_use]
pub fn slot_path(home: &Path, class: &ClassName, index: u32) -> PathBuf {
    slots_dir(home).join(format!("{class}.{index}.lock"))
}

/// `<home>/locks/slots/<class>.<index>.holder`.
#[must_use]
pub fn holder_path(home: &Path, class: &ClassName, index: u32) -> PathBuf {
    slots_dir(home).join(format!("{class}.{index}.holder"))
}

fn io_error(verb: &str, path: &Path, class: &ClassName, error: &std::io::Error) -> BrokerError {
    let file = path.to_string_lossy().into_owned();
    Detail {
        code: codes::SLOT,
        what: format!(
            "the slot file `{}` of the class `{class}` cannot be {verb}: {error}",
            shown(&file)
        ),
        why: "a task of a class runs only while it holds a slot of that class, a file of `$CODEBASE_HOME/locks/slots` locked by the system",
        fix: "check the permissions and the free space of the home of Codebase (`CODEBASE_HOME`), which must be on a local file system".to_owned(),
        file,
        key: class.to_string(),
        line: None,
    }
    .into()
}

/// Takes a free slot of `class` among its `max` ones (at least 1), without waiting, and writes
/// `holder` in its holder file. A holder file that cannot be written leaves the waiters with
/// `held by another process`: it is not a reason to fail the task.
///
/// # Errors
///
/// A slot file that cannot be created, opened or locked for another reason than a holder.
pub fn try_take(
    home: &Path,
    class: &ClassName,
    max: u32,
    holder: &Holder,
) -> Result<Taken, BrokerError> {
    let dir = slots_dir(home);
    fs::create_dir_all(&dir).map_err(|e| io_error("created", &dir, class, &e))?;
    let mut busy = None;
    for index in 0..max.max(1) {
        let path = slot_path(home, class, index);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| io_error("opened", &path, class, &e))?;
        match file.try_lock() {
            Ok(()) => {
                fs::write(holder_path(home, class, index), holder.text()).ok();
                return Ok(Taken::Held(Slot { _file: file, index }));
            }
            Err(TryLockError::WouldBlock) => {
                if busy.is_none() {
                    busy = read_holder(&holder_path(home, class, index));
                }
            }
            Err(TryLockError::Error(error)) => {
                return Err(io_error("locked", &path, class, &error));
            }
        }
    }
    Ok(Taken::Busy(busy))
}

fn read_holder(path: &Path) -> Option<Holder> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(HOLDER_LIMIT)
        .read_to_string(&mut text)
        .ok()?;
    Holder::parse(&text)
}

/// The holder of slot `index` of `class`, only while its lock is held: a holder file whose lock
/// is free is stale, and `None`. The lock is tried for an instant, as a take would.
#[must_use]
pub fn holder(home: &Path, class: &ClassName, index: u32) -> Option<Holder> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(slot_path(home, class, index))
        .ok()?;
    match file.try_lock() {
        Ok(()) | Err(TryLockError::Error(_)) => None,
        Err(TryLockError::WouldBlock) => read_holder(&holder_path(home, class, index)),
    }
}

/// The name of a repository directory as the holder file keeps it: its last component only,
/// so that the waiting message, which may be pasted, never shows a full path.
#[must_use]
pub fn worktree_label(dir: &Path) -> String {
    dir.file_name()
        .map_or_else(|| "?".to_owned(), |name| kept(&name.to_string_lossy()))
}

/// A time in seconds as the waiting message writes it: `45s`, `2m10s`, `1h5m`.
#[must_use]
pub fn elapsed_text(seconds: u64) -> String {
    let (hours, minutes, rest) = (seconds / 3_600, seconds % 3_600 / 60, seconds % 60);
    if hours > 0 {
        format!("{hours}h{minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m{rest}s")
    } else {
        format!("{rest}s")
    }
}
