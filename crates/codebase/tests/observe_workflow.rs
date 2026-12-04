//! Milestone J4 acceptance check (MIS-0042): the weekly run of observe on Codebase itself.
//!
//! `.github/workflows/observe.yml`, read as text: one weekly cron line whose minute is neither 0
//! nor 30, `workflow_dispatch`, a `pull_request` limited to the paths of observe, `permissions:
//! contents: read`, a timeout, every `uses:` pinned to a 40-hex commit with its tag in a comment,
//! cargo-nextest 0.9.152, the `--observe-report` path, the standard output saved with
//! `pipefail`, and the upload of both files with `if: always()` and `if-no-files-found: error`.
//! And `codebase.toml` has the `check` task of the repository project that the workflow runs.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn workflow() -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(root().join(".github/workflows/observe.yml"))?.replace("\r\n", "\n"))
}

#[test]
fn one_weekly_cron_line_with_a_jittered_minute() -> Test {
    let text = workflow()?;
    let cron = Regex::new(r#"(?m)^\s*- cron: "([^"]*)"\s*$"#)?;
    let lines: Vec<String> = cron
        .captures_iter(&text)
        .filter_map(|c| c.get(1).map(|m| m.as_str().to_owned()))
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let fields: Vec<&str> = lines
        .first()
        .map(|line| line.split_whitespace().collect())
        .unwrap_or_default();
    let [minute, hour, day, month, weekday] = fields.as_slice() else {
        return Err(format!("not five fields: {fields:?}").into());
    };
    let minute: u32 = minute.parse()?;
    assert!(
        minute < 60 && minute != 0 && minute != 30,
        "minute {minute}"
    );
    let hour: u32 = hour.parse()?;
    assert!(hour < 24, "hour {hour}");
    assert_eq!((*day, *month), ("*", "*"));
    let weekday: u32 = weekday.parse()?;
    assert!(weekday < 7, "one day of the week: {weekday}");
    assert!(text.contains("UTC"), "the comment says the cron is UTC");
    Ok(())
}

#[test]
fn the_triggers_and_the_permissions() -> Test {
    let text = workflow()?;
    assert!(text.contains("\n  workflow_dispatch:"), "workflow_dispatch");
    let paths = Regex::new(r"(?s)\n  pull_request:\n    paths:\n((?:      - .*?\n)+)")?;
    let listed = paths
        .captures(&text)
        .and_then(|c| c.get(1))
        .ok_or("no pull_request with paths")?
        .as_str();
    let mut entries: Vec<&str> = listed
        .lines()
        .map(|line| line.trim().trim_start_matches("- ").trim_matches('"'))
        .collect();
    entries.sort_unstable();
    assert_eq!(
        entries,
        [
            ".github/workflows/observe.yml",
            "codebase.toml",
            "crates/codebase-observe/**",
            "crates/codebase/src/run/**",
        ]
    );
    assert!(
        text.contains("\npermissions:\n  contents: read\n"),
        "permissions: contents: read"
    );
    let jobs = Regex::new(r"(?m)^    runs-on: (.*)$")?;
    let runners: Vec<&str> = jobs
        .captures_iter(&text)
        .filter_map(|c| c.get(1).map(|m| m.as_str()))
        .collect();
    assert_eq!(runners, ["ubuntu-24.04"]);
    let timeout = Regex::new(r"(?m)^    timeout-minutes: \d+$")?;
    assert!(timeout.is_match(&text), "timeout-minutes");
    Ok(())
}

#[test]
fn every_action_is_pinned_to_a_commit_with_its_tag() -> Test {
    let text = workflow()?;
    let uses = Regex::new(r"(?m)^\s*(?:- )?uses: (.*)$")?;
    let pinned = Regex::new(
        r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)?@[0-9a-f]{40} # v\d+\.\d+\.\d+$",
    )?;
    let mut count = 0;
    for captures in uses.captures_iter(&text) {
        let value = captures.get(1).map_or("", |m| m.as_str()).trim();
        assert!(pinned.is_match(value), "not pinned to a commit: {value}");
        count += 1;
    }
    assert!(count >= 2, "checkout and upload-artifact: {count}");
    Ok(())
}

#[test]
fn the_run_the_tools_and_the_upload() -> Test {
    let text = workflow()?;
    assert!(
        text.contains("cargo install cargo-nextest --version 0.9.152 --locked"),
        "cargo-nextest 0.9.152"
    );
    let run = Regex::new(
        r#"codebase run --observe check --observe-report "\$RUNNER_TEMP/observe/report\.json"(?: [^\n]*)? \| tee "\$RUNNER_TEMP/observe/summary\.txt""#,
    )?;
    assert!(run.is_match(&text), "the run of check with its report");
    assert!(
        text.contains("pipefail"),
        "the step fails when codebase run does"
    );
    let upload = text
        .split("uses: actions/upload-artifact@")
        .nth(1)
        .ok_or("no upload-artifact")?;
    let before = text
        .split("uses: actions/upload-artifact@")
        .next()
        .unwrap_or_default();
    let step = before.rsplit("\n      - ").next().unwrap_or_default();
    assert!(
        step.contains("if: always()"),
        "the upload runs always: {step}"
    );
    for needed in [
        "name: observe-report",
        "/observe/report.json",
        "/observe/summary.txt",
        "if-no-files-found: error",
        "retention-days: 90",
    ] {
        assert!(upload.contains(needed), "{needed}");
    }
    Ok(())
}

#[test]
fn the_check_task_of_the_repository() -> Test {
    let text = fs::read_to_string(root().join("codebase.toml"))?;
    let contract: toml::Table = toml::from_str(&text)?;
    let task = contract
        .get("tasks")
        .and_then(|tasks| tasks.get("check"))
        .ok_or("no [tasks.check]")?;
    assert_eq!(
        task.get("for").and_then(toml::Value::as_str),
        Some("kind:repository")
    );
    let outputs: Vec<&str> = task
        .get("outputs")
        .and_then(toml::Value::as_array)
        .map(|a| a.iter().filter_map(toml::Value::as_str).collect())
        .unwrap_or_default();
    assert_eq!(outputs, ["/target/**"]);
    let script = task
        .get("script")
        .and_then(toml::Value::as_str)
        .ok_or("no script")?;
    for needed in [
        "clippy --workspace --all-targets --locked -- -D warnings",
        "nextest run --workspace --locked",
        "${CARGO_HOME:-$HOME/.cargo}/bin/cargo",
    ] {
        assert!(script.contains(needed), "{needed}");
    }
    Ok(())
}
