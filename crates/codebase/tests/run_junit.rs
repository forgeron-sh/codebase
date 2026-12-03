//! Milestone J2 acceptance check (MIS-0041): the JUnit reports of a task with `reports` are
//! read after each attempt, and their tests are in the run's JSON.
//!
//! The tasks run copies of this test binary (`support/run_fixture.rs`), which copy the real
//! reports of spike S6 (`tests/fixtures/junit/`) where `reports` looks for them. A stale report
//! (older than the attempt, or the same as the one an earlier attempt left) is `stale` and not
//! counted; a report over 16 MiB, more than 100 files and a symbolic link are each recorded and
//! not read; a glob that matches nothing is recorded; each says so on standard error with its
//! code. The state of a task and the exit code never depend on its reports. Codebase writes,
//! moves and deletes no file of the repository to read them.

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use run_fixture::{RunRepo, Test, code, err, fx, has_git, out};
use serde_json::{Value, json};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A repository with one project, `packages/a`, a task `test` running `actions` with
/// `reports = ["junit:reports/*.xml"]` and `extra` lines, and the six samples of S6 copied to
/// `packages/a/samples/<runner>-<report>.xml` (committed).
fn repo(label: &str, actions: &str, extra: &str) -> Result<RunRepo, Box<dyn Error>> {
    let contract = format!(
        "schema = 1\n\n[tasks.test]\nfor = \"*\"\nrun = '''{}'''\nreports = [\"junit:reports/*.xml\"]\n{extra}",
        fx(actions)
    );
    let repo = RunRepo::new(label, &contract, &["a"])?;
    for runner in ["vitest", "nextest", "bun"] {
        for report in ["report", "report-retry"] {
            let text = fs::read_to_string(
                root()
                    .join("tests/fixtures/junit")
                    .join(runner)
                    .join(format!("{report}.xml")),
            )?;
            repo.write(&format!("packages/a/samples/{runner}-{report}.xml"), &text)?;
        }
    }
    Ok(repo)
}

/// Runs `codebase run test --json`, and returns the output and the document.
fn run(repo: &RunRepo, more: &[&str]) -> Result<(std::process::Output, Value), Box<dyn Error>> {
    let file = repo.root.join("run.json");
    let file_arg = file.to_string_lossy().into_owned();
    let mut args = vec!["run", "test", "--json", &file_arg];
    args.extend_from_slice(more);
    let output = repo.run(&args, &[])?;
    let document: Value = serde_json::from_str(&fs::read_to_string(&file)?)?;
    let schema: Value = serde_json::from_str(&fs::read_to_string(
        root().join("schema/codebase-run-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    let errors: Vec<String> = validator
        .iter_errors(&document)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    Ok((output, document))
}

/// The cases of the one task, by name: (final outcome, outcomes per attempt).
fn cases(document: &Value) -> BTreeMap<String, (String, Vec<(u64, String)>)> {
    document
        .pointer("/tasks/0/tests/cases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|case| {
            let attempts = case["attempts"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|a| {
                    (
                        a["attempt"].as_u64().unwrap_or(0),
                        a["outcome"].as_str().unwrap_or("").to_owned(),
                    )
                })
                .collect();
            (
                case["name"].as_str().unwrap_or("").to_owned(),
                (case["outcome"].as_str().unwrap_or("").to_owned(), attempts),
            )
        })
        .collect()
}

/// The reports of the one task: (path, attempt, status, code).
fn reports(document: &Value) -> Vec<(String, u64, String, String)> {
    document
        .pointer("/tasks/0/tests/reports")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|r| {
            (
                r["path"].as_str().unwrap_or("").to_owned(),
                r["attempt"].as_u64().unwrap_or(0),
                r["status"].as_str().unwrap_or("").to_owned(),
                r["code"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect()
}

/// Every file under the project but the reports, with its bytes: what Codebase must not touch.
fn snapshot(dir: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>, Box<dyn Error>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in fs::read_dir(&next)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                stack.push(path);
            } else if entry.file_type()?.is_file() {
                out.insert(path.strip_prefix(dir)?.to_path_buf(), fs::read(&path)?);
            }
        }
    }
    Ok(out)
}

#[test]
fn the_cases_of_a_report_are_in_the_json_and_the_state_is_the_exit_codes() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // nextest's report with a rerun: one flaky, one failed test; the task exits 0.
    let repo = repo(
        "junit-one",
        "copy:reports/junit.xml:samples/nextest-report-retry.xml",
        "",
    )?;
    let (output, document) = run(&repo, &[])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    // The summary is the one of a task without reports.
    assert!(
        out(&output).contains("\nok          packages/a#test  1 attempt  "),
        "{}",
        out(&output)
    );
    assert_eq!(document["tasks"][0]["state"], "ok");
    let tests = &document["tasks"][0]["tests"];
    assert_eq!(
        tests["totals"],
        json!({"tests": 4, "passed": 1, "failed": 1, "skipped": 1, "flaky": 1})
    );
    assert_eq!(
        reports(&document),
        [(
            "packages/a/reports/junit.xml".to_owned(),
            1,
            "read".to_owned(),
            String::new()
        )]
    );
    let all = cases(&document);
    assert_eq!(
        all.get("math::fails_once_then_passes"),
        Some(&("flaky".to_owned(), vec![(1, "flaky".to_owned())]))
    );
    let failed = tests["cases"]
        .as_array()
        .and_then(|c| c.iter().find(|c| c["name"] == "math::subtracts_wrongly"))
        .ok_or("no failed case")?;
    assert_eq!(failed["suites"], json!(["nextest"]));
    assert_eq!(failed["classname"], "nextest");
    assert_eq!(failed["occurrence"], 0);
    assert_eq!(
        failed["message"],
        "thread 'math::subtracts_wrongly' (29919) panicked at src/lib.rs:16:9"
    );
    // The bodies of `<failure>`, `<system-out>` and `<system-err>` are not kept.
    let text = document.to_string();
    assert!(!text.contains("subtraction is off"), "{text}");
    assert!(!text.contains("running 1 test"), "{text}");
    Ok(())
}

#[test]
fn a_task_that_fails_with_every_test_passed_is_failed() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let repo = repo(
        "junit-fail",
        "copy:reports/junit.xml:samples/vitest-report-retry.xml,exit:3",
        "",
    )?;
    let (output, document) = run(&repo, &[])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert_eq!(document["tasks"][0]["state"], "failed");
    assert_eq!(document["tasks"][0]["tests"]["totals"]["tests"], 4);
    Ok(())
}

#[test]
fn a_failure_then_a_pass_across_attempts_is_flaky_and_a_stale_report_is_not_counted() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // Attempt 1 writes vitest's report without retry and fails; attempt 2 writes it again,
    // then the report with the test passed, and passes. An old report is there before the run.
    let repo = repo(
        "junit-flaky",
        "copy:reports/junit.xml:samples/vitest-report.xml,fail-once:failed.txt,copy:reports/junit.xml:samples/vitest-report-retry.xml",
        "retries = 1\n",
    )?;
    let old = repo.project_file("a", "reports/old.xml");
    fs::create_dir_all(old.parent().ok_or("no parent")?)?;
    fs::write(
        &old,
        fs::read(repo.project_file("a", "samples/bun-report.xml"))?,
    )?;
    let long_ago =
        std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    fs::File::options()
        .write(true)
        .open(&old)?
        .set_modified(long_ago)?;
    let before = snapshot(&repo.project_file("a", "samples"))?;

    let (output, document) = run(&repo, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(document["tasks"][0]["state"], "flaky");
    let all = cases(&document);
    assert_eq!(all.len(), 4, "{all:?}");
    assert_eq!(
        all.get("math > fails once then passes"),
        Some(&(
            "flaky".to_owned(),
            vec![(1, "failed".to_owned()), (2, "passed".to_owned())]
        ))
    );
    assert_eq!(
        all.get("math > subtracts wrongly").map(|c| c.0.as_str()),
        Some("failed")
    );
    // bun's old report is stale in both attempts: none of its cases is counted.
    assert!(!all.contains_key("adds"), "{all:?}");
    assert_eq!(
        reports(&document),
        [
            (
                "packages/a/reports/junit.xml".to_owned(),
                1,
                "read".to_owned(),
                String::new()
            ),
            (
                "packages/a/reports/old.xml".to_owned(),
                1,
                "stale".to_owned(),
                String::new()
            ),
            (
                "packages/a/reports/junit.xml".to_owned(),
                2,
                "read".to_owned(),
                String::new()
            ),
            (
                "packages/a/reports/old.xml".to_owned(),
                2,
                "stale".to_owned(),
                String::new()
            ),
        ]
    );
    // Nothing of the repository was written, moved or deleted by Codebase.
    assert_eq!(snapshot(&repo.project_file("a", "samples"))?, before);
    assert_eq!(
        fs::read(&old)?,
        fs::read(repo.project_file("a", "samples/bun-report.xml"))?
    );
    assert_eq!(fs::metadata(&old)?.modified()?, long_ago);
    Ok(())
}

#[test]
fn a_report_left_by_an_earlier_attempt_is_stale() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // Attempt 1 writes the report and fails; attempt 2 writes nothing and passes: the file
    // is the one read for attempt 1.
    let repo = repo(
        "junit-same",
        "copy-new:reports/junit.xml:samples/vitest-report.xml,fail-once:failed.txt",
        "retries = 1\n",
    )?;
    let (output, document) = run(&repo, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        reports(&document),
        [
            (
                "packages/a/reports/junit.xml".to_owned(),
                1,
                "read".to_owned(),
                String::new()
            ),
            (
                "packages/a/reports/junit.xml".to_owned(),
                2,
                "stale".to_owned(),
                String::new()
            ),
        ]
    );
    // The cases are attempt 1's only.
    let all = cases(&document);
    assert_eq!(
        all.get("math > fails once then passes"),
        Some(&("failed".to_owned(), vec![(1, "failed".to_owned())]))
    );
    Ok(())
}

#[test]
fn limits_and_missing_reports_are_recorded_and_said() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    // 101 copies of a report: the first 100 are read, the limit is recorded.
    let many = repo(
        "junit-many",
        "copies:101:reports:samples/bun-report.xml",
        "",
    )?;
    let (output, document) = run(&many, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let all = reports(&document);
    assert_eq!(all.iter().filter(|r| r.2 == "read").count(), 100);
    assert_eq!(
        all.iter().filter(|r| r.2 == "error").collect::<Vec<_>>(),
        [&(
            "packages/a/reports/*.xml".to_owned(),
            1,
            "error".to_owned(),
            "CBK-0564".to_owned()
        )]
    );
    assert!(err(&output).contains("CBK-0564"), "{}", err(&output));
    assert_eq!(document["tasks"][0]["tests"]["totals"]["tests"], 400);

    // A report of 17 MiB is not read.
    let big = repo("junit-big", "copy:reports/big.xml:samples/big.xml", "")?;
    let mut text = String::from("<testsuites>");
    text.push_str(&" ".repeat(17 * 1024 * 1024));
    text.push_str("</testsuites>");
    big.write("packages/a/samples/big.xml", &text)?;
    let (output, document) = run(&big, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        reports(&document),
        [(
            "packages/a/reports/big.xml".to_owned(),
            1,
            "error".to_owned(),
            "CBK-0564".to_owned()
        )]
    );
    assert!(err(&output).contains("CBK-0564"), "{}", err(&output));

    // A glob that matches nothing, and a report that is not JUnit XML.
    let none = repo("junit-none", "out:no report", "")?;
    let (output, document) = run(&none, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(document["tasks"][0]["state"], "ok");
    assert_eq!(
        reports(&document),
        [(
            "packages/a/reports/*.xml".to_owned(),
            1,
            "error".to_owned(),
            "CBK-0561".to_owned()
        )]
    );
    assert!(err(&output).contains("CBK-0561"), "{}", err(&output));
    assert_eq!(document["tasks"][0]["tests"]["totals"]["tests"], 0);
    let broken = repo("junit-broken", "copy:reports/x.xml:package.json", "")?;
    let (output, document) = run(&broken, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        reports(&document),
        [(
            "packages/a/reports/x.xml".to_owned(),
            1,
            "error".to_owned(),
            "CBK-0563".to_owned()
        )]
    );
    assert!(err(&output).contains("CBK-0563"), "{}", err(&output));
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_out_of_the_project_is_not_followed() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let linkrepo = repo(
        "junit-link",
        "copy:reports/junit.xml:samples/vitest-report.xml",
        "",
    )?;
    // A report outside the project, and a link to it where the glob looks.
    let outside = linkrepo.root.join("outside.xml");
    fs::copy(
        linkrepo.project_file("a", "samples/bun-report.xml"),
        &outside,
    )?;
    fs::create_dir_all(linkrepo.project_file("a", "reports"))?;
    std::os::unix::fs::symlink(&outside, linkrepo.project_file("a", "reports/link.xml"))?;
    let (output, document) = run(&linkrepo, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        reports(&document),
        [
            (
                "packages/a/reports/junit.xml".to_owned(),
                1,
                "read".to_owned(),
                String::new()
            ),
            (
                "packages/a/reports/link.xml".to_owned(),
                1,
                "error".to_owned(),
                "CBK-0562".to_owned()
            ),
        ]
    );
    assert!(!cases(&document).contains_key("adds"));
    assert!(err(&output).contains("CBK-0562"), "{}", err(&output));
    // A directory of the glob's prefix that is a link out of the project is not entered.
    let linked = repo("junit-dirlink", "out:nothing", "")?;
    let elsewhere = linked.root.join("elsewhere");
    fs::create_dir_all(&elsewhere)?;
    fs::copy(
        linked.project_file("a", "samples/bun-report.xml"),
        elsewhere.join("r.xml"),
    )?;
    std::os::unix::fs::symlink(&elsewhere, linked.project_file("a", "reports"))?;
    let (output, document) = run(&linked, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert!(cases(&document).is_empty());
    assert_eq!(
        reports(&document),
        [(
            "packages/a/reports".to_owned(),
            1,
            "error".to_owned(),
            "CBK-0562".to_owned()
        )]
    );
    Ok(())
}

#[test]
fn a_task_without_reports_has_no_tests() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.test]\nfor = \"*\"\nrun = '''{}'''\n",
        fx("out:fine")
    );
    let repo = RunRepo::new("junit-without", &contract, &["a"])?;
    let (output, document) = run(&repo, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert!(document["tasks"][0].get("tests").is_none());
    assert!(!err(&output).contains("CBK-056"), "{}", err(&output));
    Ok(())
}
