//! Milestone J1 acceptance check (MIS-0041): `codebase run --json <file>` writes the run as a
//! `codebase-run/1` document; milestone J4: `--annotate github` prints a workflow command per
//! flaky task and per flaky test after the summary.
//!
//! The tasks run copies of this test binary (`support/run_fixture.rs`). A run with an `ok`, a
//! `flaky` (fails once, then passes), a `failed`, a `timed out` and a `skipped` task gives the
//! golden `tests/expect/run/failures.json` once its durations are masked, and its text output
//! is the one of `run_cli.rs`, unchanged; an interrupted run writes the file with `interrupted`
//! true; a plan or contract error writes nothing and leaves an existing file as it was. Every
//! document validates against `schema/codebase-run-1.json`.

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

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn expected(name: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(root().join("tests/expect/run").join(name))?.replace("\r\n", "\n"))
}

/// The summary with the duration that ends each line masked, as `run_cli.rs` masks it.
fn masked_summary(text: &str) -> Result<String, Box<dyn Error>> {
    let duration = Regex::new(r"(?m)  \d+\.\ds$")?;
    let lines: String = text
        .lines()
        .filter(|line| {
            [
                "ok",
                "flaky",
                "failed",
                "timed out",
                "skipped",
                "interrupted",
                "5 tasks",
            ]
            .iter()
            .any(|p| line.starts_with(p))
        })
        .map(|line| format!("{line}\n"))
        .collect();
    Ok(duration.replace_all(&lines, "  <duration>").into_owned())
}

/// The document with its varying fields, `duration_ms`, `waited_ms` and `ready_ms`, set to 0.
fn masked_json(text: &str) -> Result<String, Box<dyn Error>> {
    let varying = Regex::new(r#""(duration_ms|waited_ms|ready_ms)": \d+"#)?;
    Ok(varying.replace_all(text, r#""$1": 0"#).into_owned())
}

fn validate(document: &Value) -> Test {
    let schema: Value = serde_json::from_str(&fs::read_to_string(
        root().join("schema/codebase-run-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    let errors: Vec<String> = validator
        .iter_errors(document)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    Ok(())
}

/// The contract of `run_cli.rs`'s `failures_retries_and_skips_are_in_the_summary`.
fn failures_contract() -> String {
    format!(
        "schema = 1\n\n\
         [tasks.broken]\nfor = \"*\"\nrun = '''{}'''\n\n\
         [tasks.flaky]\nfor = \"*\"\nrun = '''{}'''\nretries = 2\n\n\
         [tasks.slow]\nfor = \"*\"\nrun = '''{}'''\ntimeout = \"200ms\"\n\n\
         [tasks.blocked]\nfor = \"*\"\nrun = '''{}'''\nneeds = [\"broken\"]\n\n\
         [tasks.fine]\nfor = \"*\"\nrun = '''{}'''\n",
        fx("exit:3"),
        fx("fail-once:failed.txt,out:passed"),
        fx("sleep:30000"),
        fx("write:blocked.txt"),
        fx("out:fine"),
    )
}

/// `--no-cache`: the goldens are those of a run without the task cache, on by default since
/// MIS-0061.
const FAILURES_ARGS: [&str; 13] = [
    "run",
    "--no-cache",
    "broken",
    "flaky",
    "slow",
    "blocked",
    "fine",
    "--continue",
    "--jobs",
    "1",
    "--kill-grace",
    "1s",
    "--json",
];

#[test]
fn a_run_writes_its_json_and_its_text_is_unchanged() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = RunRepo::new("json", &failures_contract(), &["a"])?;
    let file = repo.root.join("run.json");
    let file_arg = file.to_string_lossy().into_owned();
    let mut args = FAILURES_ARGS.to_vec();
    args.push(&file_arg);
    let output = repo.run(&args, &[])?;
    let (stdout, stderr) = (out(&output), err(&output));
    // The exit code and the summary of the same run without `--json`.
    assert_eq!(code(&output), 1, "{stdout}{stderr}");
    assert_eq!(masked_summary(&stdout)?, expected("failures.summary.txt")?);
    // No annotation without `--annotate`.
    assert!(!stdout.contains("::"), "{stdout}");
    let text = fs::read_to_string(&file)?;
    assert_eq!(masked_json(&text)?, expected("failures.json")?);
    validate(&serde_json::from_str(&text)?)?;
    Ok(())
}

#[test]
fn a_plan_or_contract_error_writes_nothing() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.fine]\nfor = \"*\"\nrun = '''{}'''\n",
        fx("out:fine")
    );
    let repo = RunRepo::new("json-error", &contract, &["a"])?;
    let file = repo.root.join("run.json");
    let file_arg = file.to_string_lossy().into_owned();

    // A plan error: nothing is written.
    let plan = repo.run(&["run", "nothing-is-called-this", "--json", &file_arg], &[])?;
    assert_eq!(code(&plan), 1, "{}", err(&plan));
    assert!(err(&plan).contains("CBK-0522"), "{}", err(&plan));
    assert!(!file.exists());

    // An existing file is left as it is, on a plan error and on a contract error.
    fs::write(&file, "kept\n")?;
    let plan = repo.run(&["run", "nothing-is-called-this", "--json", &file_arg], &[])?;
    assert_eq!(code(&plan), 1, "{}", err(&plan));
    assert_eq!(fs::read_to_string(&file)?, "kept\n");
    repo.write("codebase.toml", "schema = 1\n\n[tasks.fine]\nfor = \"*\"\n")?;
    let contract = repo.run(&["run", "fine", "--json", &file_arg], &[])?;
    assert_ne!(code(&contract), 0, "{}", err(&contract));
    assert_eq!(fs::read_to_string(&file)?, "kept\n");
    Ok(())
}

#[test]
fn a_successful_run_replaces_an_existing_file() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.fine]\nfor = \"*\"\nrun = '''{}'''\n",
        fx("out:fine")
    );
    let repo = RunRepo::new("json-ok", &contract, &["a", "b"])?;
    let file = repo.root.join("run.json");
    fs::write(&file, "old\n")?;
    let file_arg = file.to_string_lossy().into_owned();
    let output = repo.run(&["run", "fine", "--json", &file_arg], &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let document: Value = serde_json::from_str(&fs::read_to_string(&file)?)?;
    validate(&document)?;
    assert_eq!(document["exit_code"], 0);
    assert_eq!(document["targets"], serde_json::json!(["fine"]));
    assert_eq!(document["totals"]["ok"], 2);
    let ids: Vec<&str> = document["tasks"]
        .as_array()
        .ok_or("no tasks")?
        .iter()
        .filter_map(|t| t["id"].as_str())
        .collect();
    assert_eq!(ids, ["packages/a#fine", "packages/b#fine"]);
    Ok(())
}

#[cfg(unix)]
#[test]
fn an_interrupted_run_writes_its_json() -> Test {
    use run_fixture::{Guard, pid_in};
    use std::time::Duration;

    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.hang]\nfor = \"*\"\nrun = '''{}'''\n\n[tasks.later]\nfor = \"*\"\nrun = '''{}'''\nneeds = [\"hang\"]\n",
        fx("pid:fx.pid,sleep:30000"),
        fx("out:later")
    );
    let repo = RunRepo::new("json-int", &contract, &["a"])?;
    let file = repo.root.join("run.json");
    let file_arg = file.to_string_lossy().into_owned();
    let pid_file = repo.project_file("a", "fx.pid");
    let mut guard = Guard::new(vec![pid_file.clone()]);
    guard.spawn(&mut repo.command(&["run", "later", "--json", &file_arg], &[]))?;
    pid_in(&pid_file, Duration::from_secs(30)).ok_or("the task did not start")?;
    let pid = i32::try_from(guard.pid().ok_or("no pid")?)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .ok_or("no pid")?;
    rustix::process::kill_process(pid, rustix::process::Signal::INT)?;
    let output = guard.finish(Duration::from_secs(60))?;
    assert_eq!(code(&output), 130, "{}{}", out(&output), err(&output));
    let document: Value = serde_json::from_str(&fs::read_to_string(&file)?)?;
    validate(&document)?;
    assert_eq!(document["interrupted"], true);
    assert_eq!(document["exit_code"], 130);
    assert_eq!(document["tasks"][0]["state"], "interrupted");
    assert_eq!(
        document["tasks"][0]["ends"],
        serde_json::json!([{"attempt": 1, "end": {"kind": "stopped"}}])
    );
    assert_eq!(document["tasks"][1]["state"], "skipped");
    assert_eq!(
        document["tasks"][1]["skipped"],
        serde_json::json!({"reason": "after_interrupt"})
    );
    Ok(())
}

/// Whether `line` is the totals of the summary (`<n> tasks: ... interrupted`).
fn is_totals(line: &str) -> bool {
    line.contains(" flaky, ") && line.ends_with(" interrupted")
}

/// The lines of standard output after the totals of the summary.
fn after_summary(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .skip_while(|line| !is_totals(line))
        .skip(1)
        .collect()
}

#[test]
fn annotate_github_prints_the_flaky_task_and_test_after_the_summary() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // Fails once, then copies nextest's report, which holds a test that failed then passed.
    let contract = format!(
        "schema = 1\n\n[tasks.flaky]\nfor = \"*\"\nrun = '''{}'''\nretries = 2\nreports = [\"junit:reports/*.xml\"]\n",
        fx("fail-once:failed.txt,copy:reports/junit.xml:samples/nextest.xml")
    );
    let repo = RunRepo::new("annotate", &contract, &["a"])?;
    let sample = fs::read_to_string(root().join("tests/fixtures/junit/nextest/report-retry.xml"))?;
    repo.write("packages/a/samples/nextest.xml", &sample)?;
    let output = repo.run(&["run", "flaky", "--annotate", "github"], &[])?;
    let stdout = out(&output);
    assert_eq!(code(&output), 0, "{stdout}{}", err(&output));
    assert_eq!(
        after_summary(&stdout),
        [
            "::warning title=flaky::flaky: packages/a#flaky passed on attempt 2 of 3",
            "::warning title=flaky::flaky: nextest / math::fails_once_then_passes in packages/a#flaky failed then passed",
        ],
        "{stdout}"
    );
    // Nothing before the summary is an annotation.
    let mut before = stdout.lines().take_while(|line| !is_totals(line));
    assert!(before.all(|line| !line.starts_with("::")), "{stdout}");

    // Without the flag, the same run prints none.
    fs::remove_file(repo.project_file("a", "failed.txt"))?;
    let plain = repo.run(&["run", "flaky"], &[])?;
    assert_eq!(code(&plain), 0, "{}", err(&plain));
    assert!(!out(&plain).contains("::"), "{}", out(&plain));
    Ok(())
}

#[test]
fn more_than_ten_flaky_items_end_with_a_notice() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.flaky]\nfor = \"*\"\nrun = '''{}'''\nretries = 1\n",
        fx("fail-once:failed.txt")
    );
    let projects = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k"];
    let repo = RunRepo::new("annotate-many", &contract, &projects)?;
    let output = repo.run(&["run", "flaky", "--annotate", "github"], &[])?;
    let stdout = out(&output);
    assert_eq!(code(&output), 0, "{stdout}{}", err(&output));
    let lines = after_summary(&stdout);
    assert_eq!(lines.len(), 12, "{stdout}");
    for (line, project) in lines.iter().zip(projects) {
        assert_eq!(
            *line,
            format!(
                "::warning title=flaky::flaky: packages/{project}#flaky passed on attempt 2 of 2"
            )
        );
    }
    assert_eq!(
        lines.last().copied(),
        Some(
            "::notice title=flaky::11 flaky tasks and tests: a step shows 10 warnings as annotations; the run JSON (--json) has them all"
        ),
        "{stdout}"
    );
    Ok(())
}

#[test]
fn annotate_takes_github_only() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.fine]\nfor = \"*\"\nrun = '''{}'''\n",
        fx("out:fine")
    );
    let repo = RunRepo::new("annotate-gitlab", &contract, &["a"])?;
    let output = repo.run(&["run", "fine", "--annotate", "gitlab"], &[])?;
    assert_eq!(code(&output), 2, "{}", err(&output));
    assert!(out(&output).is_empty(), "{}", out(&output));
    Ok(())
}

/// MIS-0122 P4: a service that was stopped has the state `stopped` and `ready_ms`, the task that
/// needed it does not; the document is the golden `services.json` once the times are masked, and
/// validates against the schema.
#[cfg(unix)]
#[test]
fn a_service_is_stopped_and_has_ready_ms_in_the_json() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = "schema = 1\n\n[tasks.dev]\nfor = \"*\"\npersistent = true\nscript = \"printf 'up\\\\n'; exec sleep 60\"\nready_when = { log = \"up\", timeout = \"30s\" }\n\n[tasks.test]\nfor = \"*\"\nscript = \"echo ran\"\nneeds = [\"dev\"]\n";
    let repo = RunRepo::new("json-svc", contract, &["a"])?;
    let file = repo.root.join("run.json");
    let file_arg = file.to_string_lossy().into_owned();
    let output = repo.run(
        &[
            "run",
            "--no-cache",
            "test",
            "--kill-grace",
            "1s",
            "--json",
            &file_arg,
        ],
        &[],
    )?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    let text = fs::read_to_string(&file)?;
    assert_eq!(masked_json(&text)?, expected("services.json")?);
    let document: Value = serde_json::from_str(&text)?;
    validate(&document)?;
    assert!(document["tasks"][0]["ready_ms"].is_u64(), "{document}");
    assert!(document["tasks"][1].get("ready_ms").is_none());
    Ok(())
}
