//! Milestones J2, J3 and J4 of MIS-0055 (DEC-0063, DEC-0064): `codebase run --cache`.
//!
//! J2: with the cache on, a task that appends to a counter file outside the repository runs
//! once over two runs; changing an input runs it again; no option, `--no-cache` and
//! `[cache] enabled = false` give the output of a run without a cache; `[cache] enabled = true`
//! turns it on; the experimental line is printed once; a hit takes no slot of a class; a hit
//! replays the lines of the run that stored them (`tests/expect/cache/replay.*.txt`); a workflow
//! whose tasks all hit says `success (cached)`.
//!
//! J3: the tree after a hit equals the tree after a real run, stale files that match the
//! outputs are removed, and a restore never leaves the repository, never writes through a link,
//! and refuses a record that names what the outputs of the task do not cover.
//!
//! J4: each case that is never stored gives its reason in `cache.reason`, stores no record, and
//! is not a hit on the next run.
//!
//! The tasks are copies of this test binary (`support/run_fixture.rs`); the counter of a task
//! lives beside the repository, so that a task that did not run leaves it unchanged.

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;
use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};
use serde_json::Value;

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

/// Said once when the cache is on (MIS-0061: on by default, DEC-0066).
const ON: &str = "codebase: the task cache is on (docs/cache.md; --no-cache turns it off)\n";

/// A repository with the task `build` of the project `a`: inputs `src/**`, outputs `out/**`.
struct Rig {
    repo: RunRepo,
    counter: PathBuf,
    json: PathBuf,
}

impl Rig {
    /// `actions` are those of the fixture; `COUNT` in them is replaced by the action that adds
    /// a line to the counter. `task` is what follows `run` in the table of `build`.
    fn new(label: &str, actions: &str, task: &str) -> Result<Self, Box<dyn Error>> {
        Self::with(label, &[("build", actions, task)], "")
    }

    fn with(label: &str, tasks: &[(&str, &str, &str)], more: &str) -> Result<Self, Box<dyn Error>> {
        Self::in_projects(label, &["a", "b"], tasks, more)
    }

    /// As `with`, over the projects `packages/<name>` of `projects`.
    fn in_projects(
        label: &str,
        projects: &[&str],
        tasks: &[(&str, &str, &str)],
        more: &str,
    ) -> Result<Self, Box<dyn Error>> {
        let repo = RunRepo::new(label, "schema = 1\n", projects)?;
        let counter = repo.root.join("counter");
        let mut contract = String::from("schema = 1\n");
        for (name, actions, task) in tasks {
            let root = &repo.root;
            let actions = actions
                .replace("COUNT", &format!("append:{name}:{}", counter.display()))
                .replace(
                    "ONCE",
                    &format!("fail-once:{}", root.join("once").display()),
                )
                .replace(
                    "STARTED",
                    &format!("put:{}:1", root.join("started").display()),
                )
                .replace("SKIP", &root.join("skip").display().to_string())
                .replace(
                    "GO",
                    &format!("wait-file:60000:{}", root.join("go").display()),
                );
            contract.push_str(&format!(
                "\n[tasks.{name}]\nfor = \"*\"\nrun = '''{}'''\n{task}\n",
                fx(&actions)
            ));
        }
        contract.push_str(more);
        repo.write(
            "codebase.toml",
            &contract.replace(run_fixture::FX, &repo.fixture.to_string_lossy()),
        )?;
        for project in projects {
            repo.write(&format!("packages/{project}/src/in.txt"), "1\n")?;
        }
        let json = repo.root.join("run.json");
        Ok(Self {
            repo,
            counter,
            json,
        })
    }

    /// `codebase run <target> --jobs 1 --json <file> <args>`.
    fn go(
        &self,
        target: &str,
        args: &[&str],
        env: &[(&str, &str)],
    ) -> Result<std::process::Output, Box<dyn Error>> {
        let json = self.json.to_string_lossy().into_owned();
        let mut all = vec!["run"];
        all.extend(target.split_whitespace());
        all.extend_from_slice(&["--jobs", "1", "--json", &json]);
        all.extend_from_slice(args);
        self.repo.run(&all, env)
    }

    /// The runs of the tasks counted so far.
    fn runs(&self) -> usize {
        fs::read_to_string(&self.counter).map_or(0, |text| text.lines().count())
    }

    /// The document of the last run.
    fn document(&self) -> Result<Value, Box<dyn Error>> {
        Ok(serde_json::from_str(&fs::read_to_string(&self.json)?)?)
    }

    /// The `cache` of the task `id` in the document of the last run.
    fn cache_of(&self, id: &str) -> Result<Value, Box<dyn Error>> {
        let document = self.document()?;
        let tasks = document
            .get("tasks")
            .and_then(Value::as_array)
            .ok_or("no tasks")?;
        let task = tasks
            .iter()
            .find(|t| t.get("id").and_then(Value::as_str) == Some(id))
            .ok_or_else(|| format!("no task {id}"))?;
        Ok(task.get("cache").cloned().unwrap_or(Value::Null))
    }

    fn config(&self, text: &str) -> Test {
        fs::write(self.repo.home.join("config.toml"), text)?;
        Ok(())
    }

    /// The records of the store.
    fn records(&self) -> usize {
        count_files(&self.repo.home.join("cache").join("ac"))
    }

    fn out_dir(&self) -> PathBuf {
        self.repo.dir.join("packages/a/out")
    }
}

fn count_files(dir: &Path) -> usize {
    fs::read_dir(dir).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .map(|e| {
                if e.path().is_dir() {
                    count_files(&e.path())
                } else {
                    1
                }
            })
            .sum()
    })
}

fn masked(text: &str) -> Result<String, Box<dyn Error>> {
    let duration = Regex::new(r"(?m)  \d+\.\ds$")?;
    Ok(duration.replace_all(text, "  <duration>").into_owned())
}

fn lines_with(text: &str, prefix: &str) -> String {
    text.lines()
        .filter(|line| line.starts_with(prefix))
        .map(|line| format!("{line}\n"))
        .collect()
}

fn expected(name: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/expect/cache")
            .join(name),
    )?
    .replace("\r\n", "\n"))
}

const BUILD: &str = "inputs = [\"src/**\"]\noutputs = [\"out/**\"]\n";

#[test]
fn a_task_runs_once_over_two_runs_and_the_second_is_a_hit() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("hit", "COUNT,put:out/a.txt:made", BUILD)?;
    let first = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    assert_eq!(rig.runs(), 1);
    assert!(
        out(&first).contains("ok          packages/a#build  1 attempt  "),
        "{}",
        out(&first)
    );
    assert_eq!(err(&first).matches(ON).count(), 1);
    let cache = rig.cache_of("packages/a#build")?;
    assert_eq!(cache["status"], "miss", "{cache}");
    assert!(cache.get("reason").is_none(), "{cache}");
    let key = cache["key"].as_str().ok_or("no key")?.to_owned();
    assert_eq!(key.len(), 64);
    assert_eq!(rig.records(), 1);

    fs::remove_dir_all(rig.out_dir())?;
    let second = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
    assert_eq!(rig.runs(), 1, "the task ran again");
    assert!(
        out(&second).contains("ok          packages/a#build  cached  "),
        "{}",
        out(&second)
    );
    assert!(
        out(&second).contains("1 task: 1 ok, 0 flaky, 0 failed"),
        "{}",
        out(&second)
    );
    assert_eq!(err(&second).matches(ON).count(), 1);
    let cache = rig.cache_of("packages/a#build")?;
    assert_eq!(cache["status"], "hit", "{cache}");
    assert_eq!(cache["key"], key.as_str());
    let task = &rig.document()?["tasks"][0];
    assert_eq!(task["attempts"], 0);
    assert_eq!(
        fs::read_to_string(rig.out_dir().join("a.txt"))?.replace("\r\n", "\n"),
        "made\n"
    );
    Ok(())
}

#[test]
fn changing_an_input_runs_the_task_again() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("input", "COUNT,put:out/a.txt:made", BUILD)?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    assert_eq!(rig.runs(), 1);
    rig.repo.write("packages/a/src/in.txt", "2\n")?;
    let third = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&third), 0, "{}{}", out(&third), err(&third));
    assert_eq!(rig.runs(), 2);
    assert_eq!(
        rig.cache_of("packages/a#build")?.get("status"),
        Some(&Value::from("miss"))
    );
    // The new result is stored: a fourth run is a hit again.
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    assert_eq!(rig.runs(), 2);
    assert_eq!(rig.cache_of("packages/a#build")?["status"], "hit");
    Ok(())
}

#[test]
fn turned_off_nothing_changes_and_nothing_is_written() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("off", "COUNT,out:hello,put:out/a.txt:made", BUILD)?;
    // MIS-0061: the reference is `--no-cache`, since a run with no flag now uses the cache.
    let plain = rig.go("packages/a#build", &["--no-cache"], &[])?;
    assert_eq!(code(&plain), 0, "{}{}", out(&plain), err(&plain));
    let plain_document = rig.document()?;
    assert!(plain_document["tasks"][0].get("cache").is_none());
    let (plain_out, plain_err) = (masked(&out(&plain))?, err(&plain));
    assert!(!plain_err.contains("cache"), "{plain_err}");

    rig.config("[cache]\nenabled = false\n")?;
    let configured = rig.go("packages/a#build", &[], &[])?;
    assert_eq!(masked(&out(&configured))?, plain_out);
    assert_eq!(err(&configured), plain_err);
    assert!(rig.document()?["tasks"][0].get("cache").is_none());

    // `--no-cache` wins over a configuration that turns it on, and over the default.
    rig.config("[cache]\nenabled = true\n")?;
    let beaten = rig.go("packages/a#build", &["--no-cache"], &[])?;
    assert_eq!(masked(&out(&beaten))?, plain_out);
    assert_eq!(err(&beaten), plain_err);
    rig.config("")?;
    let default_beaten = rig.go("packages/a#build", &["--no-cache"], &[])?;
    assert_eq!(masked(&out(&default_beaten))?, plain_out);
    assert_eq!(err(&default_beaten), plain_err);

    assert_eq!(rig.runs(), 4);
    assert!(!rig.repo.home.join("cache").exists(), "a store was made");
    Ok(())
}

#[test]
fn with_no_flag_and_no_configuration_the_cache_is_on() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // A fresh home with no configuration file at all.
    let rig = Rig::new("default", "COUNT,put:out/a.txt:made", BUILD)?;
    assert!(!rig.repo.home.join("config.toml").exists());
    let first = rig.go("packages/a#build", &[], &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    assert_eq!(err(&first).matches(ON).count(), 1, "{}", err(&first));
    assert_eq!(rig.cache_of("packages/a#build")?["status"], "miss");
    let second = rig.go("packages/a#build", &[], &[])?;
    assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
    assert_eq!(rig.runs(), 1);
    assert_eq!(rig.cache_of("packages/a#build")?["status"], "hit");
    assert!(out(&second).contains("  cached  "), "{}", out(&second));

    // A `[cache]` table that does not say `enabled` leaves the default.
    rig.config("[cache]\nmax_size = \"1GiB\"\n")?;
    let sized = rig.go("packages/a#build", &[], &[])?;
    assert_eq!(code(&sized), 0, "{}{}", out(&sized), err(&sized));
    assert_eq!(rig.runs(), 1);
    assert_eq!(rig.cache_of("packages/a#build")?["status"], "hit");
    Ok(())
}

#[test]
fn the_cache_flag_wins_over_a_machine_that_turned_it_off() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("flag-wins", "COUNT,put:out/a.txt:made", BUILD)?;
    rig.config("[cache]\nenabled = false\n")?;
    let first = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    let second = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
    assert_eq!(rig.runs(), 1);
    assert_eq!(rig.cache_of("packages/a#build")?["status"], "hit");
    // Without the flag, the machine's `false` holds again.
    let third = rig.go("packages/a#build", &[], &[])?;
    assert_eq!(code(&third), 0, "{}{}", out(&third), err(&third));
    assert_eq!(rig.runs(), 2);
    assert!(rig.document()?["tasks"][0].get("cache").is_none());
    Ok(())
}

/// The line said when the repository turned the cache off and `--cache` asked for it.
const REPOSITORY_OFF: &str = "codebase: the task cache is off: the contract of this repository says `[cache] enabled = false` (docs/cache.md)\n";

#[test]
fn a_repository_turns_the_cache_off_even_against_the_flag() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::with(
        "repo-off",
        &[("build", "COUNT,put:out/a.txt:made", BUILD)],
        "\n[cache]\nenabled = false\n",
    )?;
    for args in [&[][..], &["--cache"][..]] {
        for _ in 0..2 {
            let run = rig.go("packages/a#build", args, &[])?;
            assert_eq!(code(&run), 0, "{}{}", out(&run), err(&run));
            assert!(rig.document()?["tasks"][0].get("cache").is_none());
            assert!(!err(&run).contains(ON), "{}", err(&run));
            // Said only when `--cache` asked for what the repository refuses.
            assert_eq!(
                err(&run).matches(REPOSITORY_OFF).count(),
                usize::from(!args.is_empty()),
                "{}",
                err(&run)
            );
        }
    }
    assert_eq!(rig.runs(), 4);
    assert!(!rig.repo.home.join("cache").exists(), "a store was made");
    // A machine that turns it on changes nothing either.
    rig.config("[cache]\nenabled = true\n")?;
    let configured = rig.go("packages/a#build", &[], &[])?;
    assert_eq!(code(&configured), 0, "{}", err(&configured));
    assert_eq!(rig.runs(), 5);
    // `--summarize` names the reason.
    let summarize = rig.go("packages/a#build", &["--summarize"], &[])?;
    assert_eq!(code(&summarize), 2, "{}", err(&summarize));
    assert!(
        err(&summarize).contains("`[cache] enabled = false`"),
        "{}",
        err(&summarize)
    );
    assert!(
        err(&summarize).contains("contract of this repository"),
        "{}",
        err(&summarize)
    );
    Ok(())
}

#[test]
fn a_layer_turns_the_cache_off_for_the_repository() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("layer-off", "COUNT,put:out/a.txt:made", BUILD)?;
    rig.repo.write(
        "layers/policy/layer.toml",
        "name = \"policy\"\nversion = \"1.0.0\"\nschema = 1\n",
    )?;
    rig.repo.write(
        "layers/policy/rules/no-cache/rule.toml",
        "schema = 1\n\n[cache]\nenabled = false\n",
    )?;
    let contract = fs::read_to_string(rig.repo.dir.join("codebase.toml"))?;
    rig.repo.write(
        "codebase.toml",
        &contract.replacen(
            "schema = 1\n",
            "schema = 1\nextends = [\"path:layers/policy\"]\n",
            1,
        ),
    )?;
    let lock = rig.repo.run(&["lock"], &[])?;
    assert_eq!(code(&lock), 0, "{}{}", out(&lock), err(&lock));
    for _ in 0..2 {
        let run = rig.go("packages/a#build", &["--cache"], &[])?;
        assert_eq!(code(&run), 0, "{}{}", out(&run), err(&run));
        assert_eq!(
            err(&run).matches(REPOSITORY_OFF).count(),
            1,
            "{}",
            err(&run)
        );
    }
    assert_eq!(rig.runs(), 2);
    assert!(!rig.repo.home.join("cache").exists(), "a store was made");
    Ok(())
}

#[test]
fn a_repository_that_turns_the_cache_on_is_a_contract_error() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::with(
        "repo-on",
        &[("build", "COUNT,put:out/a.txt:made", BUILD)],
        "\n[cache]\nenabled = true\n",
    )?;
    let run = rig.go("packages/a#build", &[], &[])?;
    assert_eq!(code(&run), 2, "{}{}", out(&run), err(&run));
    assert!(err(&run).contains("CBK-0613"), "{}", err(&run));
    assert_eq!(rig.runs(), 0);
    let check = rig.repo.run(&["check"], &[])?;
    assert_eq!(code(&check), 2, "{}{}", out(&check), err(&check));
    assert!(
        out(&check).contains("CBK-0613") || err(&check).contains("CBK-0613"),
        "{}{}",
        out(&check),
        err(&check)
    );
    Ok(())
}

#[test]
fn summarize_with_the_cache_off_names_who_turned_it_off() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("summarize-off", "COUNT,put:out/a.txt:made", BUILD)?;
    let flag = rig.go("packages/a#build", &["--summarize", "--no-cache"], &[])?;
    assert_eq!(code(&flag), 2, "{}", err(&flag));
    rig.config("[cache]\nenabled = false\n")?;
    let machine = rig.go("packages/a#build", &["--summarize"], &[])?;
    assert_eq!(code(&machine), 2, "{}", err(&machine));
    assert!(err(&machine).contains("config.toml"), "{}", err(&machine));
    assert_eq!(rig.runs(), 0);
    Ok(())
}

#[test]
fn the_configuration_turns_the_cache_on_and_the_two_flags_together_are_a_usage_error() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("config", "COUNT,put:out/a.txt:made", BUILD)?;
    rig.config("[cache]\nenabled = true\n")?;
    let first = rig.go("packages/a#build", &[], &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    assert_eq!(err(&first).matches(ON).count(), 1);
    let second = rig.go("packages/a#build", &[], &[])?;
    assert_eq!(code(&second), 0);
    assert_eq!(rig.runs(), 1);
    assert!(out(&second).contains("  cached  "), "{}", out(&second));

    let both = rig.go("packages/a#build", &["--cache", "--no-cache"], &[])?;
    assert_eq!(code(&both), 2, "{}{}", out(&both), err(&both));
    assert_eq!(rig.runs(), 1);

    // A file the reader does not understand is CBK-0537, with the cache as without it.
    rig.config("[cache]\nenabled = maybe\n")?;
    let broken = rig.go("packages/a#build", &[], &[])?;
    assert_eq!(code(&broken), 2, "{}{}", out(&broken), err(&broken));
    assert!(err(&broken).contains("CBK-0537"), "{}", err(&broken));
    Ok(())
}

#[test]
fn a_hit_replays_the_lines_of_the_run_that_stored_them() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new(
        "replay",
        "COUNT,out:hello world,err:to stderr,control,partial:no end of line",
        BUILD,
    )?;
    let first = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    let second = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(rig.runs(), 1);
    for (run, label) in [(&first, "stored"), (&second, "replayed")] {
        assert_eq!(
            lines_with(&out(run), "packages/a#build |"),
            expected("replay.stdout.txt")?,
            "{label}"
        );
        assert_eq!(
            lines_with(&err(run), "packages/a#build |"),
            expected("replay.stderr.txt")?,
            "{label}"
        );
    }
    Ok(())
}

#[test]
fn a_hit_takes_no_slot_of_its_class() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new(
        "class",
        "COUNT,put:out/a.txt:made",
        &format!("{BUILD}resources = {{ class = \"heavy\" }}\n"),
    )?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    assert_eq!(rig.runs(), 1);
    // Another process holds the only slot of the class, as another run would.
    let class = codebase_broker::ClassName::new("heavy").map_err(|e| e.to_string())?;
    let holder = codebase_broker::Holder {
        pid: std::process::id(),
        worktree: "tester".to_owned(),
        task: "test-holder".to_owned(),
        started: 0,
    };
    let held = match codebase_broker::try_take(&rig.repo.home, &class, 1, &holder)? {
        codebase_broker::Taken::Held(slot) => slot,
        codebase_broker::Taken::Busy(_) => return Err("the slot is not free".into()),
    };
    let second = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
    assert!(
        !err(&second).contains("waiting for slot"),
        "{}",
        err(&second)
    );
    assert!(out(&second).contains("  cached  "), "{}", out(&second));
    assert_eq!(rig.runs(), 1);
    drop(held);
    Ok(())
}

#[test]
fn a_workflow_whose_tasks_all_hit_says_success_cached() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::with(
        "workflow",
        &[
            ("build", "COUNT,put:out/a.txt:made", BUILD),
            ("test", "COUNT", "inputs = [\"src/**\"]\n"),
        ],
        "\n[workflows.ci]\nsteps = [\n  { id = \"build\", targets = [\"build\"] },\n  { id = \"test\", targets = [\"test\"], needs = [\"build\"] },\n]\n",
    )?;
    let report = rig.repo.root.join("report.md");
    let report = report.to_string_lossy().into_owned();
    let first = rig.go("ci", &["--cache", "--plain", "--report-md", &report], &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    assert_eq!(rig.runs(), 4);
    assert!(!out(&first).contains("(cached)"), "{}", out(&first));
    let second = rig.go("ci", &["--cache", "--plain", "--report-md", &report], &[])?;
    assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
    assert_eq!(rig.runs(), 4);
    assert!(
        out(&second).contains("successful in") && out(&second).contains("(cached)"),
        "{}{}",
        out(&second),
        err(&second)
    );
    let markdown = fs::read_to_string(&report)?;
    assert!(markdown.contains("success (cached)"), "{markdown}");
    let document = rig.document()?;
    let steps = document["steps"].as_array().ok_or("no steps")?;
    assert!(
        steps.iter().all(|s| s["conclusion"] == "success"),
        "{steps:?}"
    );
    assert!(
        steps
            .iter()
            .all(|s| s["title"].as_str().is_some_and(|t| t.contains("(cached)"))),
        "{steps:?}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------- J3

/// What a tree holds: each path with its kind, its bytes or link target, and its executable
/// bit.
fn snapshot(dir: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    fn walk(root: &Path, dir: &Path, into: &mut Vec<String>) -> Test {
        let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            let name = path
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/");
            let meta = fs::symlink_metadata(&path)?;
            if meta.file_type().is_symlink() {
                into.push(format!(
                    "link {name} -> {}",
                    fs::read_link(&path)?.display()
                ));
            } else if meta.is_dir() {
                into.push(format!("dir {name}"));
                walk(root, &path, into)?;
            } else {
                #[cfg(unix)]
                let exec = {
                    use std::os::unix::fs::PermissionsExt;
                    meta.permissions().mode() & 0o111 != 0
                };
                #[cfg(not(unix))]
                let exec = false;
                into.push(format!(
                    "file {name} exec={exec} {:?}",
                    fs::read_to_string(&path)?.replace("\r\n", "\n")
                ));
            }
        }
        Ok(())
    }
    let mut into = Vec::new();
    walk(dir, dir, &mut into)?;
    Ok(into)
}

#[cfg(unix)]
const MAKES: &str = "COUNT,put:out/a.txt:alpha,putx:out/bin/tool:#!tool,link:out/link:a.txt,dir:out/empty,put:out/deep/er/b.txt:beta";
#[cfg(not(unix))]
const MAKES: &str =
    "COUNT,put:out/a.txt:alpha,put:out/bin/tool:#!tool,dir:out/empty,put:out/deep/er/b.txt:beta";

#[test]
fn the_tree_after_a_hit_equals_the_tree_after_a_real_run() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("tree", MAKES, BUILD)?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    let real = snapshot(&rig.out_dir())?;
    assert!(real.len() >= 6, "{real:?}");
    #[cfg(unix)]
    {
        assert!(
            real.iter()
                .any(|l| l.starts_with("file bin/tool exec=true"))
        );
        assert!(real.iter().any(|l| l == "link link -> a.txt"));
    }

    // The whole directory gone, then a stale file and a changed one beside what is recorded.
    fs::remove_dir_all(rig.out_dir())?;
    let hit = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&hit), 0, "{}{}", out(&hit), err(&hit));
    assert_eq!(rig.runs(), 1);
    assert_eq!(snapshot(&rig.out_dir())?, real);

    // A file that matches the outputs and is not recorded is removed; a changed one is put back.
    fs::write(rig.out_dir().join("stale.txt"), "stale\n")?;
    fs::create_dir_all(rig.out_dir().join("old/dir"))?;
    fs::write(rig.out_dir().join("old/dir/x"), "x")?;
    fs::write(rig.out_dir().join("a.txt"), "changed\n")?;
    let again = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&again), 0, "{}{}", out(&again), err(&again));
    assert_eq!(rig.runs(), 1);
    assert_eq!(snapshot(&rig.out_dir())?, real);

    // What does not match the outputs stays: the input, and a file beside `out`.
    fs::write(rig.repo.dir.join("packages/a/keep.txt"), "keep\n")?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    assert_eq!(
        fs::read_to_string(rig.repo.dir.join("packages/a/keep.txt"))?,
        "keep\n"
    );
    assert_eq!(
        fs::read_to_string(rig.repo.dir.join("packages/a/src/in.txt"))?.trim(),
        "1"
    );
    Ok(())
}

/// A stored record of the store, read through the store, with its key.
fn first_record(
    home: &Path,
) -> Result<
    (
        codebase_cache::key::Sum,
        codebase_cache::record::ActionResult,
    ),
    Box<dyn Error>,
> {
    let store = codebase_cache::store::Store::new(home, codebase_cache::store::Options::default())
        .map_err(|p| p.to_string())?;
    for two in fs::read_dir(home.join("cache/ac/sha256"))? {
        if let Some(record) = fs::read_dir(two?.path())?.next() {
            let name = record?.file_name().to_string_lossy().into_owned();
            let key = codebase_cache::key::Sum::from_hex(&name)
                .ok_or("a record that is not named by a key")?;
            return match store.find(&key) {
                codebase_cache::store::Found::Hit(result) => Ok((key, *result)),
                codebase_cache::store::Found::Miss => Err("the record is a miss".into()),
                codebase_cache::store::Found::Bad(why) => {
                    Err(format!("the record is not usable: {why:?}").into())
                }
            };
        }
    }
    Err("no record".into())
}

fn rewrite(
    home: &Path,
    key: &codebase_cache::key::Sum,
    result: &codebase_cache::record::ActionResult,
) -> Test {
    let store = codebase_cache::store::Store::new(home, codebase_cache::store::Options::default())
        .map_err(|p| p.to_string())?;
    // Every blob a record names exists before it is written: the files named here hold `x`.
    store.put_bytes(b"x").map_err(|p| p.to_string())?;
    store.put_record(key, result).map_err(|p| p.to_string())?;
    Ok(())
}

/// Makes a record, then replaces it with `change` applied, and runs the task again: the
/// record is refused, the task runs (the counter moves) and the sentinels are as they were.
fn refused(
    label: &str,
    sentinels: &[(&str, &str)],
    change: impl Fn(&mut codebase_cache::record::ActionResult),
    task: &str,
) -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new(label, "COUNT,put:out/a.txt:alpha", task)?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    assert_eq!(rig.runs(), 1);
    for (path, text) in sentinels {
        rig.repo.write(path, text)?;
    }
    let (key, mut result) = first_record(&rig.repo.home)?;
    change(&mut result);
    rewrite(&rig.repo.home, &key, &result)?;
    let output = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    assert_eq!(
        rig.runs(),
        2,
        "the refused record was used: {}",
        err(&output)
    );
    assert!(err(&output).contains("CBK-0607"), "{}", err(&output));
    assert_eq!(
        rig.cache_of("packages/a#build")?.get("status"),
        Some(&Value::from("miss"))
    );
    for (path, text) in sentinels {
        assert_eq!(
            fs::read_to_string(rig.repo.dir.join(path))?,
            *text,
            "{path} changed"
        );
    }
    Ok(())
}

fn file_named(path: &str) -> codebase_cache::record::OutputFile {
    codebase_cache::record::OutputFile {
        path: path.to_owned(),
        digest: Some(codebase_cache::record::Digest::of(b"x")),
        ..codebase_cache::record::OutputFile::default()
    }
}

#[test]
fn a_record_that_names_a_path_outside_the_outputs_is_refused() -> Test {
    // Each of these is a path a hostile or damaged record could name.
    for (label, path) in [
        ("dotdot", "packages/a/out/../../b/sentinel.txt"),
        ("up", "../sentinel.txt"),
        ("absolute", "/tmp/cbk-sentinel-absolute"),
        ("other-project", "packages/b/sentinel.txt"),
        ("not-output", "packages/a/src/in.txt"),
        ("backslash", "packages/a/out\\x"),
        ("empty", ""),
    ] {
        refused(
            &format!("path-{label}"),
            &[
                ("packages/b/sentinel.txt", "sentinel\n"),
                ("sentinel.txt", "sentinel\n"),
            ],
            |result| {
                // The blob exists in the store: only the path is wrong.
                result.output_files.push(file_named(path));
            },
            BUILD,
        )?;
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_link_that_leaves_the_project_is_refused_and_the_task_runs() -> Test {
    refused(
        "link-out",
        &[("packages/b/sentinel.txt", "sentinel\n")],
        |result| {
            result
                .output_symlinks
                .push(codebase_cache::record::OutputSymlink {
                    path: "packages/a/out/escape".to_owned(),
                    target: "../../b/sentinel.txt".to_owned(),
                    node_properties: None,
                });
        },
        BUILD,
    )?;
    refused(
        "link-abs",
        &[("packages/b/sentinel.txt", "sentinel\n")],
        |result| {
            result
                .output_symlinks
                .push(codebase_cache::record::OutputSymlink {
                    path: "packages/a/out/escape".to_owned(),
                    target: "/etc".to_owned(),
                    node_properties: None,
                });
        },
        BUILD,
    )
}

#[cfg(unix)]
#[test]
fn a_file_is_never_written_through_a_link() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // The outputs are `out/sub/**`; `out` is a link to a directory of another project, so
    // that `out/sub/a.txt` would be written into it. The link is not covered by the outputs
    // and is not removed: the restore refuses.
    let rig = Rig::new(
        "through",
        "COUNT,put:out/sub/a.txt:alpha",
        "inputs = [\"src/**\"]\noutputs = [\"out/sub/**\"]\n",
    )?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    // The record also names a file the task did not make: it must not appear through the link.
    let (key, mut result) = first_record(&rig.repo.home)?;
    result
        .output_files
        .push(file_named("packages/a/out/sub/zzz.txt"));
    rewrite(&rig.repo.home, &key, &result)?;
    let elsewhere = rig.repo.dir.join("packages/b/elsewhere");
    fs::create_dir_all(&elsewhere)?;
    fs::write(elsewhere.join("sentinel.txt"), "sentinel\n")?;
    fs::remove_dir_all(rig.out_dir())?;
    std::os::unix::fs::symlink("../b/elsewhere", rig.out_dir())?;
    let output = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    assert_eq!(rig.runs(), 2, "{}", err(&output));
    assert!(err(&output).contains("CBK-0607"), "{}", err(&output));
    assert_eq!(
        fs::read_to_string(elsewhere.join("sentinel.txt"))?,
        "sentinel\n"
    );
    assert!(
        !elsewhere.join("sub/zzz.txt").exists(),
        "a file was written through the link"
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_link_inside_the_outputs_is_removed_not_followed() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("inside", "COUNT,put:out/a.txt:alpha", BUILD)?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    // A directory beside the project, with a file in it, and a link to it inside the outputs.
    let outside = rig.repo.dir.join("packages/b/data");
    fs::create_dir_all(&outside)?;
    fs::write(outside.join("keep.txt"), "keep\n")?;
    std::os::unix::fs::symlink("../../b/data", rig.out_dir().join("stale-link"))?;
    let output = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    assert_eq!(rig.runs(), 1, "{}", err(&output));
    assert!(fs::symlink_metadata(rig.out_dir().join("stale-link")).is_err());
    assert_eq!(fs::read_to_string(outside.join("keep.txt"))?, "keep\n");
    Ok(())
}

// ---------------------------------------------------------------------------------------- J4

/// A run that must store nothing and must not be a hit the next time.
fn never_stored(
    rig: &Rig,
    target: &str,
    args: &[&str],
    env: &[(&str, &str)],
    id: &str,
    status: &str,
    reason: &str,
) -> Test {
    let first = rig.go(target, args, env)?;
    let cache = rig.cache_of(id)?;
    assert_eq!(
        cache.get("status"),
        Some(&Value::from(status)),
        "{cache}\n{}{}",
        out(&first),
        err(&first)
    );
    let said = cache
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(said.contains(reason), "`{said}` does not say `{reason}`");
    assert_eq!(rig.records(), 0, "a record was stored: {cache}");
    Ok(())
}

fn second_is_not_a_hit(rig: &Rig, target: &str, args: &[&str], id: &str, runs: usize) -> Test {
    let second = rig.go(target, args, &[])?;
    assert_ne!(
        rig.cache_of(id)?.get("status"),
        Some(&Value::from("hit")),
        "{}",
        out(&second)
    );
    assert_eq!(
        rig.runs(),
        runs,
        "{}{}\n{:?}",
        out(&second),
        err(&second),
        fs::read_to_string(&rig.counter)
    );
    Ok(())
}

const ID: &str = "packages/a#build";

#[test]
fn a_failing_task_is_never_stored() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("failing", "COUNT,put:out/a.txt:x,exit:1", BUILD)?;
    never_stored(
        &rig,
        "packages/a#build",
        &["--cache"],
        &[],
        ID,
        "miss",
        "fail",
    )?;
    second_is_not_a_hit(&rig, "packages/a#build", &["--cache"], ID, 2)
}

#[test]
fn a_flaky_task_is_never_stored() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // Fails on its first run only (a file beside the repository), passes on its retry.
    let rig = Rig::new(
        "flaky",
        "COUNT,put:out/a.txt:x,ONCE",
        &format!("{BUILD}retries = 1\n"),
    )?;
    let first = rig.go("packages/a#build", &["--cache"], &[])?;
    assert!(
        out(&first).contains("1 flaky"),
        "{}{}",
        out(&first),
        err(&first)
    );
    let cache = rig.cache_of(ID)?;
    assert_eq!(cache["status"], "miss", "{cache}");
    assert!(
        cache["reason"]
            .as_str()
            .is_some_and(|r| r.contains("flaky")),
        "{cache}"
    );
    assert_eq!(rig.records(), 0);
    let second = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_ne!(rig.cache_of(ID)?["status"], "hit", "{}", out(&second));
    assert_eq!(rig.runs(), 3, "two attempts, then one");
    Ok(())
}

#[cfg(unix)]
#[test]
fn an_interrupted_task_is_never_stored() -> Test {
    use run_fixture::Guard;
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("interrupted", "COUNT,put:out/a.txt:x,STARTED,GO", BUILD)?;
    let started = rig.repo.root.join("started");
    let go = rig.repo.root.join("go");
    let json = rig.json.to_string_lossy().into_owned();
    let mut guard = Guard::new(Vec::new());
    guard.spawn(&mut rig.repo.command(
        &[
            "run",
            "packages/a#build",
            "--jobs",
            "1",
            "--cache",
            "--json",
            &json,
            "--kill-grace",
            "1s",
        ],
        &[],
    ))?;
    run_fixture::pid_in(&started, std::time::Duration::from_secs(60))
        .ok_or("the task did not start")?;
    let pid = guard.pid().ok_or("no pid")?;
    if let Some(pid) = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
    {
        rustix::process::kill_process(pid, rustix::process::Signal::INT)?;
    }
    let output = guard.finish(std::time::Duration::from_secs(60))?;
    assert_eq!(code(&output), 130, "{}{}", out(&output), err(&output));
    let cache = rig.cache_of(ID)?;
    assert_eq!(cache["status"], "miss", "{cache}");
    assert!(
        cache["reason"]
            .as_str()
            .is_some_and(|r| r.contains("interrupt")),
        "{cache}"
    );
    assert_eq!(rig.records(), 0);
    // Let the task end this time: the next run is no hit.
    fs::write(&go, "")?;
    let second = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_ne!(rig.cache_of(ID)?["status"], "hit", "{}", out(&second));
    assert_eq!(rig.runs(), 2);
    Ok(())
}

#[test]
fn a_task_that_changes_its_own_input_is_never_stored() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("c7", "COUNT,put:out/a.txt:x,bump:src/in.txt", BUILD)?;
    never_stored(
        &rig,
        "packages/a#build",
        &["--cache"],
        &[],
        ID,
        "miss",
        "input",
    )?;
    // The input is different now (the task changed it): the key is another one, and the task
    // changes it again, so it never is a hit.
    second_is_not_a_hit(&rig, "packages/a#build", &["--cache"], ID, 2)
}

#[test]
fn tasks_whose_outputs_overlap_are_never_stored() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::with(
        "overlap",
        &[
            ("build", "COUNT,put:out/a.txt:x", BUILD),
            (
                "pack",
                "COUNT,put:out/b.txt:y",
                "inputs = [\"src/**\"]\noutputs = [\"out/*.txt\"]\n",
            ),
        ],
        "",
    )?;
    let first = rig.go("packages/a#build packages/a#pack", &["--cache"], &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    for id in ["packages/a#build", "packages/a#pack"] {
        let cache = rig.cache_of(id)?;
        assert_eq!(cache["status"], "uncacheable", "{id}: {cache}");
        assert!(
            cache["reason"]
                .as_str()
                .is_some_and(|r| r.contains("overlap")),
            "{id}: {cache}"
        );
    }
    assert_eq!(rig.records(), 0);
    Ok(())
}

#[test]
fn a_task_with_no_key_is_never_stored() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new(
        "keyless",
        "COUNT,put:out/a.txt:x",
        "outputs = [\"out/**\"]\n",
    )?;
    never_stored(
        &rig,
        "packages/a#build",
        &["--cache"],
        &[],
        ID,
        "uncacheable",
        "input",
    )?;
    second_is_not_a_hit(&rig, "packages/a#build", &["--cache"], ID, 2)
}

#[test]
fn a_task_with_cache_false_is_never_stored() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new(
        "nocache",
        "COUNT,put:out/a.txt:x",
        &format!("{BUILD}cache = false\n"),
    )?;
    never_stored(
        &rig,
        "packages/a#build",
        &["--cache"],
        &[],
        ID,
        "uncacheable",
        "cache = false",
    )?;
    second_is_not_a_hit(&rig, "packages/a#build", &["--cache"], ID, 2)
}

#[test]
fn the_check_step_is_never_stored() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::with(
        "check",
        &[("build", "COUNT", BUILD)],
        "\n[workflows.verify]\nsteps = [\"codebase:check\"]\n",
    )?;
    never_stored(
        &rig,
        "verify",
        &["--cache"],
        &[],
        "codebase:check",
        "uncacheable",
        "built-in",
    )?;
    let second = rig.go("verify", &["--cache"], &[])?;
    assert_eq!(rig.cache_of("codebase:check")?["status"], "uncacheable");
    assert!(!out(&second).contains("  cached  "), "{}", out(&second));
    Ok(())
}

#[test]
fn observe_turns_the_cache_off_for_the_run() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("observe", "COUNT,put:out/a.txt:x", BUILD)?;
    let first = rig.go("packages/a#build", &["--cache", "--observe"], &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    assert!(
        err(&first).contains(
            "codebase: --observe runs every task for real: the task cache is not read or written\n"
        ),
        "{}",
        err(&first)
    );
    let cache = rig.cache_of(ID)?;
    assert_eq!(cache["status"], "off", "{cache}");
    assert!(
        cache["reason"]
            .as_str()
            .is_some_and(|r| r.contains("--observe")),
        "{cache}"
    );
    assert_eq!(rig.records(), 0);
    assert!(!rig.repo.home.join("cache/cas").exists());
    second_is_not_a_hit(&rig, "packages/a#build", &["--cache", "--observe"], ID, 2)
}

#[test]
fn outputs_over_the_bound_are_never_stored() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("bound", "COUNT,put:out/a.txt:x,put:out/b.txt:y", BUILD)?;
    let env = [("CODEBASE_TEST_CACHE_MAX_FILES", "1")];
    never_stored(
        &rig,
        "packages/a#build",
        &["--cache"],
        &env,
        ID,
        "miss",
        "bound",
    )?;
    let second = rig.go("packages/a#build", &["--cache"], &env)?;
    assert_ne!(rig.cache_of(ID)?["status"], "hit", "{}", out(&second));
    assert_eq!(rig.runs(), 2);
    assert!(err(&second).contains("CBK-0609"), "{}", err(&second));
    Ok(())
}

#[test]
fn a_capture_that_fails_is_never_stored_and_says_so() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("capture", "COUNT,put:out/a.txt:x", BUILD)?;
    let env = [("CODEBASE_TEST_CACHE_FAIL", "blob-renamed")];
    let first = rig.go("packages/a#build", &["--cache"], &env)?;
    assert_eq!(
        code(&first),
        0,
        "the task's state is as it was: {}{}",
        out(&first),
        err(&first)
    );
    assert!(err(&first).contains("CBK-0608"), "{}", err(&first));
    let cache = rig.cache_of(ID)?;
    assert_eq!(cache["status"], "miss", "{cache}");
    assert!(
        cache["reason"]
            .as_str()
            .is_some_and(|r| r.contains("captured")),
        "{cache}"
    );
    assert_eq!(rig.records(), 0);
    let second = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_ne!(rig.cache_of(ID)?["status"], "hit", "{}", out(&second));
    assert_eq!(rig.runs(), 2);
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Review round 1 (MIS-0055): a bad blob heals, a restore is two-phase, a miss starts clean.
// ---------------------------------------------------------------------------------------------

/// The path of the blob a record names for `path`.
fn blob_of(home: &Path, path: &str) -> Result<PathBuf, Box<dyn Error>> {
    let (_, result) = first_record(home)?;
    let file = result
        .output_files
        .iter()
        .find(|file| file.path == path)
        .ok_or("the record does not name the file")?;
    let hash = file.digest.as_ref().ok_or("no digest")?.hash.clone();
    let two = hash.get(..2).ok_or("short digest")?;
    Ok(home.join("cache/cas/sha256").join(two).join(hash))
}

/// Flips a byte of a file, keeping its size.
fn flip(path: &Path) -> Test {
    let mut permissions = fs::metadata(path)?.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        permissions.set_mode(0o644);
    }
    #[cfg(not(unix))]
    permissions.set_readonly(false);
    fs::set_permissions(path, permissions)?;
    let mut bytes = fs::read(path)?;
    let first = bytes.first_mut().ok_or("empty blob")?;
    *first ^= 0x01;
    fs::write(path, bytes)?;
    Ok(())
}

#[test]
fn a_corrupt_blob_of_the_right_size_is_removed_and_the_cache_heals() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("heal", "COUNT,put:out/res.txt:hello", BUILD)?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    flip(&blob_of(&rig.repo.home, "packages/a/out/res.txt")?)?;
    fs::remove_dir_all(rig.out_dir())?;
    let second = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
    assert!(err(&second).contains("CBK-0606"), "{}", err(&second));
    assert_eq!(rig.runs(), 2);
    // The next run finds the blob as it should be: a hit, with no warning.
    fs::remove_dir_all(rig.out_dir())?;
    let third = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&third), 0, "{}{}", out(&third), err(&third));
    assert!(!err(&third).contains("CBK-06"), "{}", err(&third));
    assert_eq!(
        rig.runs(),
        2,
        "the third run was not a hit: {}",
        err(&third)
    );
    assert_eq!(
        fs::read_to_string(rig.out_dir().join("res.txt"))?,
        "hello\n"
    );
    Ok(())
}

#[test]
fn a_corrupt_file_blob_is_never_left_in_the_tree_nor_recorded_as_valid() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // A build tool that leaves an output alone when it thinks it is up to date: after `skip`
    // exists the task writes nothing.
    let rig = Rig::new("skips", "COUNT,put-unless:SKIP:out/res.txt:hello", BUILD)?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    flip(&blob_of(&rig.repo.home, "packages/a/out/res.txt")?)?;
    fs::write(rig.repo.root.join("skip"), "")?;
    fs::remove_dir_all(rig.out_dir())?;
    let second = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
    assert!(err(&second).contains("CBK-0606"), "{}", err(&second));
    assert_eq!(rig.runs(), 2);
    assert!(
        !rig.out_dir().join("res.txt").exists(),
        "the bytes of a blob that failed are in the tree"
    );
    // Nothing that the task did not write is in what it stored.
    let (_, result) = first_record(&rig.repo.home)?;
    assert!(result.output_files.is_empty(), "{:?}", result.output_files);
    Ok(())
}

#[test]
fn a_stale_file_before_the_first_run_is_neither_recorded_nor_restored() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("stale", "COUNT,put:out/res.txt:hello", BUILD)?;
    rig.repo
        .write("packages/a/out/old.txt", "left from an older build\n")?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    // A real run in a clean tree makes `res.txt` only.
    assert!(!rig.out_dir().join("old.txt").exists());
    let (_, result) = first_record(&rig.repo.home)?;
    let paths: Vec<&str> = result
        .output_files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(paths, ["packages/a/out/res.txt"]);
    fs::remove_dir_all(rig.out_dir())?;
    let hit = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&hit), 0, "{}{}", out(&hit), err(&hit));
    assert_eq!(rig.runs(), 1);
    let names: Vec<String> = fs::read_dir(rig.out_dir())?
        .map(|entry| entry.map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect::<Result<_, _>>()?;
    assert_eq!(names, ["res.txt"]);
    Ok(())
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

#[test]
fn outputs_that_cover_a_tracked_file_an_input_or_the_project_are_never_cached() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // (label, outputs, a tracked file, a word of the reason, a file that must survive)
    let cases = [
        (
            "tracked",
            "outputs = [\"out/**\"]",
            Some("packages/a/out/kept.txt"),
            "tracked",
            "packages/a/out/kept.txt",
        ),
        (
            "input",
            "outputs = [\"src/**\"]",
            None,
            "input",
            "packages/a/src/in.txt",
        ),
        (
            "project",
            "outputs = [\"**\"]",
            None,
            "literal directory",
            "packages/a/src/in.txt",
        ),
        (
            "root",
            "outputs = [\"/**\"]",
            None,
            "literal directory",
            "packages/b/package.json",
        ),
    ];
    for (label, outputs, tracked, word, survivor) in cases {
        let rig = Rig::new(
            label,
            "COUNT,put:out/res.txt:hello",
            &format!("inputs = [\"src/**\"]\n{outputs}\n"),
        )?;
        if let Some(path) = tracked {
            rig.repo.write(path, "tracked\n")?;
            commit_all(&rig.repo.dir)?;
        }
        let first = rig.go("packages/a#build", &["--cache"], &[])?;
        assert_eq!(code(&first), 0, "{label}: {}{}", out(&first), err(&first));
        let cache = rig.cache_of("packages/a#build")?;
        assert_eq!(
            cache.get("status"),
            Some(&Value::from("uncacheable")),
            "{label}: {cache}"
        );
        let said = cache.get("reason").and_then(Value::as_str).unwrap_or("");
        assert!(
            said.contains(word),
            "{label}: `{said}` does not say `{word}`"
        );
        assert_eq!(rig.records(), 0, "{label}: a record was stored");
        assert!(
            rig.repo.dir.join(survivor).exists(),
            "{label}: `{survivor}` was deleted"
        );
        // Nothing is restored either: the second run runs the task.
        let second = rig.go("packages/a#build", &["--cache"], &[])?;
        assert_eq!(code(&second), 0);
        assert_eq!(rig.runs(), 2, "{label}");
    }
    Ok(())
}

/// A run of the build under `umask`, through `sh`.
#[cfg(unix)]
fn run_with_umask(rig: &Rig, umask: &str) -> Result<std::process::Output, Box<dyn Error>> {
    let json = rig.json.to_string_lossy().into_owned();
    let inner = rig.repo.command(
        &[
            "run",
            "packages/a#build",
            "--jobs",
            "1",
            "--json",
            &json,
            "--cache",
        ],
        &[],
    );
    let mut command = std::process::Command::new("sh");
    command
        .arg("-c")
        .arg(format!("umask {umask}; exec \"$@\""))
        .arg("sh")
        .arg(inner.get_program())
        .args(inner.get_args());
    if let Some(dir) = inner.get_current_dir() {
        command.current_dir(dir);
    }
    for (key, value) in inner.get_envs() {
        match value {
            Some(value) => command.env(key, value),
            None => command.env_remove(key),
        };
    }
    Ok(command.output()?)
}

#[cfg(unix)]
#[test]
fn a_restore_keeps_the_umask_and_the_store_is_private() -> Test {
    use std::os::unix::fs::PermissionsExt;

    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let mode = |path: &Path| -> Result<u32, Box<dyn Error>> {
        Ok(fs::metadata(path)?.permissions().mode() & 0o7777)
    };
    for (umask, plain, executable) in [("077", 0o600, 0o700), ("022", 0o644, 0o755)] {
        let rig = Rig::new(
            &format!("umask{umask}"),
            "COUNT,put:out/a.txt:alpha,putx:out/run.sh:run",
            BUILD,
        )?;
        let first = run_with_umask(&rig, umask)?;
        assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
        fs::remove_dir_all(rig.out_dir())?;
        let second = run_with_umask(&rig, umask)?;
        assert_eq!(code(&second), 0, "{}{}", out(&second), err(&second));
        assert_eq!(rig.runs(), 1, "{}", err(&second));
        assert_eq!(mode(&rig.out_dir().join("a.txt"))?, plain, "umask {umask}");
        assert_eq!(
            mode(&rig.out_dir().join("run.sh"))?,
            executable,
            "umask {umask}"
        );
        // The store is the owner's whatever the umask: directories 0700, blobs 0400.
        let cache = rig.repo.home.join("cache");
        assert_eq!(mode(&cache)?, 0o700);
        assert_eq!(mode(&cache.join("cas"))?, 0o700);
        let blob = blob_of(&rig.repo.home, "packages/a/out/a.txt")?;
        assert_eq!(mode(&blob)?, 0o400);
        assert_eq!(mode(blob.parent().ok_or("no parent")?)?, 0o700);
    }
    Ok(())
}

/// What a replay keeps is said where a reader looks: each stream is byte for byte, the order
/// between the two is not kept (the record holds each log whole).
#[test]
fn the_documents_say_what_a_replay_and_a_hit_do_not_keep() -> Test {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    for name in ["cache.md", "run.md"] {
        let text = fs::read_to_string(docs.join(name))?;
        assert!(
            text.contains("interleaving of standard output and standard error is not kept"),
            "docs/{name} does not say the interleaving is not kept"
        );
    }
    let cache = fs::read_to_string(docs.join("cache.md"))?;
    for needed in [
        "printed secret",
        "0700",
        "0400",
        "clean tree",
        "has glob characters in its name",
        "A wildcard in a later component deletes too",
        "tracked file",
    ] {
        assert!(cache.contains(needed), "docs/cache.md lacks `{needed}`");
    }
    let run = fs::read_to_string(docs.join("run.md"))?;
    assert!(
        run.contains("`ok` with 0 attempts"),
        "docs/run.md does not say a hit is `ok` with 0 attempts"
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Review round 2 (MIS-0055): what the cache may delete is what the task owns.
// ---------------------------------------------------------------------------------------------

/// Every file under `.git` but the index (which git itself refreshes), with its bytes.
type Snapshot = Vec<(String, Vec<u8>)>;

fn git_snapshot(dir: &Path) -> Result<Snapshot, Box<dyn Error>> {
    fn walk(root: &Path, dir: &Path, into: &mut Snapshot) -> Test {
        let mut entries = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            let name = path.strip_prefix(root)?.to_string_lossy().into_owned();
            if entry.file_type()?.is_dir() {
                walk(root, &path, into)?;
            } else if name != "index" {
                into.push((name, fs::read(&path)?));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files)?;
    Ok(files)
}

fn git_in(dir: &Path, args: &[&str]) -> Test {
    let status = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?
        .status;
    assert!(status.success(), "git {args:?}");
    Ok(())
}

/// Ignored files, and a nested repository with an uncommitted edit, in the project `a`.
fn plant(rig: &Rig) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    rig.repo.write(
        ".gitignore",
        "node_modules/\n.env.js\nnotes.txt\n.env\nvendor/\nsecret.js\nignored.js\n",
    )?;
    commit_all(&rig.repo.dir)?;
    let a = rig.repo.dir.join("packages/a");
    let vendor = a.join("vendor/dep");
    fs::create_dir_all(&vendor)?;
    git_in(&vendor, &["init", "-q"])?;
    fs::write(vendor.join("index.js"), "committed\n")?;
    git_in(&vendor, &["add", "-A"])?;
    git_in(
        &vendor,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "x",
        ],
    )?;
    fs::write(vendor.join("index.js"), "uncommitted work\n")?;
    let files = [
        "node_modules/dep/index.js",
        ".env.js",
        "notes.txt",
        ".env",
        "vendor/dep/index.js",
    ];
    let mut paths = Vec::new();
    // Other places of the repository an ignored file lives in.
    for file in [
        "packages/a/ignored.js",
        "packages/b/secret.js",
        "node_modules/y/f.js",
    ] {
        let path = rig.repo.dir.join(file);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, "mine\n")?;
        paths.push(path);
    }
    for file in files {
        let path = a.join(file);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        if !path.exists() {
            fs::write(&path, "mine\n")?;
        }
        paths.push(path);
    }
    Ok(paths)
}

#[test]
fn outputs_inside_git_are_never_cached_and_git_is_never_touched() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    for (label, outputs) in [
        ("g1", "/.git/**"),
        ("g2", "/.git/hooks/*"),
        ("g3", "/.git/config"),
        ("g4", "/packages/a/.git/**"),
        ("g5", ".git/**"),
    ] {
        let rig = Rig::new(
            label,
            "COUNT,put:out/res.txt:hello",
            &format!("inputs = [\"src/**\"]\noutputs = [\"{outputs}\"]\n"),
        )?;
        let head = rig.repo.dir.join(".git/HEAD");
        let config = rig.repo.dir.join(".git/config");
        let hooks = rig.repo.dir.join(".git/hooks");
        for _ in 0..2 {
            let run = rig.go("packages/a#build", &["--cache"], &[])?;
            assert_eq!(code(&run), 0, "{label}: {}{}", out(&run), err(&run));
            let cache = rig.cache_of("packages/a#build")?;
            assert_eq!(
                cache.get("status"),
                Some(&Value::from("uncacheable")),
                "{label}: {cache}"
            );
            assert!(
                head.exists() && config.exists() && hooks.exists(),
                "{label}: .git was touched"
            );
        }
        assert_eq!(rig.records(), 0, "{label}");
        assert_eq!(rig.runs(), 2, "{label}");
    }
    Ok(())
}

#[test]
fn outputs_that_start_with_a_wildcard_are_never_cached_and_delete_nothing() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    for (index, outputs) in [
        "**/*.js",
        "*.txt",
        ".*",
        "**/node_modules/**",
        "*",
        "**/.env",
        // The same patterns, spelled so that the first component is literal until `..` or `.`
        // is resolved: the guard judges what is walked, not what was typed.
        "dist/../*.txt",
        "./dist/../*.txt",
        "dist/./../*.txt",
        ".//*.txt",
        "dist/../**/*.js",
        "dist/../../../**/*.js",
        "dist/../../../**/node_modules/**",
        "dist/../../../.g*/**",
        "dist/../../../*",
    ]
    .iter()
    .enumerate()
    {
        let rig = Rig::new(
            &format!("wild{index}"),
            "COUNT,put:out/res.txt:hello",
            &format!("inputs = [\"src/**\"]\noutputs = [\"{outputs}\"]\n"),
        )?;
        let mine = plant(&rig)?;
        let git_before = git_snapshot(&rig.repo.dir.join(".git"))?;
        for _ in 0..2 {
            let run = rig.go("packages/a#build", &["--cache"], &[])?;
            assert_eq!(code(&run), 0, "{outputs}: {}{}", out(&run), err(&run));
            let cache = rig.cache_of("packages/a#build")?;
            assert_eq!(
                cache.get("status"),
                Some(&Value::from("uncacheable")),
                "{outputs}: {cache}"
            );
            let said = cache.get("reason").and_then(Value::as_str).unwrap_or("");
            assert_eq!(
                said,
                format!("outputs must start with a literal directory: `{outputs}`"),
                "{outputs}"
            );
            for path in &mine {
                assert!(path.exists(), "{outputs}: {} was deleted", path.display());
            }
            assert_eq!(
                git_snapshot(&rig.repo.dir.join(".git"))?,
                git_before,
                "{outputs}: .git changed"
            );
        }
        for path in &mine {
            assert!(path.exists(), "{outputs}: {} was deleted", path.display());
        }
        assert_eq!(
            fs::read_to_string(rig.repo.dir.join("packages/a/vendor/dep/index.js"))?,
            "uncommitted work\n"
        );
        assert_eq!(rig.records(), 0, "{outputs}");
    }
    Ok(())
}

#[test]
fn a_literal_directory_still_works_and_a_nested_repository_inside_it_is_left_alone() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new(
        "dist",
        "COUNT,put:dist/res.txt:hello",
        "inputs = [\"src/**\"]\noutputs = [\"dist/**\"]\n",
    )?;
    let nested = rig.repo.dir.join("packages/a/dist/vendored");
    fs::create_dir_all(&nested)?;
    git_in(&nested, &["init", "-q"])?;
    fs::write(nested.join("work.txt"), "uncommitted work\n")?;
    let dist = rig.repo.dir.join("packages/a/dist");
    let first = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    assert_eq!(
        rig.cache_of("packages/a#build")?.get("status"),
        Some(&Value::from("miss"))
    );
    assert_eq!(rig.records(), 1);
    let (_, result) = first_record(&rig.repo.home)?;
    let paths: Vec<&str> = result
        .output_files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(paths, ["packages/a/dist/res.txt"], "{result:?}");
    assert!(nested.join("work.txt").exists() && nested.join(".git").exists());
    fs::remove_file(dist.join("res.txt"))?;
    let hit = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&hit), 0, "{}{}", out(&hit), err(&hit));
    assert_eq!(rig.runs(), 1, "{}", err(&hit));
    assert_eq!(
        fs::read_to_string(nested.join("work.txt"))?,
        "uncommitted work\n"
    );
    assert!(dist.join("res.txt").exists());
    Ok(())
}

#[test]
fn a_failed_task_leaves_what_it_wrote_after_the_clean_start() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // Pinned: a cached task runs from a clean tree, so a failure leaves its partial output and
    // not the previous build (docs/cache.md, the limits).
    let rig = Rig::new(
        "failed",
        "COUNT,put:out/p.txt:partial,ONCE,put:out/res.txt:hello",
        BUILD,
    )?;
    rig.repo
        .write("packages/a/out/old.txt", "the previous build\n")?;
    let first = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&first), 1, "{}{}", out(&first), err(&first));
    assert!(!rig.out_dir().join("old.txt").exists());
    assert!(rig.out_dir().join("p.txt").exists());
    assert_eq!(rig.records(), 0);
    Ok(())
}

#[test]
fn outputs_inside_the_store_are_never_cached_and_the_store_survives() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new(
        "instore",
        "COUNT,put:out/res.txt:hello",
        "inputs = [\"src/**\"]\noutputs = [\"/.home/**\"]\n",
    )?;
    let home = rig.repo.dir.join(".home");
    let home_text = home.to_string_lossy().into_owned();
    for _ in 0..2 {
        let run = rig.go(
            "packages/a#build",
            &["--cache"],
            &[("CODEBASE_HOME", &home_text)],
        )?;
        assert_eq!(code(&run), 0, "{}{}", out(&run), err(&run));
        let cache = rig.cache_of("packages/a#build")?;
        assert_eq!(
            cache.get("status"),
            Some(&Value::from("uncacheable")),
            "{cache}"
        );
        let said = cache.get("reason").and_then(Value::as_str).unwrap_or("");
        assert!(said.contains("store"), "`{said}`");
        assert!(home.join("cache/.locks").exists(), "the store was deleted");
    }
    Ok(())
}

#[test]
fn a_write_that_fails_in_the_tree_keeps_the_good_record_and_blob() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("enospc", "COUNT,put:out/res.txt:hello", BUILD)?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    let blob = blob_of(&rig.repo.home, "packages/a/out/res.txt")?;
    let before = fs::read(&blob)?;
    fs::remove_dir_all(rig.out_dir())?;
    let full = rig.go(
        "packages/a#build",
        &["--cache"],
        &[("CODEBASE_TEST_RESTORE_FAIL", "write")],
    )?;
    assert_eq!(code(&full), 0, "{}{}", out(&full), err(&full));
    assert!(!err(&full).contains("CBK-0606"), "{}", err(&full));
    assert!(err(&full).contains("CBK-0605"), "{}", err(&full));
    assert_eq!(rig.runs(), 2, "the task did not run: {}", err(&full));
    assert_eq!(fs::read(&blob)?, before, "the blob was touched");
    assert_eq!(rig.records(), 1);
    // Without the failure the next run is a hit.
    fs::remove_dir_all(rig.out_dir())?;
    let hit = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&hit), 0, "{}{}", out(&hit), err(&hit));
    assert_eq!(rig.runs(), 2, "{}", err(&hit));
    Ok(())
}

#[test]
fn a_temporary_name_left_by_a_killed_restore_is_removed_and_never_captured() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new(
        "leftover",
        "COUNT,put:out/d/f1:one",
        "inputs = [\"src/**\"]\noutputs = [\"out/d/f*\"]\n",
    )?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    let dir = rig.out_dir().join("d");
    let leftover = dir.join(".codebase-restore-9-9");
    fs::write(&leftover, "half a file")?;
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(&leftover)?
        .set_modified(old)?;
    fs::remove_file(dir.join("f1"))?;
    let hit = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&hit), 0, "{}{}", out(&hit), err(&hit));
    assert_eq!(rig.runs(), 1, "{}", err(&hit));
    assert!(!leftover.exists(), "the leftover stayed");

    // A task that makes such a name does not get it recorded.
    let rig = Rig::new(
        "leftover2",
        "COUNT,put:out/res.txt:hello,put:out/.codebase-restore-1-1:half",
        BUILD,
    )?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    let (_, result) = first_record(&rig.repo.home)?;
    let paths: Vec<&str> = result
        .output_files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(paths, ["packages/a/out/res.txt"], "{result:?}");
    Ok(())
}

#[cfg(unix)]
#[test]
fn nothing_the_cache_makes_is_open_to_others_under_a_umask_of_zero() -> Test {
    use std::os::unix::fs::PermissionsExt;

    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("umask000", "COUNT,putx:out/bin/tool:run", BUILD)?;
    assert_eq!(code(&run_with_umask(&rig, "000")?), 0);
    fs::remove_dir_all(rig.out_dir())?;
    let hit = run_with_umask(&rig, "000")?;
    assert_eq!(code(&hit), 0, "{}{}", out(&hit), err(&hit));
    assert_eq!(rig.runs(), 1, "{}", err(&hit));
    let mode = |path: &Path| -> Result<u32, Box<dyn Error>> {
        Ok(fs::metadata(path)?.permissions().mode() & 0o7777)
    };
    assert_eq!(mode(&rig.out_dir())?, 0o755);
    assert_eq!(mode(&rig.out_dir().join("bin"))?, 0o755);
    assert_eq!(mode(&rig.repo.home.join("cache/.locks/store.lock"))?, 0o600);
    Ok(())
}

#[test]
fn another_spelling_of_git_is_git_and_node_modules_under_a_build_directory_stays() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // `.GIT`, `.git ` and `.git.` name the repository's own directory on a file system that
    // ignores case, a trailing space or dot: here they are plain directories, treated as `.git`.
    for (index, name) in [".GIT", ".git ", ".git."].iter().enumerate() {
        let rig = Rig::new(
            &format!("spell{index}"),
            "COUNT,put:dist/res.txt:hello",
            "inputs = [\"src/**\"]\noutputs = [\"dist/**\"]\n",
        )?;
        // Under the build directory: skipped, not recorded, not deleted.
        let inside = rig.repo.dir.join("packages/a/dist").join(name);
        fs::create_dir_all(&inside)?;
        fs::write(inside.join("keep.txt"), "keep\n")?;
        let first = rig.go("packages/a#build", &["--cache"], &[])?;
        assert_eq!(code(&first), 0, "{name:?}: {}{}", out(&first), err(&first));
        let (_, result) = first_record(&rig.repo.home)?;
        let paths: Vec<&str> = result
            .output_files
            .iter()
            .map(|f| f.path.as_str())
            .collect();
        assert_eq!(paths, ["packages/a/dist/res.txt"], "{name:?}");
        assert!(inside.join("keep.txt").exists(), "{name:?}");
        // A pattern that starts there is uncacheable.
        let rig = Rig::new(
            &format!("spellstart{index}"),
            "COUNT,put:dist/res.txt:hello",
            &format!("inputs = [\"src/**\"]\noutputs = [\"/{name}/**\"]\n"),
        )?;
        let kept = rig.repo.dir.join(name).join("keep.txt");
        fs::create_dir_all(rig.repo.dir.join(name))?;
        fs::write(&kept, "keep\n")?;
        let run = rig.go("packages/a#build", &["--cache"], &[])?;
        assert_eq!(code(&run), 0, "{}{}", out(&run), err(&run));
        let cache = rig.cache_of("packages/a#build")?;
        assert_eq!(
            cache.get("status"),
            Some(&Value::from("uncacheable")),
            "{name:?}: {cache}"
        );
        assert!(kept.exists(), "{name:?}: deleted");
    }

    // A `node_modules` under a literal build directory is not the build's: a miss and a hit
    // leave it, and it is not recorded.
    let rig = Rig::new(
        "nodemods",
        "COUNT,put:dist/res.txt:hello",
        "inputs = [\"src/**\"]\noutputs = [\"dist/**\"]\n",
    )?;
    let modules = rig.repo.dir.join("packages/a/dist/node_modules/dep");
    fs::create_dir_all(&modules)?;
    fs::write(modules.join("index.js"), "dependency\n")?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    let (_, result) = first_record(&rig.repo.home)?;
    let paths: Vec<&str> = result
        .output_files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(paths, ["packages/a/dist/res.txt"]);
    fs::remove_file(rig.repo.dir.join("packages/a/dist/res.txt"))?;
    let hit = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&hit), 0, "{}{}", out(&hit), err(&hit));
    assert_eq!(rig.runs(), 1, "{}", err(&hit));
    assert!(
        modules.join("index.js").exists(),
        "node_modules was deleted"
    );
    Ok(())
}

#[test]
fn a_run_that_waits_for_the_store_lock_says_so() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new("lockwait", "COUNT,put:out/res.txt:hello", BUILD)?;
    assert_eq!(code(&rig.go("packages/a#build", &["--cache"], &[])?), 0);
    let lock = fs::File::options()
        .write(true)
        .open(rig.repo.home.join("cache/.locks/store.lock"))?;
    lock.lock()?;
    let json = rig.json.to_string_lossy().into_owned();
    let child = rig
        .repo
        .command(
            &[
                "run",
                "packages/a#build",
                "--jobs",
                "1",
                "--json",
                &json,
                "--cache",
            ],
            &[],
        )
        .spawn()?;
    std::thread::sleep(std::time::Duration::from_millis(3500));
    drop(lock);
    let output = child.wait_with_output()?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    assert_eq!(
        err(&output)
            .matches("codebase: waiting for the task cache store")
            .count(),
        1,
        "{}",
        err(&output)
    );
    Ok(())
}

#[test]
fn a_project_whose_name_has_glob_characters_is_never_cached_and_its_siblings_are_safe() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    for (index, name) in ["x*a", "x?a", "*", "[x]xa", "x{x,y}a"].iter().enumerate() {
        let rig = Rig::in_projects(
            &format!("globname{index}"),
            &[name, "xxa"],
            &[(
                "build",
                "COUNT,put:dist/res.txt:hello",
                "inputs = [\"src/**\"]\noutputs = [\"dist/**\"]\n",
            )],
            "",
        )?;
        rig.repo.write(".gitignore", "ignored.txt\nsecret.js\n")?;
        let sentinels = [
            rig.repo.dir.join("packages/xxa/dist/ignored.txt"),
            rig.repo.dir.join("packages/xxa/dist/secret.js"),
        ];
        for path in &sentinels {
            fs::write(path, "mine\n").or_else(|_| {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(path, "mine\n")
            })?;
        }
        let target = format!("packages/{name}#build");
        // A miss, then what would be a hit: nothing is stored, nothing of a sibling is deleted.
        for _ in 0..2 {
            let run = rig.go(&target, &["--cache"], &[])?;
            assert_eq!(code(&run), 0, "{name}: {}{}", out(&run), err(&run));
            let cache = rig.cache_of(&target)?;
            assert_eq!(
                cache.get("status"),
                Some(&Value::from("uncacheable")),
                "{name}: {cache}"
            );
            assert_eq!(
                cache.get("reason").and_then(Value::as_str),
                Some("the directory of the project has glob characters in its name"),
                "{name}"
            );
            for path in &sentinels {
                assert!(path.exists(), "{name}: {} was deleted", path.display());
            }
        }
        assert_eq!(rig.records(), 0, "{name}");
    }
    Ok(())
}

#[test]
fn a_literal_start_through_node_modules_keeps_what_it_does_not_name() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new(
        "nmstart",
        "COUNT,put:node_modules/.cache/x.txt:hello",
        "inputs = [\"src/**\"]\noutputs = [\"/packages/a/node_modules/.cache/**\"]\n",
    )?;
    rig.repo.write(".gitignore", "node_modules/\n")?;
    let other = rig.repo.dir.join("packages/a/node_modules/other/k.txt");
    let cache = rig.repo.dir.join("packages/a/node_modules/.cache");
    fs::create_dir_all(cache.clone())?;
    fs::write(cache.join("old.txt"), "stale\n")?;
    if let Some(parent) = other.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&other, "mine\n")?;
    for round in 0..3 {
        let run = rig.go("packages/a#build", &["--cache"], &[])?;
        assert_eq!(code(&run), 0, "{round}: {}{}", out(&run), err(&run));
        assert!(other.exists(), "{round}: the user file was deleted");
        assert!(!cache.join("old.txt").exists(), "{round}: stale file kept");
        assert_eq!(
            fs::read_to_string(cache.join("x.txt"))?,
            "hello\n",
            "{round}"
        );
        if round == 0 {
            fs::remove_file(cache.join("x.txt"))?;
        }
    }
    assert_eq!(rig.runs(), 1);
    Ok(())
}

#[test]
fn a_pattern_with_dot_dot_is_walked_where_it_resolves() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new(
        "dotdot",
        "COUNT,put:dist/res.txt:hello",
        "inputs = [\"src/**\"]\noutputs = [\"x/../dist/**\"]\n",
    )?;
    let first = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    let (_, result) = first_record(&rig.repo.home)?;
    let paths: Vec<&str> = result
        .output_files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(paths, ["packages/a/dist/res.txt"]);
    fs::remove_file(rig.repo.dir.join("packages/a/dist/res.txt"))?;
    let hit = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&hit), 0, "{}{}", out(&hit), err(&hit));
    assert_eq!(rig.runs(), 1);
    assert_eq!(
        fs::read_to_string(rig.repo.dir.join("packages/a/dist/res.txt"))?,
        "hello\n"
    );
    Ok(())
}

#[test]
fn a_pattern_that_names_node_modules_walks_it() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let rig = Rig::new(
        "nmnamed",
        "COUNT,put:node_modules/.cache/x.txt:hello",
        "inputs = [\"src/**\"]\noutputs = [\"/packages/a/node_modules/**\"]\n",
    )?;
    rig.repo.write(".gitignore", "node_modules/\n")?;
    let stale = rig.repo.dir.join("packages/a/node_modules/other/k.txt");
    if let Some(parent) = stale.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&stale, "stale\n")?;
    let first = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&first), 0, "{}{}", out(&first), err(&first));
    assert!(
        !stale.exists(),
        "the clean start left a file the pattern covers"
    );
    let (_, result) = first_record(&rig.repo.home)?;
    let paths: Vec<&str> = result
        .output_files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(paths, ["packages/a/node_modules/.cache/x.txt"]);
    let made = rig.repo.dir.join("packages/a/node_modules/.cache/x.txt");
    fs::remove_file(&made)?;
    let hit = rig.go("packages/a#build", &["--cache"], &[])?;
    assert_eq!(code(&hit), 0, "{}{}", out(&hit), err(&hit));
    assert_eq!(rig.runs(), 1);
    assert_eq!(fs::read_to_string(&made)?, "hello\n");
    Ok(())
}

/// MIS-0122 P4: a service and a task that needs one are `uncacheable`, with their own reasons,
/// and never stored; an ordinary task beside them is cached as before.
#[cfg(unix)]
#[test]
fn a_service_and_a_task_that_needs_one_are_never_stored_but_the_others_are() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = "schema = 1\n\n[tasks.dev]\nfor = \"*\"\ninputs = [\"package.json\"]\npersistent = true\nscript = \"printf 'up\\\\n'; exec sleep 60\"\nready_when = { log = \"up\", timeout = \"30s\" }\n\n[tasks.test]\nfor = \"*\"\ninputs = [\"package.json\"]\nneeds = [\"dev\"]\nscript = \"echo t >> ../../count-test\"\n\n[tasks.plain]\nfor = \"*\"\ninputs = [\"package.json\"]\nscript = \"echo p >> ../../count-plain\"\n";
    let repo = RunRepo::new("svc-cache", contract, &["a"])?;
    let json = repo.root.join("run.json");
    let json_arg = json.to_string_lossy().into_owned();
    let lines =
        |name: &str| fs::read_to_string(repo.dir.join(name)).map_or(0, |t| t.lines().count());
    for round in 1..=2 {
        let output = repo.run(
            &[
                "run",
                "test",
                "plain",
                "--cache",
                "--json",
                &json_arg,
                "--kill-grace",
                "1s",
            ],
            &[],
        )?;
        assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
        let doc: Value = serde_json::from_str(&fs::read_to_string(&json)?)?;
        let cache = |id: &str| -> Value {
            doc["tasks"]
                .as_array()
                .and_then(|tasks| tasks.iter().find(|t| t["id"] == id))
                .map_or(Value::Null, |t| t["cache"].clone())
        };
        assert_eq!(cache("packages/a#dev")["status"], "uncacheable");
        assert!(
            cache("packages/a#dev")["reason"]
                .as_str()
                .is_some_and(|r| r.contains("persistent task is never cached")),
            "{doc}"
        );
        assert_eq!(cache("packages/a#test")["status"], "uncacheable");
        assert!(
            cache("packages/a#test")["reason"]
                .as_str()
                .is_some_and(|r| r.contains("needs a persistent task")),
            "{doc}"
        );
        assert_eq!(
            cache("packages/a#plain")["status"],
            if round == 1 { "miss" } else { "hit" },
            "{doc}"
        );
        // The dependant ran for real each time; the plain task only the first.
        assert_eq!(lines("count-test"), round);
        assert_eq!(lines("count-plain"), 1);
    }
    Ok(())
}
