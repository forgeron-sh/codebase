//! Milestone J3 acceptance check (MIS-0028, NB-0042): the leftovers of the broker.
//!
//! - A slot file or a holder file swapped between the look at its path and its opening is
//!   refused: the file opened must be the one looked at (`dev` and `ino` on Unix).
//! - The temporary holder files a killed holder left are swept by the next holder of their
//!   slot, and nothing else is.
//! - `locks` and `locks/slots` are created 0700, the slot and holder files 0600 (Unix).
//! - A file at the temporary name the broker would use is never removed.
//! - `com0` and `lpt0` are refused as class names.
//!
//! Every link points at a decoy inside the test's own temporary directory, never at a system
//! path, and each test that makes one checks that the decoy is untouched and that nothing
//! appeared beside it.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use codebase_broker::{ClassName, Holder, Taken, holder_path, slots_dir, try_take};

type Test = Result<(), Box<dyn Error>>;

/// A holder file another process could have written, so that reading it would succeed.
const DECOY: &str = "pid=1\nworktree=decoy\ntask=decoy\nstarted=0\n";

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "cbl-{label}-{}-{}",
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

    #[cfg_attr(
        not(unix),
        expect(dead_code, reason = "the links are made on Unix only")
    )]
    fn decoy(&self) -> PathBuf {
        self.0.join("elsewhere").join("decoy")
    }

    /// The decoy is as it was, and nothing else appeared beside it.
    fn assert_untouched(&self) -> Test {
        assert_eq!(
            fs::read_to_string(self.0.join("elsewhere").join("decoy"))?,
            DECOY
        );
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

/// The names in a directory, sorted.
fn names(dir: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut out: Vec<String> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    Ok(out)
}

// ------------------------------------------------------------------ check, then open

/// A holder file swapped for a link to a decoy between the look at its path and its opening
/// (12 of 200 000 reads returned the decoy before MIS-0028). A thread swaps the holder file
/// of a held slot back and forth while this one reads it; no read may return the decoy.
#[cfg(unix)]
#[test]
fn a_holder_file_swapped_between_check_and_open_is_never_read() -> Test {
    use std::os::unix::fs::symlink;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use codebase_broker::holder;

    let scratch = Scratch::new("swap-holder")?;
    let home = scratch.home();
    let class = heavy()?;
    let mine = me("real");
    let Taken::Held(slot) = try_take(&home, &class, 1, &mine)? else {
        return Err("not taken".into());
    };
    let real = fs::read(holder_path(&home, &class, 0))?;
    let swap = scratch.0.join("swap");
    fs::create_dir_all(&swap)?;
    let stop = Arc::new(AtomicBool::new(false));
    let swapper = {
        let (stop, target, decoy) = (
            Arc::clone(&stop),
            holder_path(&home, &class, 0),
            scratch.decoy(),
        );
        std::thread::spawn(move || -> Result<u64, String> {
            let (link, file) = (swap.join("link"), swap.join("file"));
            let mut swaps = 0;
            while !stop.load(Ordering::Relaxed) {
                symlink(&decoy, &link).map_err(|e| e.to_string())?;
                fs::rename(&link, &target).map_err(|e| e.to_string())?;
                fs::write(&file, &real).map_err(|e| e.to_string())?;
                fs::rename(&file, &target).map_err(|e| e.to_string())?;
                swaps += 1;
            }
            Ok(swaps)
        })
    };
    let (mut reads, mut decoys) = (0_u64, 0_u64);
    let start = Instant::now();
    while reads < 400_000 && start.elapsed() < Duration::from_secs(60) {
        if let Some(found) = holder(&home, &class, 0) {
            if found.task == "decoy" {
                decoys += 1;
            } else {
                assert_eq!(found, mine);
            }
        }
        reads += 1;
    }
    stop.store(true, Ordering::Relaxed);
    let swaps = swapper.join().map_err(|_| "the swapper panicked")??;
    assert!(swaps > 0, "the holder file was never swapped");
    assert_eq!(decoys, 0, "{decoys} of {reads} reads returned the decoy");
    scratch.assert_untouched()?;
    drop(slot);
    Ok(())
}

/// A slot file swapped for a link to a decoy between the look and the opening: the take is
/// refused or takes the real file, and never locks the decoy.
#[cfg(unix)]
#[test]
fn a_slot_file_swapped_between_check_and_open_is_never_locked() -> Test {
    use std::fs::{File, TryLockError};
    use std::os::unix::fs::symlink;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use codebase_broker::{codes, slot_path};

    let scratch = Scratch::new("swap-slot")?;
    let home = scratch.home();
    let class = heavy()?;
    fs::create_dir_all(slots_dir(&home))?;
    let target = slot_path(&home, &class, 0);
    fs::write(&target, "")?;
    let swap = scratch.0.join("swap");
    fs::create_dir_all(&swap)?;
    let stop = Arc::new(AtomicBool::new(false));
    let swapper = {
        let (stop, target, decoy) = (Arc::clone(&stop), target.clone(), scratch.decoy());
        std::thread::spawn(move || -> Result<u64, String> {
            let (link, file) = (swap.join("link"), swap.join("file"));
            let mut swaps = 0;
            while !stop.load(Ordering::Relaxed) {
                symlink(&decoy, &link).map_err(|e| e.to_string())?;
                fs::rename(&link, &target).map_err(|e| e.to_string())?;
                fs::write(&file, "").map_err(|e| e.to_string())?;
                fs::rename(&file, &target).map_err(|e| e.to_string())?;
                swaps += 1;
            }
            Ok(swaps)
        })
    };
    let (mut takes, mut decoys) = (0_u64, 0_u64);
    let start = Instant::now();
    let mut failure = None;
    while takes < 100_000 && start.elapsed() < Duration::from_secs(60) {
        match try_take(&home, &class, 1, &me("a")) {
            Ok(Taken::Held(slot)) => {
                // The decoy is locked when, and only when, the take went through the link.
                let decoy = File::open(scratch.decoy())?;
                match decoy.try_lock() {
                    Ok(()) => decoy.unlock()?,
                    Err(TryLockError::WouldBlock) => decoys += 1,
                    Err(TryLockError::Error(error)) => return Err(error.into()),
                }
                drop(slot);
            }
            Ok(Taken::Busy(_)) => {
                failure = Some("busy with no other holder".to_owned());
            }
            Err(error) => {
                if error.code != codes::SLOT {
                    failure = Some(format!("{}: {}", error.code, error.what));
                }
            }
        }
        takes += 1;
    }
    stop.store(true, Ordering::Relaxed);
    let swaps = swapper.join().map_err(|_| "the swapper panicked")??;
    assert!(swaps > 0, "the slot file was never swapped");
    assert_eq!(failure, None);
    assert_eq!(decoys, 0, "{decoys} of {takes} takes locked the decoy");
    scratch.assert_untouched()?;
    Ok(())
}

// ------------------------------------------------------------- temporary holder files

/// A pid that is not this process's, as the broker writes one.
fn other_pid() -> String {
    std::process::id().wrapping_add(1).max(1).to_string()
}

#[test]
fn the_temporary_files_of_a_held_slot_are_swept_and_nothing_else() -> Test {
    let scratch = Scratch::new("sweep")?;
    let home = scratch.home();
    let class = heavy()?;
    let dir = slots_dir(&home);
    fs::create_dir_all(&dir)?;
    let other = other_pid();
    let leftover = format!("heavy.0.holder.{other}.3.tmp");
    let kept = [
        // Another slot, another class: not held, not swept.
        format!("heavy.1.holder.{other}.3.tmp"),
        format!("other.0.holder.{other}.3.tmp"),
        // A name of this process: a file it did not create, never removed.
        format!("heavy.0.holder.{}.999999.tmp", std::process::id()),
        // Names that are not those of the broker's temporary files.
        format!("heavy.0.holder.{other}.3.tmp.bak"),
        format!("heavy.0.holder.{other}.3.tmpx"),
        format!("heavy.0.holder.{other}.tmp"),
        format!("heavy.0.holder..3.tmp"),
        format!("heavy.0.holder.{other}..tmp"),
        format!("heavy.0.holder.x{other}.3.tmp"),
        format!("heavy.0.holder.+{other}.3.tmp"),
        format!("heavy.0.holder.0{other}.3.tmp"),
        format!("heavy.0.holder.{other}.03.tmp"),
        format!("heavy.0.holder.{other}.3.4.tmp"),
        format!("heavy.0.holder.99999999999.3.tmp"),
        format!("heavy.00.holder.{other}.3.tmp"),
        format!("xheavy.0.holder.{other}.3.tmp"),
        format!("heavy.0.holder.{other}.3"),
        "notes.txt".to_owned(),
    ];
    for name in std::iter::once(&leftover).chain(&kept) {
        fs::write(dir.join(name), format!("kept: {name}\n"))?;
    }
    // A directory at a matching name is not a file of the broker.
    let directory = format!("heavy.0.holder.{other}.4.tmp");
    fs::create_dir(dir.join(&directory))?;
    fs::write(dir.join(&directory).join("inside"), "inside\n")?;

    let Taken::Held(slot) = try_take(&home, &class, 1, &me("a"))? else {
        return Err("not taken".into());
    };
    assert!(!dir.join(&leftover).exists(), "{leftover} was not swept");
    for name in &kept {
        assert_eq!(
            fs::read_to_string(dir.join(name))?,
            format!("kept: {name}\n"),
            "{name}"
        );
    }
    assert_eq!(
        fs::read_to_string(dir.join(&directory).join("inside"))?,
        "inside\n"
    );
    let mut expected: Vec<String> = kept.to_vec();
    expected.extend([
        directory.clone(),
        "heavy.0.holder".to_owned(),
        "heavy.0.lock".to_owned(),
    ]);
    expected.sort();
    assert_eq!(names(&dir)?, expected);

    // While the slot is held by another take, a waiter sweeps nothing.
    let late = format!("heavy.0.holder.{other}.5.tmp");
    fs::write(dir.join(&late), "late\n")?;
    assert!(matches!(
        try_take(&home, &class, 1, &me("b"))?,
        Taken::Busy(_)
    ));
    assert_eq!(fs::read_to_string(dir.join(&late))?, "late\n");
    drop(slot);
    // The next holder does.
    let Taken::Held(slot) = try_take(&home, &class, 1, &me("c"))? else {
        return Err("not taken".into());
    };
    assert!(!dir.join(&late).exists(), "{late} was not swept");
    drop(slot);
    scratch.assert_untouched()?;
    Ok(())
}

/// A link at a matching name is not a file of the broker either: it is left, and its target
/// with it.
#[cfg(unix)]
#[test]
fn a_link_at_a_temporary_name_is_not_swept_nor_followed() -> Test {
    use std::os::unix::fs::symlink;

    let scratch = Scratch::new("sweep-link")?;
    let home = scratch.home();
    let dir = slots_dir(&home);
    fs::create_dir_all(&dir)?;
    let link = dir.join(format!("heavy.0.holder.{}.3.tmp", other_pid()));
    symlink(scratch.decoy(), &link)?;
    let Taken::Held(slot) = try_take(&home, &heavy()?, 1, &me("a"))? else {
        return Err("not taken".into());
    };
    assert!(fs::symlink_metadata(&link)?.file_type().is_symlink());
    drop(slot);
    scratch.assert_untouched()?;
    Ok(())
}

/// The broker never removes a file it did not create: a file at the temporary name its next
/// write would use stays as it is (before MIS-0028, `write_holder` removed it when its own
/// `create_new` failed). The first names of this process are taken: under nextest each test
/// is a process of its own, so the first write uses the first of them.
#[test]
fn a_file_planted_at_a_temporary_name_is_never_removed() -> Test {
    let scratch = Scratch::new("planted")?;
    let home = scratch.home();
    let dir = slots_dir(&home);
    fs::create_dir_all(&dir)?;
    let pid = std::process::id();
    let planted: Vec<String> = (0..64)
        .map(|n| format!("heavy.0.holder.{pid}.{n}.tmp"))
        .collect();
    for name in &planted {
        fs::write(dir.join(name), "planted\n")?;
    }
    let Taken::Held(slot) = try_take(&home, &heavy()?, 1, &me("a"))? else {
        return Err("not taken".into());
    };
    for name in &planted {
        assert_eq!(fs::read_to_string(dir.join(name))?, "planted\n", "{name}");
    }
    drop(slot);
    let mut expected = planted.clone();
    expected.push("heavy.0.lock".to_owned());
    let mut found = names(&dir)?;
    found.retain(|name| name != "heavy.0.holder");
    expected.sort();
    assert_eq!(found, expected);
    Ok(())
}

// --------------------------------------------------------------------------- modes

/// The environment variable that makes [`modes_child`] take a slot under that home.
#[cfg(unix)]
const MODES_HOME: &str = "BROKER_MODES_HOME";

/// The child of [`created_modes_are_0700_and_0600_under_umask_000`]: nothing unless started
/// by it, with the umask 000.
#[cfg(unix)]
#[test]
fn modes_child() -> Test {
    let Some(home) = std::env::var_os(MODES_HOME) else {
        return Ok(());
    };
    let home = PathBuf::from(home);
    // A plain file, to show the umask is 000 in this process.
    fs::write(home.join("probe"), "")?;
    let Taken::Held(slot) = try_take(&home, &heavy()?, 1, &me("a"))? else {
        return Err("not taken".into());
    };
    drop(slot);
    Ok(())
}

#[cfg(unix)]
#[test]
fn created_modes_are_0700_and_0600_under_umask_000() -> Test {
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};

    let scratch = Scratch::new("modes")?;
    let home = scratch.home();
    // `std` cannot set the umask; `sh` sets it for the copy of this binary it starts.
    let output = Command::new("sh")
        .arg("-c")
        .arg("umask 000 && exec \"$0\" modes_child --exact --nocapture --test-threads 1")
        .arg(std::env::current_exe()?)
        .env(MODES_HOME, &home)
        .stdin(Stdio::null())
        .output()?;
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let mode = |path: &Path| -> Result<u32, Box<dyn Error>> {
        Ok(fs::symlink_metadata(path)?.permissions().mode() & 0o777)
    };
    assert_eq!(mode(&home.join("probe"))?, 0o666, "the umask was not 000");
    let class = heavy()?;
    assert_eq!(mode(&home.join("locks"))?, 0o700, "locks");
    assert_eq!(mode(&slots_dir(&home))?, 0o700, "locks/slots");
    assert_eq!(
        mode(&codebase_broker::slot_path(&home, &class, 0))?,
        0o600,
        "the slot file"
    );
    assert_eq!(
        mode(&holder_path(&home, &class, 0))?,
        0o600,
        "the holder file"
    );
    Ok(())
}

// ------------------------------------------------------------------------ class names

#[test]
fn com0_and_lpt0_are_refused_as_class_names() {
    for reserved in ["com0", "lpt0"] {
        let refused = ClassName::new(reserved);
        assert!(refused.is_err(), "`{reserved}` is accepted");
        if let Err(why) = refused {
            assert!(why.0.contains("`com0` to `com9`"), "{why}");
            assert!(why.0.contains("`lpt0` to `lpt9`"), "{why}");
        }
    }
    for fine in ["com", "com10", "lpt00", "com0x"] {
        assert!(ClassName::new(fine).is_ok(), "`{fine}` is refused");
    }
}
