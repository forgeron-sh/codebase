//! Milestone J5 of MIS-0055 (DEC-0061, DEC-0063): the store is shared across worktrees and holds
//! under concurrency.
//!
//! Two `git worktree`s of one repository share one `CODEBASE_HOME`: a task run in the first is a
//! hit in the second, with its outputs restored there. Fifty rounds of two concurrent processes
//! store and restore the same task and always leave the same outputs, a store that holds one
//! usable record, and no temporary file. A run killed while its task runs leaves a store the
//! next run uses. A store that cannot be written does not stop a run.
//!
//! The tasks are copies of this test binary (`support/run_fixture.rs`); the counter of a task
//! lives beside the repository. Windows runs the kill part as far as `std` allows (`Child::kill`)
//! and skips the permission part, which needs `chmod`, with a message.

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

const TARGET: &str = "packages/a#build";

/// A repository whose task `build` counts its runs, and writes `out/a.txt` from a file of its
/// own project, with a second worktree of it.
struct Pair {
    repo: RunRepo,
    first: PathBuf,
    second: PathBuf,
    counter: PathBuf,
}

impl Pair {
    fn new(label: &str, actions: &str) -> Result<Self, Box<dyn Error>> {
        let repo = RunRepo::new(label, "schema = 1\n", &["a", "b"])?;
        let counter = repo.root.join("counter");
        let actions = actions
            .replace("COUNT", &format!("append:build:{}", counter.display()))
            .replace(
                "STARTED",
                &format!("put:{}:1", repo.root.join("started").display()),
            )
            .replace(
                "GO",
                &format!("wait-file:60000:{}", repo.root.join("go").display()),
            );
        repo.write(
            "codebase.toml",
            &format!(
                "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"src/**\"]\noutputs = [\"out/**\"]\n",
                fx(&actions).replace(run_fixture::FX, &repo.fixture.to_string_lossy())
            ),
        )?;
        repo.write("packages/a/src/in.txt", "1\n")?;
        git(&repo.dir, &["add", "-A"])?;
        git(&repo.dir, &["commit", "-q", "-m", "tasks"])?;
        let second = repo.root.join("second");
        git(
            &repo.dir,
            &[
                "worktree",
                "add",
                "-q",
                &second.to_string_lossy(),
                "-b",
                "other",
            ],
        )?;
        Ok(Self {
            first: repo.dir.clone(),
            second,
            counter,
            repo,
        })
    }

    /// `codebase run <TARGET> --jobs 1 --json <file> --cache` in `dir`.
    fn command(&self, dir: &Path, json: &Path, extra: &[&str]) -> Command {
        let json = json.to_string_lossy().into_owned();
        let mut args = vec!["run", TARGET, "--jobs", "1", "--json", &json, "--cache"];
        args.extend_from_slice(extra);
        let mut command = self.repo.command(&args, &[]);
        command.current_dir(dir);
        command
    }

    fn go(&self, dir: &Path, name: &str) -> Result<(Output, PathBuf), Box<dyn Error>> {
        let json = self.repo.root.join(format!("{name}.json"));
        let output = self.command(dir, &json, &[]).output()?;
        Ok((output, json))
    }

    fn runs(&self) -> usize {
        fs::read_to_string(&self.counter).map_or(0, |text| text.lines().count())
    }

    fn records(&self) -> usize {
        count_files(&self.repo.home.join("cache").join("ac"))
    }
}

fn count_files(dir: &Path) -> usize {
    fs::read_dir(dir).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .map(|entry| {
                let path = entry.path();
                if path.is_dir() { count_files(&path) } else { 1 }
            })
            .sum()
    })
}

fn status_of(json: &Path) -> Result<String, Box<dyn Error>> {
    let document: serde_json::Value = serde_json::from_str(&fs::read_to_string(json)?)?;
    let tasks = document
        .get("tasks")
        .and_then(serde_json::Value::as_array)
        .ok_or("no tasks")?;
    let task = tasks
        .iter()
        .find(|task| task.get("id").and_then(serde_json::Value::as_str) == Some(TARGET))
        .ok_or("no task")?;
    Ok(task
        .get("cache")
        .and_then(|cache| cache.get("status"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("none")
        .to_owned())
}

fn git(dir: &Path, args: &[&str]) -> Test {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}

/// Files under `dir` (relative path and bytes), in order.
type Files = Vec<(String, Vec<u8>)>;

fn tree(dir: &Path) -> Result<Files, Box<dyn Error>> {
    fn walk(root: &Path, dir: &Path, into: &mut Files) -> Test {
        let mut entries = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                walk(root, &path, into)?;
            } else {
                let name = path
                    .strip_prefix(root)?
                    .to_string_lossy()
                    .replace('\\', "/");
                into.push((name, fs::read(&path)?));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    if dir.exists() {
        walk(dir, dir, &mut files)?;
    }
    Ok(files)
}

#[test]
fn a_task_run_in_one_worktree_is_a_hit_in_the_other() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let pair = Pair::new("wt-hit", "COUNT,put:out/a.txt:made,out:built")?;
    let (first, first_json) = pair.go(&pair.first, "first")?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    assert_eq!(status_of(&first_json)?, "miss");
    assert_eq!(pair.runs(), 1);
    assert_eq!(pair.records(), 1);

    let (second, second_json) = pair.go(&pair.second, "second")?;
    assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
    assert_eq!(
        status_of(&second_json)?,
        "hit",
        "{}{}",
        out(&second),
        err(&second)
    );
    assert_eq!(pair.runs(), 1, "the task ran again in the second worktree");
    assert_eq!(pair.records(), 1);
    assert!(out(&second).contains("built"), "{}", out(&second));
    assert_eq!(
        tree(&pair.first.join("packages/a/out"))?,
        tree(&pair.second.join("packages/a/out"))?
    );
    assert_eq!(
        fs::read_to_string(pair.second.join("packages/a/out/a.txt"))?,
        "made\n"
    );
    // A changed input in the second worktree is a miss there, and the first still hits.
    fs::write(pair.second.join("packages/a/src/in.txt"), "2\n")?;
    let (third, third_json) = pair.go(&pair.second, "third")?;
    assert_eq!(code(&third), 0, "{}{}", out(&third), err(&third));
    assert_eq!(status_of(&third_json)?, "miss");
    assert_eq!(pair.runs(), 2);
    let (again, again_json) = pair.go(&pair.first, "again")?;
    assert_eq!(code(&again), 0, "{}{}", out(&again), err(&again));
    assert_eq!(status_of(&again_json)?, "hit");
    assert_eq!(pair.runs(), 2);
    Ok(())
}

#[test]
fn fifty_rounds_of_two_concurrent_processes_agree() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let pair = Pair::new("wt-rounds", "COUNT,put:out/a.txt:made,out:built")?;
    for round in 0..50 {
        // Every other round is a new input: a store race on one key, then a hit on the old one.
        let input = format!("{}\n", round / 2);
        for dir in [&pair.first, &pair.second] {
            fs::write(dir.join("packages/a/src/in.txt"), &input)?;
            // What a previous round restored is not what this one must find.
            fs::remove_dir_all(dir.join("packages/a/out")).ok();
        }
        let json_one = pair.repo.root.join("one.json");
        let json_two = pair.repo.root.join("two.json");
        let mut a = pair.command(&pair.first, &json_one, &[]);
        let mut b = pair.command(&pair.second, &json_two, &[]);
        a.stdout(Stdio::piped()).stderr(Stdio::piped());
        b.stdout(Stdio::piped()).stderr(Stdio::piped());
        let child_a = a.spawn()?;
        let child_b = b.spawn()?;
        let output_a = child_a.wait_with_output()?;
        let output_b = child_b.wait_with_output()?;
        for (name, output) in [("a", &output_a), ("b", &output_b)] {
            assert_eq!(
                code(output),
                0,
                "round {round}, process {name}: {}{}",
                out(output),
                err(output)
            );
            assert!(
                !err(output).contains("CBK-0606"),
                "round {round}, process {name} found a corrupt record: {}",
                err(output)
            );
        }
        for dir in [&pair.first, &pair.second] {
            assert_eq!(
                fs::read_to_string(dir.join("packages/a/out/a.txt"))?,
                "made\n",
                "round {round}"
            );
        }
        assert_eq!(
            tree(&pair.first.join("packages/a/out"))?,
            tree(&pair.second.join("packages/a/out"))?,
            "round {round}"
        );
        // Whatever the two did, the key is stored once and nothing is left half done.
        assert_eq!(pair.records(), (round / 2 + 1) as usize, "round {round}");
        assert_eq!(
            count_files(&pair.repo.home.join("cache").join("tmp")),
            0,
            "round {round}: a temporary file is left"
        );
        let (after, after_json) = pair.go(&pair.second, "after")?;
        assert_eq!(code(&after), 0, "{}{}", out(&after), err(&after));
        assert_eq!(
            status_of(&after_json)?,
            "hit",
            "round {round}: {}",
            err(&after)
        );
    }
    Ok(())
}

/// Waits until `path` exists.
fn wait_for(path: &Path, within: Duration) -> bool {
    let end = Instant::now() + within;
    while Instant::now() < end {
        if path.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn a_run_killed_while_its_task_runs_leaves_a_store_the_next_run_uses() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let pair = Pair::new("wt-kill", "COUNT,STARTED,GO,put:out/a.txt:made")?;
    let json = pair.repo.root.join("killed.json");
    let mut child = pair.command(&pair.first, &json, &[]).spawn()?;
    let started = pair.repo.root.join("started");
    if !wait_for(&started, Duration::from_secs(60)) {
        child.kill().ok();
        child.wait().ok();
        return Err("the task did not start".into());
    }
    // `std` can kill the process (SIGKILL, TerminateProcess), not signal it: that is the kill
    // of the milestone on every system.
    child.kill()?;
    child.wait()?;
    // The task lets go, as its run is gone: it ends by itself when the file is there.
    fs::write(pair.repo.root.join("go"), "go")?;
    assert_eq!(pair.records(), 0, "a killed run stored a record");

    let (next, next_json) = pair.go(&pair.second, "next")?;
    assert_eq!(code(&next), 0, "{}{}", out(&next), err(&next));
    assert_eq!(status_of(&next_json)?, "miss");
    let (hit, hit_json) = pair.go(&pair.first, "hit")?;
    assert_eq!(code(&hit), 0, "{}{}", out(&hit), err(&hit));
    assert_eq!(status_of(&hit_json)?, "hit", "{}", err(&hit));
    assert_eq!(pair.records(), 1);
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_store_that_cannot_be_written_does_not_stop_the_run() -> Test {
    use std::os::unix::fs::PermissionsExt;

    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let pair = Pair::new("wt-readonly", "COUNT,put:out/a.txt:made")?;
    // Make the store, then take away the right to write in it.
    let (first, _) = pair.go(&pair.first, "first")?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    let cache = pair.repo.home.join("cache");
    let modes: Vec<(PathBuf, u32)> = ["ac", "cas", "tmp", "last"]
        .iter()
        .map(|name| cache.join(name))
        .filter(|path| path.exists())
        .map(|path| {
            let mode = fs::metadata(&path)
                .map(|m| m.permissions().mode())
                .unwrap_or(0o755);
            (path, mode)
        })
        .collect();
    for (path, _) in &modes {
        fs::set_permissions(path, fs::Permissions::from_mode(0o555))?;
    }
    let restore = || {
        for (path, mode) in &modes {
            fs::set_permissions(path, fs::Permissions::from_mode(*mode)).ok();
        }
    };
    // A user that ignores modes (root) cannot be refused: nothing to check there.
    let probe = cache.join("cas").join("probe");
    if fs::write(&probe, "x").is_ok() {
        fs::remove_file(&probe).ok();
        restore();
        eprintln!("skipped: this user writes where the mode forbids it");
        return Ok(());
    }
    fs::write(pair.second.join("packages/a/src/in.txt"), "other\n")?;
    let (second, second_json) = pair.go(&pair.second, "second")?;
    restore();
    assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
    assert_eq!(pair.runs(), 2);
    assert_ne!(status_of(&second_json)?, "hit");
    assert!(err(&second).contains("CBK-06"), "{}", err(&second));
    Ok(())
}

#[cfg(not(unix))]
#[test]
fn a_store_that_cannot_be_written_does_not_stop_the_run() -> Test {
    eprintln!("skipped: the permission part needs chmod, which std has on unix only");
    Ok(())
}
