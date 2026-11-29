//! Milestone J2 acceptance check (MIS-0027): two `codebase run` on one machine share a class.
//!
//! Two repositories with the same `CODEBASE_HOME` run a `heavy` task each (class `heavy`, one
//! slot). The tasks are copies of this test binary (`support/run_fixture.rs`): a heavy task
//! marks in a shared directory when it enters and leaves, and writes an `overlap` file when it
//! finds another one inside, so that the order is read from files, never from durations. The
//! first run's heavy task holds its slot until the test creates a file; the second run is
//! started then, and must print the waiting message naming the first. Every process a test
//! starts is killed when it ends, also on a panic. Windows has no signals: there the ordering
//! test runs, the Ctrl-C and `kill -9` tests are skipped.

#[path = "support/live.rs"]
mod live;
#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use live::Live;
use run_fixture::{Guard, RunRepo, Test, fx, has_git};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

/// Generous: a loaded runner is slow to start processes.
const START: Duration = Duration::from_secs(60);
const EXIT: Duration = Duration::from_secs(120);

/// The home both runs share and the directory of the marks.
struct Shared(PathBuf);

impl Shared {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "cbb-{label}-{}-{}",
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

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn home_env(&self) -> String {
        self.home().to_string_lossy().into_owned()
    }

    fn log(&self) -> String {
        fs::read_to_string(self.marks().join("log")).unwrap_or_default()
    }

    fn overlaps(&self) -> Vec<String> {
        fs::read_dir(self.marks())
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|name| name.ends_with(".overlap"))
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// Waits up to [`START`] for `path` to exist.
fn wait_for(path: &Path) -> Test {
    let start = std::time::Instant::now();
    while !path.exists() {
        if start.elapsed() > START {
            return Err(format!("{} never appeared", path.display()).into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A contract with a `heavy` task of class `heavy` and, when given, a `light` task.
fn contract(heavy: &str, light: Option<&str>) -> String {
    let mut text = format!(
        "schema = 1\n\n[tasks.heavy]\nfor = \"*\"\nrun = '''{}'''\nresources = {{ class = \"heavy\" }}\n",
        fx(heavy)
    );
    if let Some(light) = light {
        text.push_str(&format!(
            "\n[tasks.light]\nfor = \"*\"\nrun = '''{}'''\n",
            fx(light)
        ));
    }
    text
}

#[test]
fn heavy_tasks_of_two_runs_take_turns_while_their_other_tasks_overlap() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let shared = Shared::new("turns")?;
    let marks = shown(&shared.marks());
    let go = shown(&shared.file("go"));
    let (light_a, light_b) = (
        shown(&shared.file("light-a")),
        shown(&shared.file("light-b")),
    );
    let pids: Vec<PathBuf> = ["a-heavy.pid", "a-light.pid", "b-light.pid"]
        .iter()
        .map(|name| shared.file(name))
        .collect();
    let (a_heavy, a_light, b_light) = (
        shown(&shared.file("a-heavy.pid")),
        shown(&shared.file("a-light.pid")),
        shown(&shared.file("b-light.pid")),
    );
    // Each light task waits for the other's: both runs pass only if they overlap.
    let first = RunRepo::new(
        "turn-a",
        &contract(
            &format!("pid:{a_heavy},enter:1:a:{marks},wait-file:90000:{go},leave:a:{marks}"),
            Some(&format!(
                "pid:{a_light},write:{light_a},wait-file:90000:{light_b},require:{light_b}"
            )),
        ),
        &["a"],
    )?;
    let second = RunRepo::new(
        "turn-b",
        &contract(
            &format!("enter:1:b:{marks},leave:b:{marks}"),
            Some(&format!(
                "pid:{b_light},write:{light_b},wait-file:90000:{light_a},require:{light_a}"
            )),
        ),
        &["b"],
    )?;
    // The tasks run in their own process groups: killing a run does not reach them.
    let _tasks = Guard::new(pids);
    let home = shared.home_env();
    let env = [("CODEBASE_HOME", home.as_str())];
    let mut a = Live::spawn(&mut first.command(&["run", "heavy", "light", "--jobs", "2"], &env))?;
    wait_for(&shared.marks().join("a.run"))?;
    let mut b = Live::spawn(&mut second.command(&["run", "heavy", "light", "--jobs", "2"], &env))?;
    let said = b.wait_stderr("waiting for slot heavy", START)?;
    let expected = format!(
        "codebase: packages/b#heavy: waiting for slot heavy (held by pid {} (as last recorded), worktree repo, task packages/a#heavy, ",
        a.pid()
    );
    assert!(said.contains(&expected), "{said}");
    // Still waiting while the first holds the slot.
    std::thread::sleep(Duration::from_millis(500));
    assert!(!shared.marks().join("b.run").exists());
    assert!(!shared.log().contains("enter b"), "{}", shared.log());
    fs::write(&go, "")?;
    let status_a = a.finish(EXIT)?;
    let status_b = b.finish(EXIT)?;
    assert!(status_a.success(), "{}{}", a.stdout(), a.stderr());
    assert!(status_b.success(), "{}{}", b.stdout(), b.stderr());
    assert_eq!(shared.overlaps(), Vec::<String>::new());
    let log: Vec<String> = shared
        .log()
        .lines()
        .map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(log, ["enter a", "leave a", "enter b", "leave b"]);
    let summary = b.stdout();
    assert!(
        summary.contains("ok          packages/b#heavy  1 attempt, waited "),
        "{summary}"
    );
    assert!(
        summary.contains("ok          packages/b#light  1 attempt"),
        "{summary}"
    );
    Ok(())
}

#[cfg(unix)]
fn interrupt(pid: u32) -> Test {
    let pid = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .ok_or("no pid")?;
    rustix::process::kill_process(pid, rustix::process::Signal::INT)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn ctrl_c_during_the_wait_ends_the_run_with_130_and_the_slot_stays_free_for_a_third() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let shared = Shared::new("ctrlc")?;
    let go = shown(&shared.file("go"));
    let held = shown(&shared.file("held"));
    let first = RunRepo::new(
        "ctrlc-a",
        &contract(
            &format!(
                "pid:{},write:{held},wait-file:90000:{go}",
                shown(&shared.file("a.pid"))
            ),
            None,
        ),
        &["a"],
    )?;
    let _tasks = Guard::new(vec![shared.file("a.pid")]);
    let second = RunRepo::new(
        "ctrlc-b",
        &contract(&format!("write:{}", shown(&shared.file("b-ran"))), None),
        &["b"],
    )?;
    let third = RunRepo::new(
        "ctrlc-c",
        &contract(&format!("write:{}", shown(&shared.file("c-ran"))), None),
        &["c"],
    )?;
    let home = shared.home_env();
    let env = [("CODEBASE_HOME", home.as_str())];
    let mut a = Live::spawn(&mut first.command(&["run", "heavy"], &env))?;
    wait_for(&shared.file("held"))?;
    let mut b = Live::spawn(&mut second.command(&["run", "heavy"], &env))?;
    b.wait_stderr("waiting for slot heavy", START)?;
    interrupt(b.pid())?;
    let status = b.finish(EXIT)?;
    assert_eq!(status.code(), Some(130), "{}{}", b.stdout(), b.stderr());
    assert!(
        b.stdout().contains(
            "skipped     packages/b#heavy  not started: interrupted while waiting for slot heavy"
        ),
        "{}",
        b.stdout()
    );
    assert!(!shared.file("b-ran").exists());
    // The slot is still the first run's: the interrupted waiter took nothing.
    let holder = fs::read_to_string(shared.home().join("locks/slots/heavy.0.holder"))?;
    assert!(holder.contains(&format!("pid={}\n", a.pid())), "{holder}");
    fs::write(&go, "")?;
    assert!(a.finish(EXIT)?.success(), "{}", a.stderr());
    let mut c = Live::spawn(&mut third.command(&["run", "heavy"], &env))?;
    let status = c.finish(EXIT)?;
    assert!(status.success(), "{}{}", c.stdout(), c.stderr());
    assert!(!c.stderr().contains("waiting for slot"), "{}", c.stderr());
    assert!(shared.file("c-ran").exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_holder_killed_with_kill_9_lets_the_waiter_proceed() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let shared = Shared::new("kill")?;
    let go = shown(&shared.file("go"));
    let pid_file = shared.file("a.pid");
    let first = RunRepo::new(
        "kill-a",
        &contract(
            &format!("pid:{},wait-file:120000:{go}", shown(&pid_file)),
            None,
        ),
        &["a"],
    )?;
    let second = RunRepo::new(
        "kill-b",
        &contract(&format!("write:{}", shown(&shared.file("b-ran"))), None),
        &["b"],
    )?;
    // The task of the killed run outlives it (`docs/resources.md`): the guard kills it.
    let _tasks = Guard::new(vec![pid_file.clone()]);
    let home = shared.home_env();
    let env = [("CODEBASE_HOME", home.as_str())];
    let mut a = Live::spawn(&mut first.command(&["run", "heavy"], &env))?;
    run_fixture::pid_in(&pid_file, START).ok_or("the first heavy task did not start")?;
    let mut b = Live::spawn(&mut second.command(&["run", "heavy"], &env))?;
    b.wait_stderr("waiting for slot heavy", START)?;
    assert!(!shared.file("b-ran").exists());
    a.kill()?;
    let status = b.finish(EXIT)?;
    assert!(status.success(), "{}{}", b.stdout(), b.stderr());
    assert!(shared.file("b-ran").exists());
    Ok(())
}
