//! Milestone J1 acceptance check (MIS-0027): the broker gives and takes slots.
//!
//! The competing processes are this test binary re-run on its own `competitor` test, which
//! takes a slot of a class with the broker (trying again every 20 ms), marks under a shared
//! directory that it holds it, holds it for a while or until a file appears, and exits. A
//! competitor that finds another one marked as holding beyond `max_concurrent` writes an
//! `overlap` file: the ordering is read from files, never from durations. Every process a test
//! starts is killed when the test ends, also on a panic.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use codebase_broker::{
    ClassName, Holder, Taken, elapsed_text, holder, holder_path, slot_path, slots_dir, try_take,
    worktree_label,
};

type Test = Result<(), Box<dyn Error>>;

const HOME: &str = "BROKER_HOME";
const CLASS: &str = "BROKER_CLASS";
const MAX: &str = "BROKER_MAX";
const NAME: &str = "BROKER_NAME";
const MARKS: &str = "BROKER_MARKS";
/// `<ms>` or `until:<file>`.
const HOLD: &str = "BROKER_HOLD";

/// Generous: test binaries can be slow to start on a loaded runner.
const LONG: Duration = Duration::from_secs(60);

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "cbk-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(dir.join("home"))?;
        fs::create_dir_all(dir.join("marks"))?;
        Ok(Self(dir))
    }

    fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    fn marks(&self) -> PathBuf {
        self.0.join("marks")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// The competitors of a test, killed when it ends.
#[derive(Default)]
struct Kids(Vec<Child>);

impl Drop for Kids {
    fn drop(&mut self) {
        for child in &mut self.0 {
            child.kill().ok();
            child.wait().ok();
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn class(name: &str) -> Result<ClassName, Box<dyn Error>> {
    ClassName::new(name).map_err(|e| format!("`{name}`: {e}").into())
}

fn me(task: &str) -> Holder {
    Holder {
        pid: std::process::id(),
        worktree: "feat-x".to_owned(),
        task: task.to_owned(),
        started: now(),
    }
}

/// The competitor's own test: nothing unless this binary was started by [`compete`].
#[test]
fn competitor() -> Test {
    let Some(home) = std::env::var_os(HOME) else {
        return Ok(());
    };
    let home = PathBuf::from(home);
    let class = class(&std::env::var(CLASS)?)?;
    let max: u32 = std::env::var(MAX)?.parse()?;
    let name = std::env::var(NAME)?;
    let marks = PathBuf::from(std::env::var_os(MARKS).ok_or("no marks")?);
    let hold = std::env::var(HOLD)?;
    let me = me(&format!("task-{name}"));
    let mut said = false;
    let slot = loop {
        match try_take(&home, &class, max, &me)? {
            Taken::Held(slot) => break slot,
            Taken::Busy(holder) => {
                if !said {
                    said = true;
                    let text = holder.map_or_else(String::new, |h| h.describe(now()));
                    fs::write(marks.join(format!("{name}.waiting")), text)?;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    };
    // Marked as holding, then counted: two competitors that hold at once both see two marks.
    fs::write(marks.join(format!("{name}.run")), "")?;
    let holding = fs::read_dir(&marks)?
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".run"))
        .count();
    if holding > usize::try_from(max)? {
        fs::write(marks.join(format!("{name}.overlap")), holding.to_string())?;
    }
    fs::write(marks.join(format!("{name}.held")), slot.index().to_string())?;
    if let Some(file) = hold.strip_prefix("until:") {
        let start = Instant::now();
        while !Path::new(file).exists() && start.elapsed() < Duration::from_secs(120) {
            std::thread::sleep(Duration::from_millis(20));
        }
    } else {
        std::thread::sleep(Duration::from_millis(hold.parse()?));
    }
    fs::remove_file(marks.join(format!("{name}.run")))?;
    // The slot is released when the process exits.
    Ok(())
}

fn compete(
    scratch: &Scratch,
    class: &str,
    max: u32,
    name: &str,
    hold: &str,
) -> Result<Child, Box<dyn Error>> {
    Ok(Command::new(std::env::current_exe()?)
        .args([
            "competitor",
            "--exact",
            "--nocapture",
            "--test-threads",
            "1",
        ])
        .env(HOME, scratch.home())
        .env(CLASS, class)
        .env(MAX, max.to_string())
        .env(NAME, name)
        .env(MARKS, scratch.marks())
        .env(HOLD, hold)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?)
}

fn wait_for(path: &Path) -> Test {
    let start = Instant::now();
    while !path.exists() {
        if start.elapsed() > LONG {
            return Err(format!("{} never appeared", path.display()).into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

fn wait_exit(child: &mut Child) -> Result<bool, Box<dyn Error>> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status.success());
        }
        if start.elapsed() > LONG {
            return Err("a competitor did not exit".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn overlaps(marks: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut found: Vec<String> = fs::read_dir(marks)?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".overlap"))
        .collect();
    found.sort();
    Ok(found)
}

#[test]
fn at_most_max_concurrent_processes_hold_a_class_at_once() -> Test {
    let scratch = Scratch::new("max")?;
    let mut kids = Kids::default();
    for name in ["p1", "p2", "p3", "p4", "p5"] {
        kids.0.push(compete(&scratch, "pool", 2, name, "300")?);
    }
    for child in &mut kids.0 {
        assert!(wait_exit(child)?, "a competitor failed");
    }
    assert_eq!(overlaps(&scratch.marks())?, Vec::<String>::new());
    for name in ["p1", "p2", "p3", "p4", "p5"] {
        assert!(scratch.marks().join(format!("{name}.held")).exists());
    }
    // Two slot files, never more, and never removed.
    let pool = class("pool")?;
    assert!(slot_path(&scratch.home(), &pool, 0).exists());
    assert!(slot_path(&scratch.home(), &pool, 1).exists());
    assert!(!slot_path(&scratch.home(), &pool, 2).exists());
    Ok(())
}

#[test]
fn the_second_process_waits_and_gets_the_slot_when_the_first_exits() -> Test {
    let scratch = Scratch::new("wait")?;
    let go = scratch.0.join("go");
    let mut kids = Kids::default();
    kids.0.push(compete(
        &scratch,
        "heavy",
        1,
        "first",
        &format!("until:{}", go.display()),
    )?);
    wait_for(&scratch.marks().join("first.held"))?;
    kids.0.push(compete(&scratch, "heavy", 1, "second", "0")?);
    let waiting = scratch.marks().join("second.waiting");
    wait_for(&waiting)?;
    // It says whom it waits for: the first, from its holder file.
    let said = fs::read_to_string(&waiting)?;
    assert!(said.starts_with("held by pid "), "{said}");
    assert!(
        said.contains(", worktree feat-x, task task-first, "),
        "{said}"
    );
    std::thread::sleep(Duration::from_millis(300));
    assert!(!scratch.marks().join("second.held").exists());
    fs::write(&go, "")?;
    let [first, second] = kids.0.as_mut_slice() else {
        return Err("two competitors".into());
    };
    assert!(wait_exit(first)?);
    assert!(wait_exit(second)?);
    assert!(scratch.marks().join("second.held").exists());
    assert_eq!(overlaps(&scratch.marks())?, Vec::<String>::new());
    Ok(())
}

#[test]
fn the_slot_of_a_killed_holder_is_free_within_a_bounded_time() -> Test {
    let scratch = Scratch::new("kill")?;
    let mut kids = Kids::default();
    kids.0
        .push(compete(&scratch, "heavy", 1, "victim", "120000")?);
    wait_for(&scratch.marks().join("victim.held"))?;
    let heavy = class("heavy")?;
    let mine = me("survivor");
    assert!(matches!(
        try_take(&scratch.home(), &heavy, 1, &mine)?,
        Taken::Busy(Some(_))
    ));
    let victim = kids.0.first_mut().ok_or("no victim")?;
    // `kill -9` on Unix, `TerminateProcess` on Windows: no cleanup runs.
    victim.kill()?;
    victim.wait()?;
    let start = Instant::now();
    let slot = loop {
        if let Taken::Held(slot) = try_take(&scratch.home(), &heavy, 1, &mine)? {
            break slot;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "the slot of a killed holder was not free within 20 s"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(slot.index(), 0);
    // The stale holder file of the victim was overwritten.
    assert_eq!(
        holder(&scratch.home(), &heavy, 0).map(|h| h.task),
        Some("survivor".to_owned())
    );
    Ok(())
}

#[test]
fn the_holder_file_tells_pid_task_and_time_and_is_ignored_when_its_lock_is_free() -> Test {
    let scratch = Scratch::new("holder")?;
    let home = scratch.home();
    let heavy = class("heavy")?;
    // A stale holder file, of a process that ended: its lock is free.
    fs::create_dir_all(slots_dir(&home))?;
    fs::write(
        holder_path(&home, &heavy, 0),
        "pid=4312\nworktree=old\ntask=gone\nstarted=1\n",
    )?;
    assert_eq!(holder(&home, &heavy, 0), None, "a stale holder is trusted");
    let mut mine = me("packages/a#test");
    mine.started = now().saturating_sub(130);
    let Taken::Held(slot) = try_take(&home, &heavy, 1, &mine)? else {
        return Err("the slot of a stale holder is not free".into());
    };
    let read = holder(&home, &heavy, 0).ok_or("no holder while held")?;
    assert_eq!(read, mine);
    let text = read.describe(mine.started + 130);
    assert_eq!(
        text,
        format!(
            "held by pid {} (as last recorded), worktree feat-x, task packages/a#test, 2m10s",
            std::process::id()
        )
    );
    // A waiter is told the same.
    match try_take(&home, &heavy, 1, &me("other"))? {
        Taken::Busy(Some(busy)) => assert_eq!(busy, mine),
        Taken::Busy(None) | Taken::Held(_) => return Err("not told the holder".into()),
    }
    drop(slot);
    assert_eq!(
        holder(&home, &heavy, 0),
        None,
        "a released slot has a holder"
    );
    Ok(())
}

#[test]
fn an_unreadable_holder_file_is_no_holder_and_a_control_character_cannot_forge_a_line() -> Test {
    let scratch = Scratch::new("forge")?;
    let home = scratch.home();
    let heavy = class("heavy")?;
    let forged = Holder {
        pid: 7,
        worktree: "w\nstarted=1".to_owned(),
        task: "t\u{1b}[2J".to_owned(),
        started: now(),
    };
    let Taken::Held(slot) = try_take(&home, &heavy, 1, &forged)? else {
        return Err("not taken".into());
    };
    let read = holder(&home, &heavy, 0).ok_or("no holder")?;
    assert!(!read.worktree.contains('\n'), "{read:?}");
    assert!(!read.task.contains('\u{1b}'), "{read:?}");
    assert!(read.started > 1, "a value forged a line: {read:?}");
    // Garbage in the holder file of a held slot: the waiter is told nothing about it.
    fs::write(holder_path(&home, &heavy, 0), "not a holder\n")?;
    assert!(matches!(
        try_take(&home, &heavy, 1, &me("other"))?,
        Taken::Busy(None)
    ));
    drop(slot);
    Ok(())
}

#[test]
fn a_slot_is_not_taken_twice_inside_one_process() -> Test {
    let scratch = Scratch::new("twice")?;
    let home = scratch.home();
    let heavy = class("heavy")?;
    let Taken::Held(first) = try_take(&home, &heavy, 1, &me("a"))? else {
        return Err("not taken".into());
    };
    // S1 (c): each take opens its own handle, which the lock of the first refuses.
    assert!(matches!(
        try_take(&home, &heavy, 1, &me("b"))?,
        Taken::Busy(_)
    ));
    // With two slots, the second take gets the other one.
    let Taken::Held(second) = try_take(&home, &heavy, 2, &me("b"))? else {
        return Err("the second slot is not free".into());
    };
    assert_eq!((first.index(), second.index()), (0, 1));
    // Another class is independent.
    assert!(matches!(
        try_take(&home, &class("other")?, 1, &me("c"))?,
        Taken::Held(_)
    ));
    drop(first);
    assert!(matches!(
        try_take(&home, &heavy, 1, &me("d"))?,
        Taken::Held(_)
    ));
    drop(second);
    Ok(())
}

#[test]
fn a_class_name_that_is_not_valid_never_reaches_a_path() -> Test {
    for good in [
        "heavy",
        "a",
        "db_2",
        "net-io",
        "com",
        "con1",
        "lpt10",
        "x".repeat(64).as_str(),
    ] {
        assert_eq!(class(good)?.as_str(), good);
    }
    for bad in [
        "",
        "-heavy",
        ".heavy",
        "..",
        "../x",
        "a/b",
        "a\\b",
        "a.b",
        "a b",
        "a\0b",
        "a\nb",
        "C:x",
        "heavé",
        "x".repeat(65).as_str(),
        // Upper case: `Heavy` and `heavy` would share files on a case-insensitive system.
        "Heavy",
        "HEAVY",
        // The names Windows reserves for devices.
        "con",
        "prn",
        "aux",
        "nul",
        "com1",
        "com9",
        "lpt1",
        "lpt9",
    ] {
        assert!(ClassName::new(bad).is_err(), "`{bad:?}` is accepted");
    }
    Ok(())
}

#[test]
fn the_texts_of_the_waiting_message() {
    assert_eq!(elapsed_text(0), "0s");
    assert_eq!(elapsed_text(45), "45s");
    assert_eq!(elapsed_text(130), "2m10s");
    assert_eq!(elapsed_text(3_900), "1h5m");
    assert_eq!(
        worktree_label(Path::new("/home/someone/src/feat-x")),
        "feat-x"
    );
    assert_eq!(worktree_label(Path::new("/")), "?");
    let start = 1_764_000_000;
    let mut holder = Holder {
        pid: 4312,
        worktree: "feat-x".to_owned(),
        task: "test".to_owned(),
        started: start,
    };
    // The holder file is a hint: it may be the last one recorded, not the current holder's.
    assert_eq!(
        holder.describe(start + 130),
        "held by pid 4312 (as last recorded), worktree feat-x, task test, 2m10s"
    );
    // A start that cannot be right gives no time: in the future (another clock), 0, or a
    // value cut short.
    for (started, now) in [(start, start - 10), (0, start), (17, start)] {
        holder.started = started;
        assert_eq!(
            holder.describe(now),
            "held by pid 4312 (as last recorded), worktree feat-x, task test",
            "started {started}"
        );
    }
}

#[test]
fn a_holder_file_that_cannot_be_replaced_leaves_no_old_data_to_show() -> Test {
    let scratch = Scratch::new("unwritable")?;
    let home = scratch.home();
    let heavy = class("heavy")?;
    // A non-empty directory at the holder path: no holder can replace it, root included.
    let blocked = holder_path(&home, &heavy, 0);
    fs::create_dir_all(&blocked)?;
    fs::write(blocked.join("pid=1"), "")?;
    let Taken::Held(slot) = try_take(&home, &heavy, 1, &me("a"))? else {
        return Err("not taken".into());
    };
    assert!(matches!(
        try_take(&home, &heavy, 1, &me("b"))?,
        Taken::Busy(None)
    ));
    assert!(blocked.join("pid=1").exists(), "the directory was emptied");
    drop(slot);
    Ok(())
}

#[test]
fn a_slot_held_by_a_process_that_writes_no_holder_file_shows_the_last_recorded_one() -> Test {
    let scratch = Scratch::new("silent")?;
    let home = scratch.home();
    let heavy = class("heavy")?;
    fs::create_dir_all(slots_dir(&home))?;
    fs::write(
        holder_path(&home, &heavy, 0),
        "pid=1\nworktree=OLD-WORKTREE\ntask=OLD-TASK\nstarted=1764000000\n",
    )?;
    // Locked as another program would, with no holder file of its own.
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(slot_path(&home, &heavy, 0))?;
    file.try_lock()?;
    let Taken::Busy(Some(old)) = try_take(&home, &heavy, 1, &me("b"))? else {
        return Err("the last recorded holder is not shown".into());
    };
    assert_eq!(old.pid, 1);
    let said = old.describe(1_764_000_130);
    assert!(
        said.starts_with("held by pid 1 (as last recorded), "),
        "{said}"
    );
    drop(file);
    Ok(())
}
