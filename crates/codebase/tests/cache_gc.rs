//! Milestone J2 of MIS-0056 (DEC-0061 6): `codebase cache gc [--max <size>]` and the collection
//! at the end of a run.
//!
//! A store over its limit keeps the most recently hit records and what they reach, removes the
//! rest and fits the limit; `--max 0` empties it and `cache/releases/` is untouched; a collection
//! started while a run restores waits for the run, which completes and verifies, and then
//! collects; a run's own collection is skipped while another process holds the store and runs
//! when none does; a hit updates the use time of its record; a store that is a link is refused.
//!
//! The tasks are copies of this test binary (`support/run_fixture.rs`).

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use regex::Regex;
use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};
use serde_json::Value;

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

/// Three projects whose task `build` writes `out/<name>.txt` from `src/`, with a counter.
struct Rig {
    repo: RunRepo,
    counter: PathBuf,
    json: PathBuf,
}

impl Rig {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let repo = RunRepo::new(label, "schema = 1\n", &["a", "b", "c"])?;
        let counter = repo.root.join("counter");
        let contract = format!(
            "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"src/**\"]\noutputs = [\"out/**\"]\n",
            fx(&format!(
                "append:build:{},put:out/made.txt:{}",
                counter.display(),
                "x".repeat(2000)
            ))
        )
        .replace(run_fixture::FX, &repo.fixture.to_string_lossy());
        repo.write("codebase.toml", &contract)?;
        for project in ["a", "b", "c"] {
            repo.write(&format!("packages/{project}/src/in.txt"), "1\n")?;
        }
        let json = repo.root.join("run.json");
        Ok(Self {
            repo,
            counter,
            json,
        })
    }

    fn go(
        &self,
        target: &str,
        args: &[&str],
        env: &[(&str, &str)],
    ) -> Result<std::process::Output, Box<dyn Error>> {
        let json = self.json.to_string_lossy().into_owned();
        let mut all = vec!["run", target, "--jobs", "1", "--json", &json, "--cache"];
        all.extend_from_slice(args);
        self.repo.run(&all, env)
    }

    fn gc(&self, args: &[&str]) -> Result<std::process::Output, Box<dyn Error>> {
        let mut all = vec!["cache", "gc"];
        all.extend_from_slice(args);
        self.repo.run(&all, &[])
    }

    fn runs(&self) -> usize {
        fs::read_to_string(&self.counter).map_or(0, |text| text.lines().count())
    }

    fn status(&self, id: &str) -> Result<String, Box<dyn Error>> {
        let document: Value = serde_json::from_str(&fs::read_to_string(&self.json)?)?;
        document
            .get("tasks")
            .and_then(Value::as_array)
            .and_then(|tasks| {
                tasks
                    .iter()
                    .find(|t| t.get("id").and_then(Value::as_str) == Some(id))
                    .and_then(|t| t.pointer("/cache/status").and_then(Value::as_str))
                    .map(str::to_owned)
            })
            .ok_or_else(|| format!("no status for {id}").into())
    }

    fn cache_dir(&self) -> PathBuf {
        self.repo.home.join("cache")
    }

    /// The record of a task, from the key of its last run.
    fn record(&self, id: &str) -> Result<PathBuf, Box<dyn Error>> {
        let document: Value = serde_json::from_str(&fs::read_to_string(&self.json)?)?;
        let key = document
            .get("tasks")
            .and_then(Value::as_array)
            .and_then(|tasks| {
                tasks
                    .iter()
                    .find(|t| t.get("id").and_then(Value::as_str) == Some(id))
            })
            .and_then(|t| t.pointer("/cache/key").and_then(Value::as_str))
            .ok_or("no key")?
            .to_owned();
        Ok(self
            .cache_dir()
            .join("ac/sha256")
            .join(key.get(..2).unwrap_or("00"))
            .join(key))
    }
}

/// `removed <n> records, ...` and `kept <n> records, ...`: the numbers of each line.
fn numbers(text: &str, line: &str) -> Result<Vec<u64>, Box<dyn Error>> {
    let found = text
        .lines()
        .find(|l| l.starts_with(line))
        .ok_or_else(|| format!("no `{line}` line in\n{text}"))?;
    Ok(Regex::new(r"\d+")?
        .find_iter(found)
        .filter_map(|m| m.as_str().parse().ok())
        .collect())
}

fn age(path: &Path, seconds: u64) -> Test {
    let file = fs::OpenOptions::new().write(true).open(path)?;
    file.set_modified(SystemTime::now() - Duration::from_secs(seconds))?;
    Ok(())
}

fn modified(path: &Path) -> Result<SystemTime, Box<dyn Error>> {
    Ok(fs::metadata(path)?.modified()?)
}

#[test]
fn gc_removes_the_least_recently_hit_records_and_what_only_they_reach() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("lru")?;
    for project in ["a", "b", "c"] {
        let target = format!("packages/{project}#build");
        let run = rig.go(&target, &[], &[])?;
        assert_eq!(code(&run), 0, "{}{}", out(&run), err(&run));
    }
    assert_eq!(rig.runs(), 3);
    // Order of use: b is the oldest, then c, then a, which is hit just now.
    let go = |project: &str| rig.go(&format!("packages/{project}#build"), &[], &[]);
    go("b")?;
    age(&rig.record("packages/b#build")?, 3000)?;
    go("c")?;
    age(&rig.record("packages/c#build")?, 2000)?;
    go("a")?;
    age(&rig.record("packages/a#build")?, 1000)?;
    go("a")?;
    assert_eq!(rig.runs(), 3, "a hit ran a task");

    let all = rig.gc(&["--max", "10GiB"])?;
    assert_eq!(code(&all), 0, "{}{}", out(&all), err(&all));
    let kept = numbers(&out(&all), "kept")?;
    assert_eq!(kept.first(), Some(&3), "{}", out(&all));
    assert_eq!(numbers(&out(&all), "removed")?.first(), Some(&0));
    let total = *kept.get(2).ok_or("no bytes")?;
    // One byte under the total: the oldest record has to go, and one is enough.
    let limit = total - 1;
    let done = rig.gc(&["--max", &format!("{limit}B")])?;
    assert_eq!(code(&done), 0, "{}{}", out(&done), err(&done));
    assert_eq!(numbers(&out(&done), "removed")?.first(), Some(&1));
    let left = numbers(&out(&done), "kept")?;
    assert_eq!(left.first(), Some(&2), "{}", out(&done));
    assert!(left.get(2).is_some_and(|bytes| *bytes <= limit));
    // `a` and `c` are hits, `b` is a miss.
    for (project, status) in [("a", "hit"), ("c", "hit"), ("b", "miss")] {
        let run = rig.go(&format!("packages/{project}#build"), &[], &[])?;
        assert_eq!(code(&run), 0, "{}{}", out(&run), err(&run));
        assert_eq!(rig.status(&format!("packages/{project}#build"))?, status);
    }
    Ok(())
}

#[test]
fn max_zero_empties_the_store_and_leaves_the_releases_and_the_rest_alone() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("zero")?;
    for project in ["a", "b"] {
        assert_eq!(
            code(&rig.go(&format!("packages/{project}#build"), &[], &[])?),
            0
        );
    }
    let releases = rig.cache_dir().join("releases");
    fs::create_dir_all(&releases)?;
    fs::write(releases.join("tool.json"), "{\"kept\":true}")?;
    fs::write(rig.repo.home.join("neighbour"), "mine")?;
    let before: Vec<_> = fs::read_dir(rig.repo.dir.join("packages/a/out"))?.collect();
    assert_eq!(before.len(), 1);
    let done = rig.gc(&["--max", "0"])?;
    assert_eq!(code(&done), 0, "{}{}", out(&done), err(&done));
    assert_eq!(numbers(&out(&done), "removed")?.first(), Some(&2));
    let left = numbers(&out(&done), "kept")?;
    assert_eq!(&left[..3], &[0, 0, 0], "{}", out(&done));
    assert_eq!(
        fs::read_to_string(releases.join("tool.json"))?,
        "{\"kept\":true}"
    );
    assert_eq!(fs::read_to_string(rig.repo.home.join("neighbour"))?, "mine");
    // The working tree is not the store's: the outputs of the tasks are where they were.
    assert!(rig.repo.dir.join("packages/a/out/made.txt").exists());
    // The next run is a miss and stores again.
    assert_eq!(code(&rig.go("packages/a#build", &[], &[])?), 0);
    assert_eq!(rig.status("packages/a#build")?, "miss");
    assert_eq!(rig.runs(), 3);
    Ok(())
}

#[test]
fn the_limit_comes_from_max_then_from_the_configuration_and_is_checked() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("limit")?;
    assert_eq!(code(&rig.go("packages/a#build", &[], &[])?), 0);
    // Without a configuration the limit is 10 GiB.
    let default = rig.gc(&[])?;
    assert_eq!(code(&default), 0, "{}{}", out(&default), err(&default));
    assert!(
        out(&default).contains("limit 10737418240 bytes"),
        "{}",
        out(&default)
    );
    fs::write(
        rig.repo.home.join("config.toml"),
        "[cache]\nmax_size = \"1B\"\n",
    )?;
    // `--max` wins over the configuration.
    let wins = rig.gc(&["--max", "1GiB"])?;
    assert_eq!(
        numbers(&out(&wins), "removed")?.first(),
        Some(&0),
        "{}",
        out(&wins)
    );
    // The configuration is used otherwise: nothing fits in one byte.
    let configured = rig.gc(&[])?;
    assert_eq!(
        code(&configured),
        0,
        "{}{}",
        out(&configured),
        err(&configured)
    );
    assert_eq!(numbers(&out(&configured), "removed")?.first(), Some(&1));
    for bad in ["10", "abc", "1.5GiB", "-1B", "01B", ""] {
        let refused = rig.gc(&["--max", bad])?;
        assert_eq!(
            code(&refused),
            2,
            "{bad:?}: {}{}",
            out(&refused),
            err(&refused)
        );
        assert!(err(&refused).contains("invalid value"), "{}", err(&refused));
    }
    fs::write(
        rig.repo.home.join("config.toml"),
        "[cache]\nmax_size = 12\n",
    )?;
    let broken = rig.gc(&[])?;
    assert_eq!(code(&broken), 2, "{}{}", out(&broken), err(&broken));
    assert!(err(&broken).contains("CBK-0537"), "{}", err(&broken));
    Ok(())
}

#[test]
fn a_home_with_no_store_has_nothing_to_collect_and_gets_none_made() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("nostore")?;
    let done = rig.gc(&["--max", "0"])?;
    assert_eq!(code(&done), 0, "{}{}", out(&done), err(&done));
    assert!(out(&done).contains("no task cache"), "{}", out(&done));
    assert!(!rig.cache_dir().exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_store_that_is_a_link_is_refused_and_what_it_points_to_is_untouched() -> Test {
    use std::os::unix::fs::symlink;
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("linked")?;
    let outside = rig.repo.root.join("outside");
    fs::create_dir_all(outside.join("ac/sha256/ab"))?;
    fs::write(
        outside.join("ac/sha256/ab").join("ab".repeat(32)),
        "precious",
    )?;
    symlink(&outside, rig.cache_dir())?;
    let refused = rig.gc(&["--max", "0"])?;
    assert_eq!(code(&refused), 4, "{}{}", out(&refused), err(&refused));
    assert!(err(&refused).contains("CBK-0605"), "{}", err(&refused));
    assert_eq!(
        fs::read_to_string(outside.join("ac/sha256/ab").join("ab".repeat(32)))?,
        "precious"
    );
    // A planted link inside the store, and a forged record: nothing outside is removed.
    fs::remove_file(rig.cache_dir())?;
    assert_eq!(code(&rig.go("packages/a#build", &[], &[])?), 0);
    let record = rig.record("packages/a#build")?;
    fs::write(&record, b"forged")?;
    symlink(&outside, rig.cache_dir().join("cas/sha256/zz"))?;
    let done = rig.gc(&["--max", "0"])?;
    assert_eq!(code(&done), 0, "{}{}", out(&done), err(&done));
    assert!(outside.join("ac/sha256/ab").join("ab".repeat(32)).exists());
    Ok(())
}

#[test]
fn a_hit_updates_the_use_time_of_its_record() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("touch")?;
    assert_eq!(code(&rig.go("packages/a#build", &[], &[])?), 0);
    let record = rig.record("packages/a#build")?;
    age(&record, 5000)?;
    let old = modified(&record)?;
    assert_eq!(code(&rig.go("packages/a#build", &[], &[])?), 0);
    assert_eq!(rig.status("packages/a#build")?, "hit");
    assert!(modified(&record)? > old + Duration::from_secs(4000));
    Ok(())
}

#[test]
fn a_collection_started_while_a_run_restores_waits_for_it_and_never_takes_what_it_restores() -> Test
{
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("race")?;
    assert_eq!(code(&rig.go("packages/a#build", &[], &[])?), 0);
    let made = rig.repo.dir.join("packages/a/out/made.txt");
    let expected = fs::read(&made)?;
    let hold = rig.repo.root.join("hold");
    let reached = rig.repo.root.join("hold.reached");
    let go = rig.repo.root.join("hold.go");
    let rounds = 20;
    for round in 0..rounds {
        for file in [&reached, &go] {
            fs::remove_file(file).ok();
        }
        fs::remove_dir_all(rig.repo.dir.join("packages/a/out")).ok();
        // The run restores and is held in the middle of copying a blob.
        let mut command = rig.repo.command(
            &[
                "run",
                "packages/a#build",
                "--jobs",
                "1",
                "--json",
                &rig.json.to_string_lossy(),
                "--cache",
            ],
            &[("CODEBASE_TEST_RESTORE_HOLD", &hold.to_string_lossy())],
        );
        let mut run = command.spawn()?;
        wait_for(&reached, &mut run)?;
        // A collection that would take everything.
        let mut collector = rig
            .repo
            .command(&["cache", "gc", "--max", "0"], &[])
            .spawn()?;
        std::thread::sleep(Duration::from_millis(150));
        assert!(
            collector.try_wait()?.is_none(),
            "round {round}: the collection did not wait for the run"
        );
        fs::write(&go, "")?;
        let finished = run.wait_with_output()?;
        assert_eq!(code(&finished), 0, "round {round}: {}", err(&finished));
        assert_eq!(fs::read(&made)?, expected, "round {round}");
        assert_eq!(rig.status("packages/a#build")?, "hit", "round {round}");
        let collected = collector.wait_with_output()?;
        assert_eq!(code(&collected), 0, "round {round}: {}", err(&collected));
        // The store is empty now: the next round stores again.
        assert_eq!(
            numbers(&out(&collected), "kept")?.first(),
            Some(&0),
            "round {round}"
        );
        let again = rig.go("packages/a#build", &[], &[])?;
        assert_eq!(code(&again), 0, "round {round}: {}", err(&again));
        assert_eq!(rig.status("packages/a#build")?, "miss", "round {round}");
    }
    Ok(())
}

fn wait_for(path: &Path, child: &mut std::process::Child) -> Test {
    let start = Instant::now();
    while !path.exists() {
        if let Some(status) = child.try_wait()? {
            return Err(format!("the run ended ({status}) before the hold").into());
        }
        if start.elapsed() > Duration::from_secs(60) {
            child.kill()?;
            return Err("the run never reached the hold".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

#[test]
fn a_run_collects_at_its_end_when_the_store_is_over_its_limit_and_nobody_else_holds_it() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("auto")?;
    assert_eq!(code(&rig.go("packages/a#build", &[], &[])?), 0);
    let size = numbers(&out(&rig.gc(&["--max", "10GiB"])?), "kept")?
        .get(2)
        .copied()
        .ok_or("no size")?;
    // Room for one record and what it reaches.
    fs::write(
        rig.repo.home.join("config.toml"),
        format!("[cache]\nmax_size = \"{}B\"\n", size + 400),
    )?;
    // Another process holds the store, as a run in progress would: the run is not delayed, and
    // does not collect.
    let store = codebase_cache::store::Store::new(&rig.repo.home, Default::default())?;
    let held = store.lock_shared(Duration::from_secs(5))?;
    let busy = rig.go("packages/b#build", &[], &[])?;
    assert_eq!(code(&busy), 0, "{}{}", out(&busy), err(&busy));
    let records = fs::read_dir(rig.cache_dir().join("ac/sha256"))?
        .flatten()
        .count();
    assert!(records >= 1);
    drop(held);
    assert_eq!(
        numbers(&out(&rig.gc(&["--max", "10GiB"])?), "kept")?.first(),
        Some(&2),
        "the run collected while the store was held"
    );
    // Nobody holds it: the run that stores a third record collects, and the most recently used
    // one is what is left.
    let third = rig.go("packages/c#build", &[], &[])?;
    assert_eq!(code(&third), 0, "{}{}", out(&third), err(&third));
    assert!(
        err(&third).contains("over its limit and was collected"),
        "{}",
        err(&third)
    );
    assert!(
        !err(&busy).contains("over its limit"),
        "the run collected while the store was held: {}",
        err(&busy)
    );
    let after = rig.gc(&["--max", "10GiB"])?;
    assert_eq!(
        numbers(&out(&after), "kept")?.first(),
        Some(&1),
        "{}",
        out(&after)
    );
    let c = rig.go("packages/c#build", &[], &[])?;
    assert_eq!(code(&c), 0);
    assert_eq!(rig.status("packages/c#build")?, "hit");
    Ok(())
}

#[test]
fn a_run_under_its_limit_does_not_collect() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("under")?;
    for project in ["a", "b", "c"] {
        let run = rig.go(&format!("packages/{project}#build"), &[], &[])?;
        assert_eq!(code(&run), 0);
        assert!(
            !err(&run).contains("over its limit"),
            "a run under its limit collected: {}",
            err(&run)
        );
    }
    assert_eq!(
        numbers(&out(&rig.gc(&["--max", "10GiB"])?), "kept")?.first(),
        Some(&3)
    );
    Ok(())
}
