//! Milestones S2 and S3 of MIS-0067, checked against the old behaviour (C3): the keys of a run
//! that reads the digests of the files from the persistent stat cache and keeps the listing of
//! the files across hits are the keys of a run that lists and hashes everything again.
//!
//! A debug build reads `CODEBASE_TEST_STAT`, a list of words:
//!
//! - `off`: the stat cache is neither read nor written;
//! - `fresh`: the files are listed again after every task that ended (the old behaviour);
//! - `verify`: after each task that ended the run says on standard error whether the listing was
//!   kept or made again, `codebase: test: listing kept after <id>` or `listing made again after
//!   <id>`, and, when it kept one, compares it with a fresh listing and says `codebase: test:
//!   listing differs after <id>` when they are not equal; at its end `codebase: test: stat
//!   cache: <n> trusted, <n> read`.
//!
//! Each scenario runs the same plan three ways from the same tree (the mutation is applied again
//! before each): `old` (`off,fresh`), `warm` (the stat file left by the earlier runs) and `cold`
//! (the stat file removed first); the key of every task must be the same in the three.

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};
use serde_json::Value;

#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

/// What a run says of the stat cache and of the listing, from its standard error.
#[derive(Debug, Default)]
struct Seen {
    keys: BTreeMap<String, String>,
    kept: Vec<String>,
    again: Vec<String>,
    differs: Vec<String>,
    trusted: usize,
    read: usize,
}

struct Rig {
    repo: RunRepo,
    json: PathBuf,
}

const MODES: [(&str, &str); 3] = [("old", "off,fresh"), ("warm", "verify"), ("cold", "verify")];

impl Rig {
    /// Projects `a` and `b`, each with the tasks `build` (writes `out/gen.txt`, outputs `out/**`),
    /// `dist` (outputs `dist/**`, which `.gitignore` ignores) and `pack` (needs `build`, reads
    /// `src/**` and `out/**`); the files are older than 2 s when this returns.
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let repo = RunRepo::new(label, "schema = 1\n", &["a", "b"])?;
        let mut contract = String::from("schema = 1\n");
        for (name, actions, task) in [
            (
                "build",
                "put:out/gen.txt:generated",
                "inputs = [\"src/**\"]\noutputs = [\"out/**\"]\n",
            ),
            (
                "dist",
                "put:dist/bundle.txt:bundled",
                "inputs = [\"src/**\"]\noutputs = [\"dist/**\"]\n",
            ),
            (
                "pack",
                "out:packed",
                "needs = [\"build\", \"dist\"]\ninputs = [\"src/**\", \"out/**\", \"dist/**\"]\n",
            ),
        ] {
            contract.push_str(&format!(
                "\n[tasks.{name}]\nfor = \"*\"\nrun = '''{}'''\n{task}\n",
                fx(actions)
            ));
        }
        repo.write(
            "codebase.toml",
            &contract.replace(run_fixture::FX, &repo.fixture.to_string_lossy()),
        )?;
        repo.write(".gitignore", "dist/\n")?;
        for project in ["a", "b"] {
            repo.write(&format!("packages/{project}/src/in.txt"), "1\n")?;
            repo.write(&format!("packages/{project}/src/tracked.txt"), "tracked\n")?;
            repo.write(&format!("packages/{project}/src/zzzz.txt"), "gone soon\n")?;
        }
        let json = repo.root.join("run.json");
        let rig = Self { repo, json };
        commit_all(&rig.repo.dir)?;
        rig.repo
            .write("packages/a/src/untracked.txt", "untracked\n")?;
        // A file the stat cache trusts is one that was stable for 2 s before it was hashed.
        std::thread::sleep(Duration::from_millis(2300));
        Ok(rig)
    }

    fn file(&self, path: &str) -> PathBuf {
        self.repo.dir.join("packages/a").join(path)
    }

    fn stat_file(&self) -> PathBuf {
        self.repo.home.join("meta").join("stat")
    }

    /// `codebase run pack` in the mode, from the tree as `mutate` leaves it.
    fn run(
        &self,
        mode: &str,
        flags: &str,
        mutate: &dyn Fn() -> Test,
    ) -> Result<Seen, Box<dyn Error>> {
        mutate()?;
        if mode == "cold" {
            fs::remove_dir_all(self.stat_file()).ok();
        }
        let json = self.json.to_string_lossy().into_owned();
        let output = self.repo.run(
            &["run", "pack", "--jobs", "1", "--json", &json],
            &[("CODEBASE_TEST_STAT", flags)],
        )?;
        assert_eq!(code(&output), 0, "{mode}: {}{}", out(&output), err(&output));
        let stderr = err(&output);
        let mut seen = Seen::default();
        for line in stderr.lines() {
            if let Some(id) = line.strip_prefix("codebase: test: listing kept after ") {
                seen.kept.push(id.to_owned());
            } else if let Some(id) = line.strip_prefix("codebase: test: listing made again after ")
            {
                seen.again.push(id.to_owned());
            } else if let Some(id) = line.strip_prefix("codebase: test: listing differs after ") {
                seen.differs.push(id.to_owned());
            } else if let Some(rest) = line.strip_prefix("codebase: test: stat cache: ") {
                let mut numbers = rest
                    .split_whitespace()
                    .filter_map(|w| w.parse::<usize>().ok());
                seen.trusted = numbers.next().unwrap_or(0);
                seen.read = numbers.next().unwrap_or(0);
            }
        }
        seen.keys = keys_of(&self.json)?;
        Ok(seen)
    }

    /// Runs the three ways and asserts the keys are the same in all of them. Returns the warm
    /// and the cold run.
    fn scenario(
        &self,
        name: &str,
        mutate: &dyn Fn() -> Test,
    ) -> Result<(Seen, Seen), Box<dyn Error>> {
        let mut seen: Vec<Seen> = Vec::new();
        for (mode, flags) in MODES {
            seen.push(self.run(mode, flags, mutate)?);
        }
        let (cold, warm, old) = (seen.pop(), seen.pop(), seen.pop());
        let (Some(cold), Some(warm), Some(old)) = (cold, warm, old) else {
            return Err("a run is missing".into());
        };
        assert_eq!(old.keys.len(), 6, "{name}: {:?}", old.keys);
        assert_eq!(
            warm.keys, old.keys,
            "{name}: warm differs from the old behaviour"
        );
        assert_eq!(
            cold.keys, old.keys,
            "{name}: cold differs from the old behaviour"
        );
        for run in [&warm, &cold] {
            assert!(
                run.differs.is_empty(),
                "{name}: a kept listing differed: {run:?}"
            );
        }
        Ok((warm, cold))
    }
}

fn skip() -> bool {
    if has_git() {
        return false;
    }
    eprintln!("skipped: git is not available");
    true
}

#[test]
fn an_untouched_tree_gives_the_same_keys_and_the_warm_run_reads_no_file_it_trusts() -> Test {
    if skip() {
        return Ok(());
    }
    let rig = Rig::new("same")?;
    let nothing = || Ok(());
    let (_, cold) = rig.scenario("first", &nothing)?;
    // Nothing was known when it began: each file is read, and then it is known for the files
    // that the later tasks of the run read again.
    assert!(cold.read > 0, "{cold:?}");
    let (warm, _) = rig.scenario("second", &nothing)?;
    // The inputs that nothing wrote since they were hashed are not read again (the files of
    // `out/` and `dist/` were written by a restore, a moment ago: those are).
    assert!(warm.trusted > 0, "{warm:?}");
    assert!(warm.trusted > warm.read, "{warm:?}");
    assert!(rig.stat_file().is_dir() || rig.repo.home.join("meta/stat").exists());
    Ok(())
}

/// Sets the modification time of a file to `to`, as `utimes` would.
fn set_mtime(path: &std::path::Path, to: std::time::SystemTime) -> Test {
    let file = fs::OpenOptions::new().write(true).open(path)?;
    file.set_modified(to)?;
    Ok(())
}

#[test]
fn a_rewrite_with_the_same_size_and_the_same_time_is_never_a_false_hit() -> Test {
    if skip() {
        return Ok(());
    }
    let rig = Rig::new("mtime")?;
    let target = rig.file("src/in.txt");
    let before = fs::metadata(&target)?.modified()?;
    rig.scenario("baseline", &|| Ok(()))?;
    let rewrite = |text: &'static str| {
        let target = target.clone();
        move || -> Test {
            fs::write(&target, text)?;
            set_mtime(&target, before)
        }
    };
    rig.scenario("same size, same mtime", &rewrite("2\n"))?;
    rig.scenario("again", &rewrite("3\n"))?;
    // The keys differ from the baseline's: the stat cache never kept the old digest.
    let (changed, _) = rig.scenario("again, once more", &rewrite("4\n"))?;
    let reference = rig.run("old", "off,fresh", &rewrite("4\n"))?;
    assert_eq!(changed.keys, reference.keys);
    Ok(())
}

#[test]
fn a_file_rewritten_within_the_window_of_two_seconds_is_hashed_again_every_time() -> Test {
    if skip() {
        return Ok(());
    }
    let rig = Rig::new("racy")?;
    let target = rig.file("src/in.txt");
    rig.scenario("baseline", &|| Ok(()))?;
    // Each of these is written just before the run, and again between two runs, in the same
    // size: whatever the clock's tick, none of them can be told from the one before by its stat.
    for text in ["a\n", "b\n", "c\n", "d\n"] {
        let target = target.clone();
        rig.scenario(&format!("racy {text:?}"), &move || {
            fs::write(&target, text)?;
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn a_replace_by_rename_with_a_file_of_the_same_size_is_never_a_false_hit() -> Test {
    if skip() {
        return Ok(());
    }
    let rig = Rig::new("rename")?;
    let target = rig.file("src/in.txt");
    let before = fs::metadata(&target)?.modified()?;
    rig.scenario("baseline", &|| Ok(()))?;
    let swap = |text: &'static str| {
        let target = target.clone();
        move || -> Test {
            let other = target.with_file_name("swap.tmp");
            fs::write(&other, text)?;
            set_mtime(&other, before)?;
            fs::rename(&other, &target)?;
            Ok(())
        }
    };
    rig.scenario("rename over", &swap("9\n"))?;
    rig.scenario("rename over again", &swap("8\n"))?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn the_executable_bit_a_deletion_a_new_file_and_a_link_are_read_from_the_disk() -> Test {
    use std::os::unix::fs::PermissionsExt;
    if skip() {
        return Ok(());
    }
    let rig = Rig::new("shapes")?;
    rig.scenario("baseline", &|| Ok(()))?;
    let chmod = |mode: u32| {
        let target = rig.file("src/in.txt");
        move || -> Test {
            fs::set_permissions(&target, fs::Permissions::from_mode(mode))?;
            Ok(())
        }
    };
    rig.scenario("chmod +x", &chmod(0o755))?;
    rig.scenario("chmod -x", &chmod(0o644))?;
    // A tracked file and an untracked one deleted.
    rig.scenario("delete a tracked file", &|| {
        fs::remove_file(rig.file("src/zzzz.txt")).ok();
        Ok(())
    })?;
    rig.scenario("delete an untracked file", &|| {
        fs::remove_file(rig.file("src/untracked.txt")).ok();
        Ok(())
    })?;
    rig.scenario("a new untracked file", &|| {
        fs::write(rig.file("src/brand-new.txt"), "new\n")?;
        Ok(())
    })?;
    // A file turned into a link and back.
    let target = rig.file("src/in.txt");
    let other = rig.file("src/tracked.txt");
    let original = fs::read(&target)?;
    rig.scenario("a file turned into a link", &|| {
        fs::remove_file(&target).ok();
        std::os::unix::fs::symlink("tracked.txt", &target)?;
        Ok(())
    })?;
    rig.scenario("a link turned back into a file", &|| {
        fs::remove_file(&target).ok();
        fs::write(&target, &original)?;
        Ok(())
    })?;
    assert!(other.exists());
    Ok(())
}

#[test]
fn an_output_restored_by_a_hit_that_was_new_ignored_or_deleted_gives_the_same_keys() -> Test {
    if skip() {
        return Ok(());
    }
    let rig = Rig::new("outputs")?;
    rig.scenario("baseline", &|| Ok(()))?;
    let out = rig.file("out");
    let dist = rig.file("dist");
    // New: the outputs are not there, a hit writes them (they are not in the listing).
    rig.scenario("outputs new", &|| {
        fs::remove_dir_all(&out).ok();
        Ok(())
    })?;
    // Ignored: `dist/` is ignored, a hit writes there without the listing changing.
    rig.scenario("ignored outputs new", &|| {
        fs::remove_dir_all(&dist).ok();
        Ok(())
    })?;
    // Deleted: a file the outputs cover that the record does not hold goes with the restore.
    rig.scenario("a stale output", &|| {
        fs::create_dir_all(&out)?;
        fs::write(out.join("stale.txt"), "stale\n")?;
        fs::create_dir_all(&dist)?;
        fs::write(dist.join("stale.txt"), "stale\n")?;
        Ok(())
    })?;
    // Both at once, and a file the outputs do not cover left beside them.
    rig.scenario("everything at once", &|| {
        fs::remove_dir_all(&out).ok();
        fs::remove_dir_all(&dist).ok();
        fs::write(rig.file("src/beside.txt"), "beside\n")?;
        Ok(())
    })?;
    Ok(())
}

#[test]
fn a_hit_keeps_the_listing_and_a_miss_does_not() -> Test {
    if skip() {
        return Ok(());
    }
    let rig = Rig::new("listing")?;
    // The first run is all misses: every task that ran drops the listing.
    let first = rig.run("warm", "verify", &|| Ok(()))?;
    assert!(first.kept.is_empty(), "{first:?}");
    assert!(!first.again.is_empty(), "{first:?}");
    // The second is all hits. The outputs exist and are the record's, so a hit leaves the
    // listing as a fresh one would give it, and nothing lists the files again.
    let second = rig.run("warm", "verify", &|| Ok(()))?;
    assert!(second.differs.is_empty(), "{second:?}");
    assert!(
        second.kept.iter().any(|id| id.ends_with("#dist")),
        "a hit that wrote only ignored files that were there keeps the listing: {second:?}"
    );
    // A hit whose outputs are new in the listing (untracked, not ignored) lists again.
    let third = rig.run("warm", "verify", &|| {
        fs::remove_dir_all(rig.file("out"))?;
        Ok(())
    })?;
    assert!(
        third.again.iter().any(|id| id.ends_with("#build")),
        "{third:?}"
    );
    assert!(third.differs.is_empty(), "{third:?}");
    // A change of the old behaviour's: the same keys.
    let old = rig.run("old", "off,fresh", &|| Ok(()))?;
    assert_eq!(old.keys, third.keys);
    assert!(old.kept.is_empty(), "{old:?}");
    Ok(())
}

#[test]
fn a_restore_that_writes_a_gitignore_lists_again() -> Test {
    if skip() {
        return Ok(());
    }
    // A task whose output is an ignore file changes what git lists: the listing is never kept.
    let repo = RunRepo::new("ignore", "schema = 1\n", &["a"])?;
    repo.write(
        "codebase.toml",
        &format!(
            "schema = 1\n\n[tasks.gen]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"src/**\"]\noutputs = [\"gen/**\"]\n\n[tasks.consume]\nfor = \"*\"\nneeds = [\"gen\"]\nrun = '''{}'''\ninputs = [\"src/**\", \"gen/**\"]\n",
            fx("put:gen/.gitignore:hidden.txt,put:gen/hidden.txt:h,put:gen/shown.txt:s"),
            fx("out:used"),
        )
        .replace(run_fixture::FX, &repo.fixture.to_string_lossy()),
    )?;
    repo.write("packages/a/src/in.txt", "1\n")?;
    commit_all(&repo.dir)?;
    std::thread::sleep(Duration::from_millis(2300));
    let json = repo.root.join("run.json");
    let json = json.to_string_lossy().into_owned();
    let mut keys = Vec::new();
    for (mode, flags) in [("old", "off,fresh"), ("first", "verify"), ("hit", "verify")] {
        fs::remove_dir_all(repo.dir.join("packages/a/gen")).ok();
        let output = repo.run(
            &["run", "consume", "--jobs", "1", "--json", &json],
            &[("CODEBASE_TEST_STAT", flags)],
        )?;
        assert_eq!(code(&output), 0, "{mode}: {}{}", out(&output), err(&output));
        let stderr = err(&output);
        assert!(!stderr.contains("listing differs"), "{mode}: {stderr}");
        keys.push(keys_of(Path::new(&json))?);
        if mode == "hit" {
            assert!(
                stderr.contains("listing made again after packages/a#gen"),
                "{stderr}"
            );
        }
    }
    assert_eq!(keys.first(), keys.get(1));
    assert_eq!(keys.first(), keys.get(2));
    Ok(())
}

/// The key of each task of the run document in `file`.
fn keys_of(file: &Path) -> Result<BTreeMap<String, String>, Box<dyn Error>> {
    let document: Value = serde_json::from_str(&fs::read_to_string(file)?)?;
    let mut keys = BTreeMap::new();
    for task in document
        .get("tasks")
        .and_then(Value::as_array)
        .ok_or("no tasks")?
    {
        let id = task.get("id").and_then(Value::as_str);
        let key = task
            .get("cache")
            .and_then(|cache| cache.get("key"))
            .and_then(Value::as_str);
        if let (Some(id), Some(key)) = (id, key) {
            keys.insert(id.to_owned(), key.to_owned());
        }
    }
    Ok(keys)
}

fn commit_all(dir: &Path) -> Test {
    for args in [
        vec!["add", "-A"],
        vec![
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "more",
        ],
    ] {
        let status = std::process::Command::new("git")
            .args(&args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .status()?;
        assert!(status.success(), "git {args:?}");
    }
    Ok(())
}
