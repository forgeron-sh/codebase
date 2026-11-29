//! Spike S1 of MIS-0027, as a check CI runs on Linux, macOS and Windows: the advisory lock of
//! `std` (`File::try_lock`, `try_lock_shared`) gives what the broker needs.
//!
//! (a) a handle in another process is refused while the first holds the lock; (b) the lock is
//! released when its holder is killed (`SIGKILL` on Unix, `TerminateProcess` on Windows);
//! (c) a second handle of the same process, on the same file, is refused too (`flock` locks an
//! open file description on Linux and macOS, `LockFileEx` a handle on Windows), while a clone
//! of the holding handle shares its lock; (d) a lock file removed while held lets a new file at
//! the same path be locked by anyone (Unix), which is why the broker never removes a slot file.
//!
//! The holder is this test binary re-run on its own `holder` test.

use std::error::Error;
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

type Test = Result<(), Box<dyn Error>>;

const LOCK: &str = "S1_LOCK";
const READY: &str = "S1_READY";
const HOLD_MS: &str = "S1_HOLD_MS";

#[derive(Debug, PartialEq, Eq)]
enum Tried {
    Granted,
    Refused,
    Failed(String),
}

fn exclusive(file: &File) -> Tried {
    match file.try_lock() {
        Ok(()) => Tried::Granted,
        Err(TryLockError::WouldBlock) => Tried::Refused,
        Err(TryLockError::Error(error)) => Tried::Failed(error.to_string()),
    }
}

fn shared(file: &File) -> Tried {
    match file.try_lock_shared() {
        Ok(()) => Tried::Granted,
        Err(TryLockError::WouldBlock) => Tried::Refused,
        Err(TryLockError::Error(error)) => Tried::Failed(error.to_string()),
    }
}

fn open(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "s1-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// Kills its child when dropped, also on a panic.
struct Kid(Child);

impl Drop for Kid {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

/// The holder's own test: nothing unless this binary was started by [`spawn_holder`].
#[test]
fn holder() -> Test {
    let Some(path) = std::env::var_os(LOCK) else {
        return Ok(());
    };
    let file = open(Path::new(&path))?;
    file.try_lock()?;
    std::fs::write(std::env::var_os(READY).ok_or("no ready file")?, "held")?;
    let ms: u64 = std::env::var(HOLD_MS)?.parse()?;
    std::thread::sleep(Duration::from_millis(ms));
    Ok(())
}

fn spawn_holder(lock: &Path, ready: &Path, hold_ms: u64) -> Result<Kid, Box<dyn Error>> {
    let child = Command::new(std::env::current_exe()?)
        .args(["holder", "--exact", "--nocapture", "--test-threads", "1"])
        .env(LOCK, lock)
        .env(READY, ready)
        .env(HOLD_MS, hold_ms.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(Kid(child))
}

/// Generous: a fresh test binary can be slow to start on a loaded runner.
fn wait_for(path: &Path) -> Test {
    let start = Instant::now();
    while !path.exists() {
        if start.elapsed() > Duration::from_secs(60) {
            return Err(format!("{} never appeared", path.display()).into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

#[test]
fn a_a_handle_of_another_process_is_refused_while_the_lock_is_held() -> Test {
    let scratch = Scratch::new("a")?;
    let (lock, ready) = (scratch.0.join("x.lock"), scratch.0.join("ready"));
    let mut kid = spawn_holder(&lock, &ready, 3_000)?;
    wait_for(&ready)?;
    let file = open(&lock)?;
    assert_eq!(exclusive(&file), Tried::Refused);
    assert_eq!(shared(&file), Tried::Refused);
    kid.0.wait()?;
    assert_eq!(exclusive(&file), Tried::Granted);
    Ok(())
}

#[test]
fn b_the_lock_of_a_killed_holder_is_released() -> Test {
    let scratch = Scratch::new("b")?;
    let (lock, ready) = (scratch.0.join("x.lock"), scratch.0.join("ready"));
    let mut kid = spawn_holder(&lock, &ready, 120_000)?;
    wait_for(&ready)?;
    let file = open(&lock)?;
    assert_eq!(exclusive(&file), Tried::Refused);
    // SIGKILL on Unix, TerminateProcess on Windows.
    kid.0.kill()?;
    kid.0.wait()?;
    let start = Instant::now();
    loop {
        match exclusive(&file) {
            Tried::Granted => break,
            Tried::Refused => {}
            Tried::Failed(error) => return Err(error.into()),
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "the lock of a killed holder was not released within 20 s"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

#[test]
fn c_a_second_handle_of_the_same_process_is_refused_and_a_clone_shares_the_lock() -> Test {
    let scratch = Scratch::new("c")?;
    let lock = scratch.0.join("x.lock");
    let first = open(&lock)?;
    assert_eq!(exclusive(&first), Tried::Granted);
    let second = open(&lock)?;
    assert_eq!(exclusive(&second), Tried::Refused);
    assert_eq!(shared(&second), Tried::Refused);
    // A clone shares the open file description (Unix) or duplicates the handle (Windows): the
    // broker never clones the file of a slot. What a clone gets is printed, not asserted: the
    // documentation of `std` leaves it unspecified.
    let clone = first.try_clone()?;
    println!("c: a clone of the holding handle: {:?}", exclusive(&clone));
    drop(clone);
    drop(first);
    assert_eq!(exclusive(&second), Tried::Granted);
    Ok(())
}

#[test]
fn d_a_lock_file_removed_while_held() -> Test {
    let scratch = Scratch::new("d")?;
    let lock = scratch.0.join("x.lock");
    let first = open(&lock)?;
    assert_eq!(exclusive(&first), Tried::Granted);
    let removed = std::fs::remove_file(&lock);
    println!("d: removing the locked file: {removed:?}");
    if removed.is_ok() {
        // Windows may refuse to create a file whose deletion is pending: printed, not asserted.
        match open(&lock) {
            Ok(again) => {
                let tried = exclusive(&again);
                println!("d: a new file at the same path: {tried:?}");
                // On Unix the new file is another inode, with no lock: two holders. The broker
                // never removes a slot file.
                #[cfg(unix)]
                assert_eq!(tried, Tried::Granted);
            }
            Err(error) => println!("d: a new file at the same path cannot be opened: {error}"),
        }
    }
    drop(first);
    Ok(())
}
