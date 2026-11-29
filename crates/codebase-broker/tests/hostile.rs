//! What another user of `$CODEBASE_HOME/locks/slots` may plant there (MIS-0027, review B1): a
//! symbolic link at a holder file, at a slot file or at the directory, or a FIFO at a holder
//! file. The broker never writes, creates or locks through a link and never blocks on a FIFO:
//! it refuses, or replaces the holder file by a regular one.
//!
//! Every link points at a decoy inside the test's own temporary directory, never at a system
//! path, and each test checks that the decoy is untouched. Unix only: creating a symbolic link
//! on Windows needs a privilege the runners may not have.
#![cfg(unix)]

use std::error::Error;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use codebase_broker::{
    BrokerError, ClassName, Holder, Taken, codes, holder, holder_path, slot_path, slots_dir,
    try_take,
};

type Test = Result<(), Box<dyn Error>>;

const DECOY: &str = "a decoy that must not change\n";

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "cbh-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(dir.join("home"))?;
        fs::create_dir_all(dir.join("elsewhere"))?;
        fs::write(dir.join("elsewhere").join("decoy"), DECOY)?;
        Ok(Self(dir))
    }

    fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    fn decoy(&self) -> PathBuf {
        self.0.join("elsewhere").join("decoy")
    }

    /// The decoy is as it was, and nothing else appeared beside it.
    fn assert_untouched(&self) -> Test {
        assert_eq!(fs::read_to_string(self.decoy())?, DECOY);
        let beside: Vec<String> = fs::read_dir(self.0.join("elsewhere"))?
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(beside, ["decoy"]);
        Ok(())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn heavy() -> Result<ClassName, Box<dyn Error>> {
    ClassName::new("heavy").map_err(|e| e.to_string().into())
}

fn me(task: &str) -> Holder {
    Holder {
        pid: std::process::id(),
        worktree: "feat-x".to_owned(),
        task: task.to_owned(),
        started: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    }
}

fn refused(result: Result<Taken, BrokerError>) -> Result<BrokerError, Box<dyn Error>> {
    match result {
        Ok(taken) => Err(format!("not refused: {taken:?}").into()),
        Err(error) => Ok(error),
    }
}

#[test]
fn a_link_at_the_holder_file_is_replaced_never_written_through() -> Test {
    let scratch = Scratch::new("holder")?;
    let home = scratch.home();
    fs::create_dir_all(slots_dir(&home))?;
    let path = holder_path(&home, &heavy()?, 0);
    symlink(scratch.decoy(), &path)?;
    let mine = me("a");
    let Taken::Held(slot) = try_take(&home, &heavy()?, 1, &mine)? else {
        return Err("not taken".into());
    };
    scratch.assert_untouched()?;
    let meta = fs::symlink_metadata(&path)?;
    assert!(meta.file_type().is_file(), "{meta:?}");
    assert_eq!(holder(&home, &heavy()?, 0), Some(mine));
    drop(slot);
    Ok(())
}

#[test]
fn a_link_at_a_slot_file_is_refused_and_nothing_is_created_elsewhere() -> Test {
    let scratch = Scratch::new("slot")?;
    let home = scratch.home();
    fs::create_dir_all(slots_dir(&home))?;
    // To an existing file, then dangling.
    symlink(scratch.decoy(), slot_path(&home, &heavy()?, 0))?;
    let error = refused(try_take(&home, &heavy()?, 1, &me("a")))?;
    assert_eq!(error.code, codes::SLOT);
    // Named relative to the home.
    assert_eq!(error.file, "locks/slots/heavy.0.lock");
    scratch.assert_untouched()?;
    fs::remove_file(slot_path(&home, &heavy()?, 0))?;
    symlink(
        scratch.0.join("elsewhere").join("created"),
        slot_path(&home, &heavy()?, 0),
    )?;
    let error = refused(try_take(&home, &heavy()?, 1, &me("a")))?;
    assert_eq!(error.code, codes::SLOT);
    scratch.assert_untouched()?;
    Ok(())
}

#[test]
fn a_linked_slots_or_locks_directory_is_refused() -> Test {
    for linked in ["locks/slots", "locks"] {
        let scratch = Scratch::new("dir")?;
        let home = scratch.home();
        let link = home.join(linked);
        if let Some(parent) = link.parent() {
            fs::create_dir_all(parent)?;
        }
        symlink(scratch.0.join("elsewhere"), &link)?;
        let error = refused(try_take(&home, &heavy()?, 1, &me("a")))?;
        assert_eq!(error.code, codes::SLOT, "{linked}");
        assert_eq!(error.file, linked);
        scratch.assert_untouched()?;
    }
    Ok(())
}

/// Makes a FIFO at `path` with `mkfifo`; false when it cannot (no `mkfifo`).
fn mkfifo(path: &Path) -> bool {
    Command::new("mkfifo")
        .arg(path)
        .status()
        .is_ok_and(|s| s.success())
}

#[test]
fn a_fifo_at_the_holder_file_never_blocks_a_waiter() -> Test {
    let scratch = Scratch::new("fifo")?;
    let home = scratch.home();
    let Taken::Held(slot) = try_take(&home, &heavy()?, 1, &me("a"))? else {
        return Err("not taken".into());
    };
    let path = holder_path(&home, &heavy()?, 0);
    fs::remove_file(&path)?;
    if !mkfifo(&path) {
        eprintln!("skipped: mkfifo is not available");
        return Ok(());
    }
    let (sender, receiver) = mpsc::channel();
    let waiter_home = home.clone();
    std::thread::spawn(move || {
        let taken = heavy().map_err(|e| e.to_string()).and_then(|class| {
            try_take(&waiter_home, &class, 1, &me("b")).map_err(|e| e.to_string())
        });
        sender.send(taken.map(|t| format!("{t:?}"))).ok();
    });
    match receiver.recv_timeout(Duration::from_secs(10)) {
        Ok(taken) => assert_eq!(taken?, "Busy(None)"),
        Err(_) => {
            // Opening the FIFO for writing lets the blocked reader go, so the process ends.
            fs::OpenOptions::new().write(true).open(&path).ok();
            return Err("a waiter blocks on a FIFO at the holder file".into());
        }
    }
    // A FIFO at a slot file is refused.
    let other = ClassName::new("other").map_err(|e| e.to_string())?;
    if !mkfifo(&slot_path(&home, &other, 0)) {
        return Err("mkfifo worked once and not twice".into());
    }
    let error = refused(try_take(&home, &other, 1, &me("c")))?;
    assert_eq!(error.code, codes::SLOT);
    drop(slot);
    Ok(())
}
