//! Milestone J2 acceptance check, end to end: `codebase check --delegates` and
//! `codebase rules test` run delegate rules; a tool that is not there is exit code 4 with the
//! install command, never a pass.
//!
//! The tool is `git`, which every machine that runs these tests has, so that nothing here skips:
//! `git --version` passes, `git hash-object FILE` fails when FILE is missing. The real
//! delegate tools are tested in `crates/codebase-rules/tests/`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-delegate-cli-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn write(&self, path: &str, content: &str) -> Test {
        let full = self.0.join(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(full, content)?;
        Ok(())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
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
            "-c",
            "init.defaultBranch=main",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("git {args:?}: {}", String::from_utf8_lossy(&output.stderr)).into())
    }
}

fn codebase(dir: &Path, args: &[&str]) -> Result<Output, Box<dyn Error>> {
    Ok(Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?)
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n")
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n")
}

/// A committed repository whose contract has one delegate rule `tool-rule` over the task `t`.
fn repo(task_run: &str, extra: &str) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new()?;
    scratch.write(
        "codebase.toml",
        &format!(
            "schema = 1\n\n[tasks.t]\nrun = \"{task_run}\"\n\n[[rule]]\nid = \"tool-rule\"\ndelegate = {{ task = \"t\"{extra} }}\n"
        ),
    )?;
    scratch.write("README.md", "# repo\n")?;
    git(&scratch.0, &["init", "-q"])?;
    git(&scratch.0, &["add", "-A"])?;
    git(&scratch.0, &["commit", "-q", "-m", "fixture"])?;
    Ok(scratch)
}

fn check(dir: &Path, extra: &[&str]) -> Result<Output, Box<dyn Error>> {
    let mut args = vec!["check", "--format", "json", "--today", "2026-11-23"];
    args.extend_from_slice(extra);
    codebase(dir, &args)
}

fn findings(output: &Output) -> Result<Vec<Value>, Box<dyn Error>> {
    let document: Value = serde_json::from_slice(&output.stdout)?;
    Ok(document
        .get("findings")
        .and_then(Value::as_array)
        .cloned()
        .ok_or("findings")?)
}

fn code_of(finding: &Value) -> &str {
    finding.get("code").and_then(Value::as_str).unwrap_or("")
}

// ---------------------------------------------------------------- codebase check

#[test]
fn without_the_flag_no_tool_is_run() -> Test {
    // Even a tool that does not exist: running is opt-in, so this is still the info of J3.
    let repo = repo("codebase-no-such-tool --x", "")?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(0), "{}", err(&output));
    let found = findings(&output)?;
    assert_eq!(found.iter().map(code_of).collect::<Vec<_>>(), ["CBK-0340"]);
    Ok(())
}

#[test]
fn a_passing_tool_conforms() -> Test {
    let repo = repo("git --version", "")?;
    let output = check(&repo.0, &["--delegates"])?;
    assert_eq!(output.status.code(), Some(0), "{}", err(&output));
    assert!(findings(&output)?.is_empty(), "{}", out(&output));
    Ok(())
}

#[test]
fn a_failing_tool_is_a_finding_and_exit_1() -> Test {
    let repo = repo("git hash-object no-such-file.txt", "")?;
    let output = check(&repo.0, &["--delegates"])?;
    assert_eq!(output.status.code(), Some(1), "{}", err(&output));
    let found = findings(&output)?;
    let [finding] = found.as_slice() else {
        return Err(format!("one finding expected: {found:?}").into());
    };
    assert_eq!(code_of(finding), "CBK-0351");
    assert_eq!(
        finding.get("rule").and_then(Value::as_str),
        Some("tool-rule")
    );
    assert_eq!(
        finding.get("severity").and_then(Value::as_str),
        Some("error")
    );
    let detail = finding
        .get("detail")
        .and_then(Value::as_str)
        .ok_or("a detail")?;
    assert!(detail.contains("no-such-file.txt"), "{detail}");
    Ok(())
}

#[test]
fn a_missing_tool_is_exit_4_with_the_install_command_and_prints_no_result() -> Test {
    // The install hints of the known tools are tested in `codebase-rules` with a controlled
    // PATH; here the tool is one that no machine has, so that the test does not depend on what
    // is installed.
    for (tool, hint) in [
        ("codebase-no-such-tool --x", "codebase-no-such-tool"),
        (
            "codebase-other-missing-tool",
            "install `codebase-other-missing-tool`",
        ),
    ] {
        let repo = repo(tool, "")?;
        let output = check(&repo.0, &["--delegates"])?;
        assert_eq!(output.status.code(), Some(4), "{tool}: {}", err(&output));
        assert!(output.stdout.is_empty(), "no verdict: {}", out(&output));
        assert!(err(&output).contains(hint), "{}", err(&output));
        assert!(err(&output).contains("tool-rule"), "{}", err(&output));
    }
    Ok(())
}

#[test]
fn the_output_formats_work_with_delegate_findings() -> Test {
    let repo = repo("git hash-object no-such-file.txt", "")?;
    for format in ["text", "sarif", "github"] {
        let output = codebase(
            &repo.0,
            &[
                "check",
                "--delegates",
                "--format",
                format,
                "--today",
                "2026-11-23",
            ],
        )?;
        assert_eq!(output.status.code(), Some(1), "{format}: {}", err(&output));
        assert!(
            out(&output).contains("CBK-0351"),
            "{format}: {}",
            out(&output)
        );
    }
    Ok(())
}

// ---------------------------------------------------------------- codebase rules test

/// A rule directory: `git hash-object expected.txt` passes where the file exists.
fn rule_dir(scratch: &Scratch, fail_has_the_file: bool) -> Test {
    scratch.write(
        "rules/needs-the-file/rule.toml",
        "schema = 1\n\n[tasks.hash]\nrun = \"git hash-object expected.txt\"\n\n[[rule]]\nid = \"needs-the-file\"\ndelegate = { task = \"hash\" }\n",
    )?;
    scratch.write("rules/needs-the-file/pass/expected.txt", "here\n")?;
    scratch.write("rules/needs-the-file/fail/other.txt", "x\n")?;
    if fail_has_the_file {
        scratch.write("rules/needs-the-file/fail/expected.txt", "here too\n")?;
    }
    scratch.write("rules/needs-the-file/expect.toml", "[[finding]]\n")?;
    Ok(())
}

#[test]
fn rules_test_certifies_a_delegate_rule() -> Test {
    let scratch = Scratch::new()?;
    rule_dir(&scratch, false)?;
    let output = codebase(&scratch.0, &["rules", "test", "rules"])?;
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}{}",
        out(&output),
        err(&output)
    );
    assert!(
        out(&output).contains("ok   needs-the-file"),
        "{}",
        out(&output)
    );
    Ok(())
}

#[test]
fn rules_test_refuses_a_delegate_rule_whose_tool_no_longer_catches_the_fail_tree() -> Test {
    let scratch = Scratch::new()?;
    rule_dir(&scratch, true)?;
    let output = codebase(&scratch.0, &["rules", "test", "rules"])?;
    assert_eq!(output.status.code(), Some(1), "{}", out(&output));
    let text = out(&output);
    assert!(text.contains("FAIL needs-the-file"), "{text}");
    assert!(text.contains("fail: expected a finding"), "{text}");
    Ok(())
}

#[test]
fn rules_test_with_a_missing_tool_is_exit_4() -> Test {
    let scratch = Scratch::new()?;
    rule_dir(&scratch, false)?;
    scratch.write(
        "rules/needs-the-file/rule.toml",
        "schema = 1\n\n[tasks.hash]\nrun = \"codebase-no-such-tool expected.txt\"\n\n[[rule]]\nid = \"needs-the-file\"\ndelegate = { task = \"hash\" }\n",
    )?;
    let output = codebase(&scratch.0, &["rules", "test", "rules"])?;
    assert_eq!(
        output.status.code(),
        Some(4),
        "{}{}",
        out(&output),
        err(&output)
    );
    assert!(
        err(&output).contains("codebase-no-such-tool"),
        "{}",
        err(&output)
    );
    assert!(
        !out(&output).contains("ok   needs-the-file"),
        "{}",
        out(&output)
    );
    Ok(())
}
