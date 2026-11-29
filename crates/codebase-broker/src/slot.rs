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
//! message only, as a hint. On Windows a locked range cannot be read through another handle,
//! so it is a file of its own. It is read only while the lock of its slot is held, is not
//! removed when its holder leaves (it could remove the file of the next holder), and is
//! replaced by the next holder through a temporary file and a rename.
//!
//! Nothing under `locks` is followed when it is a link: the directories must be directories
//! and the files regular files, or the broker refuses (a slot) or ignores (a holder file) them.
//! A file is looked at, then opened: the file opened must be the one looked at (on Unix its
//! `dev` and `ino`), or a file swapped in between would be read or locked.
//!
//! On Unix the directories are created 0700 and the files 0600: only the user who runs
//! Codebase may write under `locks`, whatever the umask.

use std::fs::{self, DirBuilder, File, Metadata, OpenOptions, TryLockError};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

use crate::class::ClassName;
use crate::codes;
use crate::config::shown;
use crate::error::{BrokerError, Detail};

/// The longest value kept from a holder file, in characters: a file anyone can write cannot
/// make a message of any length.
const VALUE_LIMIT: usize = 200;

/// The most read of a holder file.
const HOLDER_LIMIT: u64 = 4_096;

/// A start before this (September 2001, in seconds since the Unix epoch) is no real start: a
/// value cut short or a 0. No time is said then.
const PLAUSIBLE_START: u64 = 1_000_000_000;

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
    /// `held by pid 4312 (as last recorded), worktree feat-x, task test, 2m10s`, the time since
    /// it took the slot at `now` (seconds since the Unix epoch). A holder file is a hint: a
    /// process that holds the slot and wrote no holder file, or could not, leaves the last one
    /// recorded, hence the words. A start after `now` (another clock) or before
    /// [`PLAUSIBLE_START`] gives no time.
    #[must_use]
    pub fn describe(&self, now: u64) -> String {
        let mut text = format!(
            "held by pid {} (as last recorded), worktree {}, task {}",
            self.pid,
            kept(&self.worktree),
            kept(&self.task)
        );
        if (PLAUSIBLE_START..=now).contains(&self.started) {
            text.push_str(", ");
            text.push_str(&elapsed_text(now.saturating_sub(self.started)));
        }
        text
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

/// A path under the home as messages show it: relative to the home, with `/`.
fn under_home(home: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(home).unwrap_or(path);
    let parts: Vec<String> = relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.join("/")
}

const WHY: &str = "a task of a class runs only while it holds a slot of that class, a file of `$CODEBASE_HOME/locks/slots` locked by the system";

fn slot_error(home: &Path, path: &Path, class: &ClassName, what: &str) -> BrokerError {
    let file = under_home(home, path);
    Detail {
        code: codes::SLOT,
        what: format!(
            "`{}` (in the home of Codebase), for the class `{class}`, {what}",
            shown(&file)
        ),
        why: WHY,
        fix: "check the permissions and the free space of the home of Codebase (`CODEBASE_HOME`), which must be on a local file system and writable by you alone; remove what is not a directory or a regular file under `locks`".to_owned(),
        file,
        key: class.to_string(),
        line: None,
    }
    .into()
}

fn io_error(
    home: &Path,
    verb: &str,
    path: &Path,
    class: &ClassName,
    error: &std::io::Error,
) -> BrokerError {
    slot_error(home, path, class, &format!("cannot be {verb}: {error}"))
}

/// Options that create a file readable and writable by its owner alone.
#[cfg(unix)]
fn private_file() -> OpenOptions {
    use std::os::unix::fs::OpenOptionsExt;
    let mut options = OpenOptions::new();
    options.mode(0o600);
    options
}

/// Options that create a file with the default permissions of its directory.
#[cfg(not(unix))]
fn private_file() -> OpenOptions {
    OpenOptions::new()
}

/// Creates the directory `path`, readable, writable and searchable by its owner alone.
#[cfg(unix)]
fn create_private_dir(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    DirBuilder::new().mode(0o700).create(path)
}

/// Creates the directory `path` with the default permissions of its parent.
#[cfg(not(unix))]
fn create_private_dir(path: &Path) -> std::io::Result<()> {
    DirBuilder::new().create(path)
}

/// Whether `file`, opened from `path`, is the regular file `before` described: the
/// `symlink_metadata` of `path` taken before the open. On Unix the device and inode numbers
/// must be equal.
#[cfg(unix)]
fn same_file(before: &Metadata, file: &File, _path: &Path) -> std::io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let after = file.metadata()?;
    Ok(before.file_type().is_file()
        && after.is_file()
        && before.dev() == after.dev()
        && before.ino() == after.ino())
}

/// Whether `file`, opened from `path`, is the regular file `before` described. The identity of
/// an open file cannot be read with `std` off Unix: `path` must still be a regular file, not a
/// link, after the open, and a regular file swapped for another between the look and the open
/// is not seen (`docs/resources.md`).
#[cfg(not(unix))]
fn same_file(before: &Metadata, file: &File, path: &Path) -> std::io::Result<bool> {
    let after = file.metadata()?;
    Ok(before.file_type().is_file()
        && after.is_file()
        && fs::symlink_metadata(path)?.file_type().is_file())
}

/// Makes sure `path` is a real directory (not a link), creating it when it is missing.
fn real_dir(home: &Path, path: &Path, class: &ClassName) -> Result<(), BrokerError> {
    for _ in 0..2 {
        match fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_dir() => return Ok(()),
            Ok(_) => {
                return Err(slot_error(
                    home,
                    path,
                    class,
                    "is not a directory (a link or another file): it is not followed",
                ));
            }
            Err(error) if error.kind() == ErrorKind::NotFound => match create_private_dir(path) {
                Ok(()) => return Ok(()),
                // Made meanwhile by another run: looked at again.
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(io_error(home, "created", path, class, &error)),
            },
            Err(error) => return Err(io_error(home, "read", path, class, &error)),
        }
    }
    Err(slot_error(home, path, class, "keeps changing"))
}

/// The metadata of `path` when it is a regular file itself, not a link to one.
fn regular(path: &Path) -> Result<Option<Metadata>, std::io::Error> {
    fs::symlink_metadata(path).map(|meta| meta.file_type().is_file().then_some(meta))
}

/// Opens the slot file at `path` for reading and writing: a regular file, or created with
/// `create_new` when it is missing. A link, a FIFO, a directory or any other file is refused,
/// and so is a file that is not the one looked at before the open.
fn open_slot(home: &Path, path: &Path, class: &ClassName) -> Result<File, BrokerError> {
    let not_regular = || {
        slot_error(
            home,
            path,
            class,
            "is not a regular file (a link, a FIFO or another file): it is not followed",
        )
    };
    let existing = |before: &Metadata| -> Result<File, BrokerError> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| io_error(home, "opened", path, class, &e))?;
        match same_file(before, &file, path) {
            Ok(true) => Ok(file),
            Ok(false) => Err(slot_error(
                home,
                path,
                class,
                "was replaced by another file while it was opened: it is not used",
            )),
            Err(error) => Err(io_error(home, "read", path, class, &error)),
        }
    };
    match regular(path) {
        Ok(Some(before)) => existing(&before),
        Ok(None) => Err(not_regular()),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            match private_file()
                .read(true)
                .write(true)
                .create_new(true)
                .open(path)
            {
                Ok(file) => Ok(file),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => match regular(path) {
                    Ok(Some(before)) => existing(&before),
                    Ok(None) => Err(not_regular()),
                    Err(error) => Err(io_error(home, "read", path, class, &error)),
                },
                Err(error) => Err(io_error(home, "created", path, class, &error)),
            }
        }
        Err(error) => Err(io_error(home, "read", path, class, &error)),
    }
}

/// The prefix of the temporary holder files of slot `index`: `<class>.<index>.holder.`, then
/// `<pid>.<counter>.tmp`.
fn temporary_prefix(class: &ClassName, index: u32) -> String {
    format!("{class}.{index}.holder.")
}

/// Whether `text` is a number as the broker writes one: decimal digits with no sign and no
/// leading zero, that fits `T`.
fn written_number<T: std::str::FromStr + ToString>(text: &str) -> Option<T> {
    let number: T = text.parse().ok()?;
    (number.to_string() == text).then_some(number)
}

/// Whether `name` is the name of a temporary holder file of slot `index` of `class` that
/// another process wrote: `<class>.<index>.holder.<pid>.<counter>.tmp`, exactly as
/// [`write_holder`] makes it, with a pid that is not this process's. The names of this process
/// are the ones its own writes use; a file there now is none it made, since it removes its own.
fn is_leftover(name: &str, class: &ClassName, index: u32) -> bool {
    let Some(rest) = name
        .strip_prefix(&temporary_prefix(class, index))
        .and_then(|rest| rest.strip_suffix(".tmp"))
    else {
        return false;
    };
    let Some((pid, counter)) = rest.split_once('.') else {
        return false;
    };
    written_number::<u64>(counter).is_some()
        && written_number::<u32>(pid).is_some_and(|pid| pid != std::process::id())
}

/// Removes the temporary holder files of slot `index` that a holder killed between their
/// creation and their rename left (NB-0042). Called only while the lock of the slot is held:
/// no other holder of the slot can be writing one then. Only regular files whose name is
/// exactly one of those [`write_holder`] makes are removed; links, directories and any other
/// name are left as they are. A failure leaves the file, which is harmless.
fn sweep(home: &Path, class: &ClassName, index: u32) {
    let dir = slots_dir(home);
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !is_leftover(name, class, index) {
            continue;
        }
        let path = dir.join(name);
        if regular(&path).is_ok_and(|meta| meta.is_some()) {
            fs::remove_file(&path).ok();
        }
    }
}

/// Writes the holder file of slot `index`: to a new temporary name in the same directory, then
/// renamed over the holder file, which replaces whatever is there (a link included) and is
/// never written through. When it cannot be replaced, the temporary file is removed if this
/// call created it (never a file that was already at its name), and the holder file is
/// removed if it can be, so that no older holder's data is left to be shown; a holder file is
/// a hint, never a reason to fail.
fn write_holder(home: &Path, class: &ClassName, index: u32, holder: &Holder) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let target = holder_path(home, class, index);
    let temporary = slots_dir(home).join(format!(
        "{}{}.{}.tmp",
        temporary_prefix(class, index),
        std::process::id(),
        NEXT.fetch_add(1, AtomicOrdering::Relaxed)
    ));
    let replaced = match private_file().write(true).create_new(true).open(&temporary) {
        Ok(mut file) => {
            let replaced = file
                .write_all(holder.text().as_bytes())
                .and_then(|()| fs::rename(&temporary, &target));
            if replaced.is_err() {
                fs::remove_file(&temporary).ok();
            }
            replaced
        }
        Err(error) => Err(error),
    };
    if replaced.is_err()
        && fs::symlink_metadata(&target).is_ok_and(|meta| !meta.file_type().is_dir())
    {
        fs::remove_file(&target).ok();
    }
}

/// Takes a free slot of `class` among its `max` ones (at least 1), without waiting, and writes
/// `holder` in its holder file. Nothing under `locks/slots` is followed when it is a link:
/// the directories must be real directories and the slot files regular files.
///
/// # Errors
///
/// A directory or a slot file that is not what it must be, or that cannot be created, opened
/// or locked for another reason than a holder.
pub fn try_take(
    home: &Path,
    class: &ClassName,
    max: u32,
    holder: &Holder,
) -> Result<Taken, BrokerError> {
    fs::create_dir_all(home).map_err(|e| io_error(home, "created", home, class, &e))?;
    real_dir(home, &home.join("locks"), class)?;
    real_dir(home, &slots_dir(home), class)?;
    let mut busy = None;
    for index in 0..max.max(1) {
        let path = slot_path(home, class, index);
        let file = open_slot(home, &path, class)?;
        match file.try_lock() {
            Ok(()) => {
                sweep(home, class, index);
                write_holder(home, class, index, holder);
                return Ok(Taken::Held(Slot { _file: file, index }));
            }
            Err(TryLockError::WouldBlock) => {
                if busy.is_none() {
                    busy = read_holder(&holder_path(home, class, index));
                }
            }
            Err(TryLockError::Error(error)) => {
                return Err(io_error(home, "locked", &path, class, &error));
            }
        }
    }
    Ok(Taken::Busy(busy))
}

/// The holder a holder file says, read only when it is a regular file, never through a link,
/// only when the file opened is the one looked at, and at most [`HOLDER_LIMIT`] bytes: a FIFO
/// there cannot block a waiter. A file swapped for a FIFO between the look and the open would
/// still block the open: that needs someone who can already write the directory, which only
/// its owner may (`docs/resources.md`).
fn read_holder(path: &Path) -> Option<Holder> {
    let before = regular(path).ok()??;
    let file = File::open(path).ok()?;
    if !same_file(&before, &file, path).ok()? {
        return None;
    }
    let mut text = String::new();
    file.take(HOLDER_LIMIT).read_to_string(&mut text).ok()?;
    Holder::parse(&text)
}

/// The holder of slot `index` of `class`, only while its lock is held: a holder file whose lock
/// is free is stale, and `None`. The lock is tried for an instant, as a take would.
#[must_use]
pub fn holder(home: &Path, class: &ClassName, index: u32) -> Option<Holder> {
    let path = slot_path(home, class, index);
    let before = regular(&path).ok()??;
    let file = OpenOptions::new().read(true).write(true).open(&path).ok()?;
    if !same_file(&before, &file, &path).ok()? {
        return None;
    }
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
