//! The slots and their holder files.

use std::fs::File;
use std::path::{Path, PathBuf};

use crate::class::ClassName;
use crate::error::BrokerError;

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

impl Holder {
    /// `held by pid 4312, worktree feat-x, task test, 2m10s`, the time since it took the slot
    /// at `now` (seconds since the Unix epoch).
    #[must_use]
    pub fn describe(&self, now: u64) -> String {
        let _ = now;
        String::new()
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
    /// Every slot is held; the holder of one, when its holder file can be read.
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

/// Takes a free slot of `class` among its `max` ones, without waiting, and writes `holder` in
/// its holder file.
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
    let _ = (home, class, max, holder);
    Ok(Taken::Busy(None))
}

/// The holder of slot `index` of `class`, only while its lock is held: a holder file whose lock
/// is free is stale, and `None`.
#[must_use]
pub fn holder(home: &Path, class: &ClassName, index: u32) -> Option<Holder> {
    let _ = (home, class, index);
    None
}

/// The name of a repository directory as the holder file keeps it: its last component.
#[must_use]
pub fn worktree_label(dir: &Path) -> String {
    let _ = dir;
    String::new()
}

/// A time in seconds as the waiting message writes it: `45s`, `2m10s`, `1h5m`.
#[must_use]
pub fn elapsed_text(seconds: u64) -> String {
    let _ = seconds;
    String::new()
}
