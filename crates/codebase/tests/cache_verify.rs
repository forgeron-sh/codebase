//! Milestone J4 of MIS-0056 (`design/06` §15 C6): `codebase cache verify [--sample <n>]
//! [<target>...] [--fix]`.
//!
//! It re-runs a sample of the tasks that have a key and a record, in a copy of the working tree
//! and against an empty store of its own, and compares the output tree and the exit status with
//! the record. A task whose outputs differ is not reproducible (exit 1, CBK-0611) and `--fix`
//! removes its record. It never changes the working tree, `.git`, the store (but for that
//! removal) or what a link points to; it leaves no copy behind, at the end of a run or on
//! Ctrl-C; it does not hold the store while it re-runs, so that a collection is not kept
//! waiting; a record that is corrupt or forged is never trusted, followed or written through.
//!
//! The tasks are copies of this test binary (`support/run_fixture.rs`).

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use codebase_cache::key::Sum;
use codebase_cache::store::{Found, Options, Store};
use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};
use sha2::{Digest as _, Sha256};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

struct Rig {
    repo: RunRepo,
    /// Where the temporary copies go (`TMPDIR`), so that a test can see what is left.
    tmp: PathBuf,
    /// A file whose presence makes `fragile` fail and `slow` hold.
    flag: PathBuf,
}

impl Rig {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let repo = RunRepo::new(label, "schema = 1\n", &["a", "b"])?;
        let tmp = repo.root.join("tmp");
        fs::create_dir_all(&tmp)?;
        let flag = repo.root.join("flag");
        let task = |name: &str, actions: &str| {
            format!(
                "[tasks.{name}]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"src/**\"]\noutputs = [\"out/**\"]\n\n",
                fx(actions)
            )
        };
        let contract = format!(
            "schema = 1\n\n{}{}{}{}{}",
            task("build", "put:out/made.txt:fixed"),
            task("stamp", "clock:out/now.txt"),
            task(
                "fragile",
                &format!("exit-if:3:{},put:out/f.txt:1", flag.display())
            ),
            task(
                "slow",
                &format!("hold-if:30000:{},put:out/s.txt:1", flag.display())
            ),
            task("side", "put:out/made.txt:fixed,append:x:side/side.txt"),
        )
        .replace(run_fixture::FX, &repo.fixture.to_string_lossy());
        repo.write("codebase.toml", &contract)?;
        for project in ["a", "b"] {
            repo.write(&format!("packages/{project}/src/in.txt"), "1\n")?;
        }
        let git = |args: &[&str]| -> Test {
            let done = Command::new("git")
                .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
                .args(args)
                .current_dir(&repo.dir)
                .output()?;
            done.status
                .success()
                .then_some(())
                .ok_or_else(|| String::from_utf8_lossy(&done.stderr).into_owned().into())
        };
        git(&["add", "-A"])?;
        git(&["commit", "-q", "-m", "contract"])?;
        Ok(Self { repo, tmp, flag })
    }

    fn go(&self, target: &str) -> Result<Output, Box<dyn Error>> {
        let done = self
            .repo
            .run(&["run", target, "--jobs", "1", "--cache"], &[])?;
        assert_eq!(code(&done), 0, "{target}: {}{}", out(&done), err(&done));
        Ok(done)
    }

    fn verify(&self, args: &[&str]) -> Result<Output, Box<dyn Error>> {
        let tmp = self.tmp.to_string_lossy().into_owned();
        let mut all = vec!["cache", "verify"];
        all.extend_from_slice(args);
        self.repo.run(&all, &[("TMPDIR", &tmp)])
    }

    fn store(&self) -> Result<Store, Box<dyn Error>> {
        Ok(Store::new(&self.repo.home, Options::default())?)
    }

    /// The key of `id`, from `explain hash`.
    fn key(&self, id: &str) -> Result<Sum, Box<dyn Error>> {
        let done = self
            .repo
            .run(&["explain", "hash", id, "--format", "json"], &[])?;
        let report: serde_json::Value = serde_json::from_str(&out(&done))?;
        let tasks = report
            .get("tasks")
            .and_then(serde_json::Value::as_array)
            .ok_or("no tasks")?;
        let hex = tasks
            .iter()
            .find(|t| t.get("id").and_then(serde_json::Value::as_str) == Some(id))
            .and_then(|t| t.get("key"))
            .and_then(serde_json::Value::as_str)
            .ok_or("no key")?;
        Sum::from_hex(hex).ok_or_else(|| "bad key".into())
    }

    fn record_file(&self, key: &Sum) -> PathBuf {
        let hex = key.hex();
        self.repo
            .home
            .join("cache/ac/sha256")
            .join(hex.get(..2).unwrap_or("00"))
            .join(hex)
    }

    /// Every file of the store, with its size: what verify must not change.
    fn listing(&self) -> Vec<(String, u64)> {
        let mut all = Vec::new();
        list(&self.repo.home.join("cache"), Path::new(""), &mut all);
        all.sort();
        all
    }

    fn left_in_tmp(&self) -> Vec<String> {
        fs::read_dir(&self.tmp)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn list(dir: &Path, rel: &Path, into: &mut Vec<(String, u64)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = rel.join(entry.file_name());
        let Ok(meta) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if meta.is_dir() {
            list(&entry.path(), &path, into);
        } else {
            // The counters of runs and the lock are written by runs, not by verify; the lock
            // file is made empty and stays.
            into.push((path.to_string_lossy().into_owned(), meta.len()));
        }
    }
}

/// A digest of everything under `dir`: names, kinds, modes, contents, link targets. `.git` is in.
fn digest_tree(dir: &Path) -> Result<String, Box<dyn Error>> {
    fn walk(dir: &Path, rel: &str, hash: &mut Sha256) -> Test {
        let mut names: Vec<_> = fs::read_dir(dir)?.flatten().collect();
        names.sort_by_key(std::fs::DirEntry::file_name);
        for entry in names {
            let path = entry.path();
            let name = format!("{rel}/{}", entry.file_name().to_string_lossy());
            let meta = fs::symlink_metadata(&path)?;
            hash.update(name.as_bytes());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                hash.update(meta.permissions().mode().to_le_bytes());
            }
            if meta.file_type().is_symlink() {
                hash.update(b"L");
                hash.update(fs::read_link(&path)?.to_string_lossy().as_bytes());
            } else if meta.is_dir() {
                hash.update(b"D");
                walk(&path, &name, hash)?;
            } else {
                hash.update(b"F");
                hash.update(fs::read(&path)?);
            }
        }
        Ok(())
    }
    let mut hash = Sha256::new();
    walk(dir, "", &mut hash)?;
    Ok(Sum::of(&hash.finalize()).hex())
}

#[test]
fn a_task_that_writes_the_time_is_not_reproducible_and_fix_removes_only_its_record() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("time")?;
    rig.go("packages/a#build")?;
    rig.go("packages/a#stamp")?;
    let stamp = rig.key("packages/a#stamp")?;
    let build = rig.key("packages/a#build")?;
    assert!(rig.record_file(&stamp).exists());

    let before = rig.listing();
    let tree = digest_tree(&rig.repo.dir)?;
    let said = rig.verify(&[])?;
    assert_eq!(code(&said), 1, "{}{}", out(&said), err(&said));
    let text = out(&said);
    assert!(
        text.contains("NOT REPRODUCIBLE") && text.contains("packages/a#stamp"),
        "{text}"
    );
    assert!(text.contains("CBK-0611"), "{text}");
    assert!(text.contains("out/now.txt"), "{text}");
    let good = text
        .lines()
        .find(|l| l.contains("packages/a#build"))
        .unwrap_or_default();
    assert!(
        good.starts_with("reproducible") && !good.contains("NOT"),
        "{text}"
    );
    // Without --fix nothing is removed, and the working tree is as it was.
    assert_eq!(rig.listing(), before);
    assert_eq!(digest_tree(&rig.repo.dir)?, tree);
    assert!(rig.left_in_tmp().is_empty(), "{:?}", rig.left_in_tmp());

    let fixed = rig.verify(&["--fix"])?;
    assert_eq!(code(&fixed), 1, "{}{}", out(&fixed), err(&fixed));
    assert!(
        out(&fixed).contains("removed the record"),
        "{}",
        out(&fixed)
    );
    assert!(!rig.record_file(&stamp).exists());
    assert!(rig.record_file(&build).exists());
    assert_eq!(digest_tree(&rig.repo.dir)?, tree);
    // Only the one record went: every other name of the store is still there.
    let after = rig.listing();
    let lost: Vec<_> = before.iter().filter(|e| !after.contains(e)).collect();
    assert_eq!(lost.len(), 1, "{lost:?}");
    // What was verified is no longer found: the next run runs the task.
    let again = rig.verify(&[])?;
    assert_eq!(code(&again), 0, "{}{}", out(&again), err(&again));
    Ok(())
}

#[test]
fn a_deterministic_task_is_reproducible_and_nothing_changes() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("same")?;
    rig.go("packages/a#build")?;
    rig.go("packages/b#build")?;
    let before = rig.listing();
    let record = rig.record_file(&rig.key("packages/a#build")?);
    let modified = fs::metadata(&record)?.modified()?;
    let tree = digest_tree(&rig.repo.dir)?;
    let said = rig.verify(&["--fix"])?;
    assert_eq!(code(&said), 0, "{}{}", out(&said), err(&said));
    let text = out(&said);
    assert_eq!(
        text.lines()
            .filter(|l| l.starts_with("reproducible"))
            .count(),
        2,
        "{text}"
    );
    assert!(
        text.contains("2 reproducible, 0 not reproducible"),
        "{text}"
    );
    assert_eq!(rig.listing(), before);
    assert_eq!(
        fs::metadata(&record)?.modified()?,
        modified,
        "verify is not a use"
    );
    assert_eq!(digest_tree(&rig.repo.dir)?, tree);
    assert!(rig.left_in_tmp().is_empty());
    Ok(())
}

#[test]
fn a_task_that_fails_when_run_again_is_not_reproducible() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("fails")?;
    rig.go("packages/a#fragile")?;
    fs::write(&rig.flag, "")?;
    let said = rig.verify(&[])?;
    assert_eq!(code(&said), 1, "{}{}", out(&said), err(&said));
    let text = out(&said);
    assert!(text.contains("NOT REPRODUCIBLE"), "{text}");
    assert!(
        text.contains("CBK-0611") && text.contains("exit status 3"),
        "{text}"
    );
    Ok(())
}

#[test]
fn the_sample_is_by_key_repeatable_and_limited() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("sample")?;
    for target in ["packages/a#build", "packages/b#build", "packages/a#stamp"] {
        rig.go(target)?;
    }
    let ids = |output: &Output| -> Vec<String> {
        out(output)
            .lines()
            .filter(|l| l.contains("packages/"))
            .filter_map(|l| l.split_whitespace().find(|w| w.contains("packages/")))
            .map(str::to_owned)
            .collect()
    };
    let one = rig.verify(&["--sample", "1"])?;
    let again = rig.verify(&["--sample", "1"])?;
    assert_eq!(ids(&one).len(), 1, "{}", out(&one));
    assert_eq!(ids(&one), ids(&again), "the sample is not repeatable");
    assert!(out(&one).contains("verified 1 of 3"), "{}", out(&one));
    // The sample is the first by key.
    let mut keys = [
        ("packages/a#build", rig.key("packages/a#build")?.hex()),
        ("packages/b#build", rig.key("packages/b#build")?.hex()),
        ("packages/a#stamp", rig.key("packages/a#stamp")?.hex()),
    ];
    keys.sort_by(|a, b| a.1.cmp(&b.1));
    assert_eq!(ids(&one), vec![keys.first().map_or("", |k| k.0).to_owned()]);
    let all = rig.verify(&[])?;
    assert_eq!(ids(&all).len(), 3, "{}", out(&all));
    for bad in ["0", "abc", "-1", "1.5", ""] {
        let refused = rig.verify(&["--sample", bad])?;
        assert_eq!(
            code(&refused),
            2,
            "{bad:?}: {}{}",
            out(&refused),
            err(&refused)
        );
    }
    // Targets: the tasks of the targets only.
    let only = rig.verify(&["packages/b#build"])?;
    assert_eq!(
        ids(&only),
        vec!["packages/b#build".to_owned()],
        "{}",
        out(&only)
    );
    assert_eq!(code(&only), 0);
    Ok(())
}

#[test]
fn a_home_with_no_store_or_no_record_has_nothing_to_verify() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("none")?;
    let said = rig.verify(&[])?;
    assert_eq!(code(&said), 0, "{}{}", out(&said), err(&said));
    assert!(out(&said).contains("no task cache"), "{}", out(&said));
    assert!(!rig.repo.home.join("cache").exists());
    assert!(rig.left_in_tmp().is_empty());
    // A store with no record of the tasks asked for.
    rig.go("packages/a#build")?;
    let none = rig.verify(&["packages/b#build"])?;
    assert_eq!(code(&none), 0, "{}{}", out(&none), err(&none));
    assert!(out(&none).contains("nothing to verify"), "{}", out(&none));
    Ok(())
}

#[test]
fn a_corrupt_record_is_skipped_and_never_removed_and_a_forged_one_is_never_trusted() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("forged")?;
    rig.go("packages/a#build")?;
    rig.go("packages/b#build")?;
    let a = rig.key("packages/a#build")?;
    let b = rig.key("packages/b#build")?;
    // a: the record is garbage.
    fs::write(rig.record_file(&a), b"not a record")?;
    let tree = digest_tree(&rig.repo.dir)?;
    let said = rig.verify(&["--fix"])?;
    assert_eq!(code(&said), 0, "{}{}", out(&said), err(&said));
    assert!(rig.record_file(&a).exists(), "a corrupt record is for gc");
    assert_eq!(fs::read(rig.record_file(&a))?, b"not a record");
    assert!(
        out(&said)
            .lines()
            .any(|l| l.contains("packages/b#build") && l.starts_with("reproducible")),
        "{}",
        out(&said)
    );
    assert_eq!(digest_tree(&rig.repo.dir)?, tree);

    // b: a record that names a file outside the outputs, as a forged record could.
    let store = rig.store()?;
    let Found::Hit(mut record) = store.peek(&b) else {
        return Err("no record".into());
    };
    let evil = rig.repo.root.join("evil.txt");
    if let Some(file) = record.output_files.first_mut() {
        file.path = "../../../evil.txt".to_owned();
    }
    store.put_record(&b, &record)?;
    let said = rig.verify(&["packages/b#build"])?;
    assert_eq!(code(&said), 1, "{}{}", out(&said), err(&said));
    assert!(out(&said).contains("NOT REPRODUCIBLE"), "{}", out(&said));
    assert!(!evil.exists(), "verify wrote where a forged record said");
    assert_eq!(digest_tree(&rig.repo.dir)?, tree);
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_link_in_the_tree_is_copied_as_a_link_and_what_it_points_to_is_untouched() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("link")?;
    let outside = rig.repo.root.join("outside");
    fs::create_dir_all(&outside)?;
    fs::write(outside.join("canary.txt"), "alive\n")?;
    std::os::unix::fs::symlink(&outside, rig.repo.dir.join("to-outside"))?;
    std::os::unix::fs::symlink(".", rig.repo.dir.join("loop"))?;
    std::os::unix::fs::symlink("missing", rig.repo.dir.join("dangling"))?;
    rig.go("packages/a#build")?;
    let tree = digest_tree(&rig.repo.root)?;
    let said = rig.verify(&[])?;
    assert_eq!(code(&said), 0, "{}{}", out(&said), err(&said));
    // `tmp` is part of the root and verify leaves it as it was: empty.
    assert_eq!(digest_tree(&rig.repo.root)?, tree);
    assert_eq!(fs::read_to_string(outside.join("canary.txt"))?, "alive\n");
    Ok(())
}

#[test]
fn a_store_inside_the_repository_is_not_copied_and_not_touched() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("inside")?;
    let home = rig.repo.dir.join(".cbhome");
    fs::create_dir_all(&home)?;
    let run = |args: &[&str]| -> Result<Output, Box<dyn Error>> {
        let tmp = rig.tmp.to_string_lossy().into_owned();
        Ok(rig
            .repo
            .command(args, &[("TMPDIR", &tmp)])
            .env("CODEBASE_HOME", &home)
            .output()?)
    };
    let done = run(&["run", "packages/a#build", "--jobs", "1", "--cache"])?;
    assert_eq!(code(&done), 0, "{}{}", out(&done), err(&done));
    let mut before = Vec::new();
    list(&home.join("cache"), Path::new(""), &mut before);
    before.sort();
    let said = run(&["cache", "verify"])?;
    assert_eq!(code(&said), 0, "{}{}", out(&said), err(&said));
    let mut after = Vec::new();
    list(&home.join("cache"), Path::new(""), &mut after);
    after.sort();
    assert_eq!(after, before);
    assert!(rig.left_in_tmp().is_empty());
    Ok(())
}

/// Starts a verify of `slow` that is holding in its re-run, and waits until its copy exists.
fn start_held(rig: &Rig) -> Result<std::process::Child, Box<dyn Error>> {
    rig.go("packages/a#slow")?;
    fs::write(&rig.flag, "")?;
    let tmp = rig.tmp.to_string_lossy().into_owned();
    let mut command = rig.repo.command(&["cache", "verify"], &[("TMPDIR", &tmp)]);
    command.stdout(Stdio::null()).stderr(Stdio::null());
    let child = command.spawn()?;
    let start = Instant::now();
    while rig.left_in_tmp().is_empty() {
        if start.elapsed() > Duration::from_secs(60) {
            return Err("verify made no copy".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // The re-run is in progress: its task holds.
    std::thread::sleep(Duration::from_millis(500));
    Ok(child)
}

#[cfg(unix)]
fn signal(child: &std::process::Child, name: &str) -> Test {
    let done = Command::new("kill")
        .args([&format!("-{name}"), &child.id().to_string()])
        .status()?;
    assert!(done.success());
    Ok(())
}

#[cfg(unix)]
#[test]
fn the_copy_is_removed_on_ctrl_c_and_on_termination_and_the_task_is_stopped() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    for name in ["INT", "TERM"] {
        let rig = Rig::new(&format!("sig{name}"))?;
        let before_tree = {
            let mut child = start_held(&rig)?;
            let tree = digest_tree(&rig.repo.dir)?;
            let before = rig.listing();
            signal(&child, name)?;
            let start = Instant::now();
            let status = loop {
                if let Some(status) = child.try_wait()? {
                    break status;
                }
                if start.elapsed() > Duration::from_secs(30) {
                    child.kill().ok();
                    return Err(format!("verify did not end after SIG{name}").into());
                }
                std::thread::sleep(Duration::from_millis(20));
            };
            assert!(!status.success(), "SIG{name}: verify said it was done");
            assert_eq!(rig.left_in_tmp(), Vec::<String>::new(), "SIG{name}");
            assert_eq!(rig.listing(), before, "SIG{name}: the store changed");
            tree
        };
        assert_eq!(digest_tree(&rig.repo.dir)?, before_tree, "SIG{name}");
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_collection_is_not_kept_waiting_by_a_verify_and_a_store_emptied_meanwhile_is_not_refilled()
-> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("gcmeanwhile")?;
    let mut child = start_held(&rig)?;
    // verify holds no lock while it re-runs: the collection runs now, and empties the store.
    let started = Instant::now();
    let done = rig.repo.run(&["cache", "gc", "--max", "0"], &[])?;
    assert_eq!(code(&done), 0, "{}{}", out(&done), err(&done));
    assert!(started.elapsed() < Duration::from_secs(20));
    fs::remove_file(&rig.flag)?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() > Duration::from_secs(60) {
            child.kill().ok();
            return Err("verify did not end".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    // Whatever it said of the record it had read, it wrote nothing in the store.
    assert!(status.code().is_some());
    let files: Vec<_> = rig
        .listing()
        .into_iter()
        .filter(|(name, _)| name.starts_with("ac/") || name.starts_with("cas/"))
        .collect();
    assert!(files.is_empty(), "verify refilled the store: {files:?}");
    assert!(rig.left_in_tmp().is_empty());
    Ok(())
}

/// Commits everything of the repository of `rig`.
fn commit_all(rig: &Rig, message: &str) -> Test {
    for args in [
        vec!["add", "-A"],
        vec![
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-q",
            "-m",
            message,
        ],
    ] {
        let done = Command::new("git")
            .args(&args)
            .current_dir(&rig.repo.dir)
            .output()?;
        if !done.status.success() {
            return Err(String::from_utf8_lossy(&done.stderr).into_owned().into());
        }
    }
    Ok(())
}

/// MIS-0058 J1 (NB-0107 N1): a committed link `packages/a/side -> <repo>/shared`, absolute and
/// inside the repository, and a task that appends to `side/side.txt`. The re-run in the copy
/// writes through the link of the copy, which points at `shared` of the copy, never at the
/// user's: the working tree (links and modes included) is byte for byte what it was.
#[cfg(unix)]
#[test]
fn an_absolute_link_inside_the_repository_points_into_the_copy_and_the_tree_is_unchanged() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("abs-inside")?;
    rig.repo.write("shared/side.txt", "start\n")?;
    std::os::unix::fs::symlink(
        rig.repo.dir.join("shared"),
        rig.repo.dir.join("packages/a/side"),
    )?;
    commit_all(&rig, "a link to shared")?;
    rig.go("packages/a#side")?;
    let shared = fs::read_to_string(rig.repo.dir.join("shared/side.txt"))?;
    assert_eq!(
        shared, "start\nx\n",
        "the run itself writes through its link"
    );
    let tree = digest_tree(&rig.repo.root)?;
    let said = rig.verify(&["packages/a#side"])?;
    assert_eq!(code(&said), 0, "{}{}", out(&said), err(&said));
    assert!(
        out(&said)
            .lines()
            .any(|l| l.starts_with("reproducible") && l.contains("packages/a#side")),
        "{}",
        out(&said)
    );
    assert_eq!(
        fs::read_to_string(rig.repo.dir.join("shared/side.txt"))?,
        shared,
        "verify wrote into the working tree through the link"
    );
    assert_eq!(digest_tree(&rig.repo.root)?, tree);
    assert!(rig.left_in_tmp().is_empty(), "{:?}", rig.left_in_tmp());
    Ok(())
}

/// MIS-0058 J1: a link whose target leaves the repository, written absolute or relative, is
/// never followed by a re-run: the task is not verifiable (CBK-0612, the link named), it is not
/// re-run, and nothing outside the repository or inside it changes.
#[cfg(unix)]
#[test]
fn a_link_that_leaves_the_repository_makes_the_task_not_verifiable_and_it_is_not_re_run() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    for (label, absolute) in [("abs-outside", true), ("rel-outside", false)] {
        let rig = Rig::new(label)?;
        let outside = rig.repo.root.join("outside-shared");
        fs::create_dir_all(&outside)?;
        fs::write(outside.join("side.txt"), "start\n")?;
        let target = if absolute {
            outside.clone()
        } else {
            PathBuf::from("../../../outside-shared")
        };
        std::os::unix::fs::symlink(&target, rig.repo.dir.join("packages/a/side"))?;
        commit_all(&rig, "a link out of the repository")?;
        rig.go("packages/a#side")?;
        let written = fs::read_to_string(outside.join("side.txt"))?;
        assert_eq!(
            written, "start\nx\n",
            "{label}: the run writes through its link"
        );
        let tree = digest_tree(&rig.repo.root)?;
        let said = rig.verify(&["packages/a#side"])?;
        let text = out(&said);
        assert_eq!(code(&said), 0, "{label}: {text}{}", err(&said));
        let line = text
            .lines()
            .find(|l| l.contains("packages/a#side"))
            .unwrap_or_default();
        assert!(line.starts_with("not re-run"), "{label}: {text}");
        assert!(line.contains("CBK-0612"), "{label}: {text}");
        assert!(line.contains("packages/a/side"), "{label}: {text}");
        assert!(line.contains("outside the repository"), "{label}: {text}");
        assert!(
            text.contains("0 reproducible, 0 not reproducible, 1 not re-run"),
            "{label}: {text}"
        );
        assert_eq!(
            fs::read_to_string(outside.join("side.txt"))?,
            written,
            "{label}: verify re-ran the task against the outside path"
        );
        assert_eq!(digest_tree(&rig.repo.root)?, tree, "{label}");
        assert!(
            rig.left_in_tmp().is_empty(),
            "{label}: {:?}",
            rig.left_in_tmp()
        );
    }
    Ok(())
}

/// MIS-0058 fix round 1 (review B1): an absolute link written through another spelling of the
/// repository root (`<base>/alias -> <repo>`, as `/var` for `/private/var` on macOS), to a file
/// and to a directory that exist. In the copy the link points at the same file or directory of
/// the copy, with no trailing separator: the task is reproducible, `--fix` removes nothing, and
/// the working tree is byte for byte what it was.
#[cfg(unix)]
#[test]
fn an_absolute_link_through_an_alias_of_the_root_to_a_file_or_a_directory_is_reproducible() -> Test
{
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    for (label, file) in [("alias-file", true), ("alias-dir", false)] {
        let rig = Rig::new(label)?;
        // The task reads its link before it appends: a link the copy broke fails the re-run
        // (the append of the fixture is silent on an error).
        let contract = fs::read_to_string(rig.repo.dir.join("codebase.toml"))?.replace(
            "append:x:side/side.txt",
            "require:side/side.txt,append:x:side/side.txt",
        );
        rig.repo.write("codebase.toml", &contract)?;
        let alias = rig.repo.root.join("alias");
        std::os::unix::fs::symlink(&rig.repo.dir, &alias)?;
        let written = if file {
            rig.repo.write("logs/side.txt", "start\n")?;
            fs::create_dir_all(rig.repo.dir.join("packages/a/side"))?;
            std::os::unix::fs::symlink(
                alias.join("logs/side.txt"),
                rig.repo.dir.join("packages/a/side/side.txt"),
            )?;
            rig.repo.dir.join("logs/side.txt")
        } else {
            rig.repo.write("shared/side.txt", "start\n")?;
            std::os::unix::fs::symlink(alias.join("shared"), rig.repo.dir.join("packages/a/side"))?;
            rig.repo.dir.join("shared/side.txt")
        };
        commit_all(&rig, "a link through an alias of the root")?;
        rig.go("packages/a#side")?;
        let shared = fs::read_to_string(&written)?;
        assert_eq!(
            shared, "start\nx\n",
            "{label}: the run writes through its link"
        );
        let key = rig.key("packages/a#side")?;
        assert!(rig.record_file(&key).exists(), "{label}");
        let tree = digest_tree(&rig.repo.root)?;
        let before = rig.listing();
        for args in [vec!["packages/a#side"], vec!["--fix", "packages/a#side"]] {
            let said = rig.verify(&args)?;
            let text = out(&said);
            assert_eq!(code(&said), 0, "{label} {args:?}: {text}{}", err(&said));
            assert!(
                text.lines()
                    .any(|l| l.starts_with("reproducible") && l.contains("packages/a#side")),
                "{label} {args:?}: {text}"
            );
            assert!(!text.contains("CBK-0611"), "{label} {args:?}: {text}");
            assert!(
                !text.contains("removed the record"),
                "{label} {args:?}: {text}"
            );
            assert!(rig.record_file(&key).exists(), "{label} {args:?}");
            assert_eq!(rig.listing(), before, "{label} {args:?}");
            assert_eq!(
                fs::read_to_string(&written)?,
                shared,
                "{label} {args:?}: verify wrote into the working tree"
            );
            assert_eq!(digest_tree(&rig.repo.root)?, tree, "{label} {args:?}");
            assert!(
                rig.left_in_tmp().is_empty(),
                "{label} {args:?}: {:?}",
                rig.left_in_tmp()
            );
        }
    }
    Ok(())
}
