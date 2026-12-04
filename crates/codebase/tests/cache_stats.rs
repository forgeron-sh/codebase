//! Milestone J3 of MIS-0056 (DEC-0061 7): `codebase cache stats [--format text|json]`.
//!
//! Two worktrees with one `CODEBASE_HOME`, a run in each: the JSON gives the hits of the second
//! worktree on records the first stored, per worktree and in total, validates against the
//! committed `schema/codebase-cache-stats-1.json`, and the text equals its golden (sizes, the
//! home and the digests masked). A run with the cache off writes no counters; a counter file that
//! cannot be read is counted and skipped; a home with no store has nothing to report and gets
//! none made; a store that is a link is refused; a reader holding the store does not stop it.
//!
//! The tasks are copies of this test binary (`support/run_fixture.rs`).

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

use regex::Regex;
use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};
use serde_json::Value;

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

struct Rig {
    repo: RunRepo,
    /// The second worktree: a copy of the repository, in another directory, with the same home.
    second: PathBuf,
}

fn copy_tree(from: &Path, to: &Path) -> Test {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

impl Rig {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let repo = RunRepo::new(label, "schema = 1\n", &["a", "b"])?;
        let contract = format!(
            "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"src/**\"]\noutputs = [\"out/**\"]\n\n[tasks.flaky]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"src/**\"]\ncache = false\n",
            fx("put:out/made.txt:0123456789"),
            fx("put:out/other.txt:1")
        )
        .replace(run_fixture::FX, &repo.fixture.to_string_lossy());
        repo.write("codebase.toml", &contract)?;
        for project in ["a", "b"] {
            repo.write(&format!("packages/{project}/src/in.txt"), "1\n")?;
        }
        let git = |args: &[&str]| -> Test {
            let done = std::process::Command::new("git")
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
        let second = repo.root.join("wt2");
        copy_tree(&repo.dir, &second)?;
        Ok(Self { repo, second })
    }

    fn go_in(&self, dir: &Path, target: &str, args: &[&str]) -> Result<Output, Box<dyn Error>> {
        let mut all = vec!["run", target, "--jobs", "1", "--cache"];
        all.extend_from_slice(args);
        Ok(self.repo.command(&all, &[]).current_dir(dir).output()?)
    }

    fn stats(&self, args: &[&str]) -> Result<Output, Box<dyn Error>> {
        let mut all = vec!["cache", "stats"];
        all.extend_from_slice(args);
        self.repo.run(&all, &[])
    }

    fn stats_dir(&self) -> PathBuf {
        self.repo.home.join("cache/stats")
    }

    fn stats_json(&self) -> Result<Value, Box<dyn Error>> {
        let done = self.stats(&["--format", "json"])?;
        assert_eq!(code(&done), 0, "{}{}", out(&done), err(&done));
        Ok(serde_json::from_str(&out(&done))?)
    }
}

fn at(json: &Value, pointer: &str) -> Value {
    json.pointer(pointer).cloned().unwrap_or_default()
}

/// The text with the home, the sizes and the digests of the worktrees masked.
fn masked(text: &str, home: &Path) -> String {
    let sizes = Regex::new(r"\d+(\.\d)? (B|KiB|MiB|GiB|TiB)\b").map_or_else(
        |_| text.to_owned(),
        |re| re.replace_all(text, "<size>").into_owned(),
    );
    let bytes = Regex::new(r"\b\d+ bytes?\b").map_or_else(
        |_| sizes.clone(),
        |re| re.replace_all(&sizes, "<bytes>").into_owned(),
    );
    let digests = Regex::new(r"\b[0-9a-f]{12}\b").map_or_else(
        |_| bytes.clone(),
        |re| re.replace_all(&bytes, "<w>").into_owned(),
    );
    digests.replace(&home.to_string_lossy().into_owned(), "<home>")
}

#[test]
fn a_second_worktree_hits_what_the_first_stored_and_stats_says_so_per_worktree() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("two")?;
    let first = rig.go_in(&rig.repo.dir, "packages/a#build", &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    let second = rig.go_in(&rig.second, "packages/a#build", &[])?;
    assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
    assert!(
        out(&second).contains("restored") || out(&second).contains("cache"),
        "{}",
        out(&second)
    );

    let json = rig.stats_json()?;
    let validator = jsonschema::validator_for(&serde_json::from_str(&fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schema/codebase-cache-stats-1.json"),
    )?)?)?;
    assert!(validator.is_valid(&json), "{json}");
    assert_eq!(at(&json, "/schema"), "codebase-cache-stats/1");
    assert_eq!(at(&json, "/runs/runs"), 2);
    assert_eq!(at(&json, "/runs/hits"), 1);
    assert_eq!(at(&json, "/runs/misses"), 1);
    assert_eq!(at(&json, "/runs/uncacheable"), 0);
    assert!(at(&json, "/runs/bytes_stored").as_u64().unwrap_or(0) > 0);
    assert!(at(&json, "/runs/bytes_restored").as_u64().unwrap_or(0) > 0);
    assert_eq!(at(&json, "/store/records"), 1);
    assert_eq!(at(&json, "/unreadable"), 0);
    // Two worktrees, named by their directories, `repo` and `wt2`, the second with the hit.
    assert_eq!(at(&json, "/worktrees/0/name"), "repo");
    assert_eq!(at(&json, "/worktrees/0/hits"), 0);
    assert_eq!(at(&json, "/worktrees/0/misses"), 1);
    assert_eq!(at(&json, "/worktrees/1/name"), "wt2");
    assert_eq!(at(&json, "/worktrees/1/hits"), 1);
    assert_eq!(at(&json, "/worktrees/1/misses"), 0);
    let first_digest = at(&json, "/worktrees/0/worktree");
    let second_digest = at(&json, "/worktrees/1/worktree");
    assert_ne!(first_digest, second_digest);
    // Nothing in the counters names a path of the machine but the name of the directory.
    let files: Vec<_> = fs::read_dir(rig.stats_dir())?.flatten().collect();
    assert_eq!(files.len(), 2);
    for file in files {
        let text = fs::read_to_string(file.path())?;
        assert!(!text.contains(&rig.repo.root.to_string_lossy().into_owned()));
    }

    // The text equals its golden.
    let text = rig.stats(&[])?;
    assert_eq!(code(&text), 0, "{}{}", out(&text), err(&text));
    let golden = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/expect/cache/stats.txt"),
    )?;
    assert_eq!(masked(&out(&text), &rig.repo.home), golden);
    // `text` is the default and `--format text` is the same.
    let again = rig.stats(&["--format", "text"])?;
    assert_eq!(out(&again), out(&text));
    Ok(())
}

#[test]
fn what_is_not_cached_is_counted_and_a_run_with_the_cache_off_writes_nothing() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("kinds")?;
    let off = rig.repo.run(
        &["run", "packages/a#build", "--jobs", "1", "--no-cache"],
        &[],
    )?;
    assert_eq!(code(&off), 0, "{}{}", out(&off), err(&off));
    assert!(
        !rig.stats_dir().exists(),
        "a run with the cache off wrote counters"
    );
    let mixed = rig.go_in(&rig.repo.dir, "packages/a#flaky", &[])?;
    assert_eq!(code(&mixed), 0, "{}{}", out(&mixed), err(&mixed));
    let json = rig.stats_json()?;
    assert_eq!(at(&json, "/runs/runs"), 1);
    assert_eq!(at(&json, "/runs/uncacheable"), 1);
    assert_eq!(at(&json, "/runs/hits"), 0);
    assert_eq!(at(&json, "/runs/bytes_stored"), 0);
    Ok(())
}

#[test]
fn a_counter_file_that_cannot_be_read_is_counted_and_skipped() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("bad")?;
    let first = rig.go_in(&rig.repo.dir, "packages/a#build", &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    fs::write(rig.stats_dir().join("garbage.json"), "{")?;
    fs::write(rig.stats_dir().join("unknown.json"), "{\"schema\":\"x\"}")?;
    let json = rig.stats_json()?;
    assert_eq!(at(&json, "/runs/runs"), 1);
    assert_eq!(at(&json, "/unreadable"), 2);
    let text = out(&rig.stats(&[])?);
    assert!(text.contains("2 counter files could not be read"), "{text}");
    Ok(())
}

#[test]
fn a_home_with_no_store_has_nothing_to_report_and_gets_none_made() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("nostore")?;
    let text = rig.stats(&[])?;
    assert_eq!(code(&text), 0, "{}{}", out(&text), err(&text));
    assert!(out(&text).contains("no task cache"), "{}", out(&text));
    let json = rig.stats_json()?;
    assert_eq!(at(&json, "/runs/runs"), 0);
    assert_eq!(at(&json, "/store/records"), 0);
    assert_eq!(at(&json, "/worktrees").as_array().map(Vec::len), Some(0));
    assert!(!rig.repo.home.join("cache").exists());
    Ok(())
}

#[test]
fn a_bad_format_is_a_usage_error() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("format")?;
    let done = rig.stats(&["--format", "yaml"])?;
    assert_eq!(code(&done), 2, "{}{}", out(&done), err(&done));
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_store_that_is_a_link_is_refused_and_what_it_points_to_is_untouched() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("link")?;
    let elsewhere = rig.repo.root.join("elsewhere");
    fs::create_dir_all(elsewhere.join("stats"))?;
    fs::write(elsewhere.join("stats/x.json"), "{}")?;
    std::os::unix::fs::symlink(&elsewhere, rig.repo.home.join("cache"))?;
    let done = rig.stats(&[])?;
    assert_eq!(code(&done), 4, "{}{}", out(&done), err(&done));
    assert!(err(&done).contains("CBK-0605"), "{}", err(&done));
    assert!(elsewhere.join("stats/x.json").exists());
    Ok(())
}

#[test]
fn a_run_holding_the_store_does_not_stop_the_report() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("held")?;
    let first = rig.go_in(&rig.repo.dir, "packages/a#build", &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    let store = codebase_cache::store::Store::new(&rig.repo.home, Default::default())?;
    let held = store.lock_shared(Duration::from_secs(5))?;
    let started = std::time::Instant::now();
    let json = rig.stats_json()?;
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!(at(&json, "/runs/runs"), 1);
    drop(held);
    Ok(())
}
