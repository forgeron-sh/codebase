//! Milestone J3 acceptance check: severities, waivers and exit codes behave as specified
//! (design/03 sections 6 and 7, DEC-0016, DEC-0017, DEC-0039).
//!
//! Each test builds a small git repository in a temporary directory and runs `codebase check`
//! in it, with a date injected by `--today` so that nothing depends on the clock. Exit codes:
//! 0 conform, 1 non-conform, 2 contract invalid, 3 internal error, 4 environment problem.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-j3c-{name}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String, Box<dyn Error>> {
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
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}

fn write(dir: &Path, path: &str, content: &str) -> Test {
    let full = dir.join(path);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(full, content)?;
    Ok(())
}

/// A committed git repository with these files.
fn repo(files: &[(&str, &str)]) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("repo")?;
    git(&scratch.0, &["init", "-q"])?;
    for (path, content) in files {
        write(&scratch.0, path, content)?;
    }
    git(&scratch.0, &["add", "-A"])?;
    git(&scratch.0, &["commit", "-q", "-m", "fixture"])?;
    Ok(scratch)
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

fn findings(output: &Output) -> Result<Vec<Value>, Box<dyn Error>> {
    let document: Value = serde_json::from_slice(&output.stdout)?;
    Ok(document
        .get("findings")
        .and_then(Value::as_array)
        .cloned()
        .ok_or("findings")?)
}

fn field<'a>(finding: &'a Value, key: &str) -> &'a str {
    finding.get(key).and_then(Value::as_str).unwrap_or("")
}

const PACKAGE: &str = "{ \"name\": \"web\", \"version\": \"1.0.0\" }\n";

/// A contract with one rule: every app has a README.md. `extra` is appended.
fn contract(extra: &str) -> String {
    format!(
        "schema = 1\n\n[kinds.app]\npaths = [\"apps/*\"]\n\n[[rule]]\nid = \"apps-have-readme\"\nfor = \"kind:app\"\nrequires = [\"README.md\"]\n{extra}"
    )
}

fn conform() -> Result<Scratch, Box<dyn Error>> {
    repo(&[
        ("codebase.toml", &contract("")),
        ("apps/web/package.json", PACKAGE),
        ("apps/web/README.md", "# web\n"),
    ])
}

fn violating(extra: &str) -> Result<Scratch, Box<dyn Error>> {
    repo(&[
        ("codebase.toml", &contract(extra)),
        ("apps/web/package.json", PACKAGE),
    ])
}

const TODAY: &str = "2026-11-23";

fn check(dir: &Path, extra: &[&str]) -> Result<Output, Box<dyn Error>> {
    let mut args = vec!["check", "--format", "json", "--today", TODAY];
    args.extend_from_slice(extra);
    codebase(dir, &args)
}

// ---------------------------------------------------------------- exit codes

#[test]
fn exit_0_when_the_repository_conforms() -> Test {
    let repo = conform()?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(0), "{}", err(&output));
    assert!(findings(&output)?.is_empty());
    let text = codebase(&repo.0, &["check", "--today", TODAY])?;
    assert_eq!(text.status.code(), Some(0));
    assert!(
        out(&text).starts_with("conform: 0 errors"),
        "{}",
        out(&text)
    );
    Ok(())
}

#[test]
fn exit_1_when_a_rule_fails_and_the_finding_is_complete() -> Test {
    let repo = violating(
        "fix = \"Create `{{ project.path }}/README.md` with a title and a sentence.\"\n",
    )?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(1));
    let found = findings(&output)?;
    let [finding] = found.as_slice() else {
        return Err(format!("one finding expected: {found:?}").into());
    };
    assert_eq!(field(finding, "rule"), "apps-have-readme");
    assert_eq!(field(finding, "severity"), "error");
    assert_eq!(field(finding, "project"), "apps/web");
    assert_eq!(field(finding, "path"), "apps/web/README.md");
    assert!(field(finding, "code").starts_with("CBK-03"));
    assert!(!field(finding, "message").is_empty());
    assert!(!field(finding, "why").is_empty());
    assert_eq!(
        field(finding, "fix"),
        "Create `apps/web/README.md` with a title and a sentence.",
        "the fix of the rule is used, with the project filled in"
    );
    assert!(field(finding, "docs").ends_with("/r/apps-have-readme"));
    Ok(())
}

#[test]
fn exit_2_when_the_contract_is_invalid() -> Test {
    let repo = repo(&[
        ("codebase.toml", "schema = 1\nnaem = \"x\"\n"),
        ("apps/web/package.json", PACKAGE),
    ])?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(
        err(&output).starts_with("error[CBK-0102]"),
        "{}",
        err(&output)
    );
    Ok(())
}

#[test]
fn exit_2_when_a_selector_or_a_pattern_of_a_rule_is_wrong() -> Test {
    let selector = repo(&[
        (
            "codebase.toml",
            "schema = 1\n[[rule]]\nid = \"x\"\nfor = \"kind:app &\"\nrequires = [\"README.md\"]\n",
        ),
        ("package.json", PACKAGE),
    ])?;
    let output = check(&selector.0, &[])?;
    assert_eq!(output.status.code(), Some(2), "{}", err(&output));
    assert!(
        err(&output).starts_with("error[CBK-0300]"),
        "{}",
        err(&output)
    );
    assert!(
        err(&output).contains("codebase.toml:4:"),
        "the place of the selector: {}",
        err(&output)
    );
    let pattern = repo(&[
        (
            "codebase.toml",
            "schema = 1\n[[rule]]\nid = \"x\"\nfile_matches = { file = \"README.md\", pattern = \"(unclosed\" }\n",
        ),
        ("package.json", PACKAGE),
    ])?;
    let output = check(&pattern.0, &[])?;
    assert_eq!(output.status.code(), Some(2));
    assert!(
        err(&output).starts_with("error[CBK-0301]"),
        "{}",
        err(&output)
    );
    Ok(())
}

#[test]
fn exit_2_when_there_is_no_contract() -> Test {
    let repo = repo(&[("apps/web/package.json", PACKAGE)])?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(2));
    assert!(
        err(&output).starts_with("error[CBK-0100]"),
        "{}",
        err(&output)
    );
    Ok(())
}

#[test]
fn exit_3_when_a_file_cannot_be_read() -> Test {
    // The index names a blob that the object database does not have: a broken repository,
    // not a violation. The run says it is a bug to report, never "conform".
    let repo = repo(&[
        (
            "codebase.toml",
            "schema = 1\n[[rule]]\nid = \"has-title\"\nfile_contains = { file = \"README.md\", text = \"# \" }\n",
        ),
        ("package.json", PACKAGE),
        ("README.md", "# x\n"),
    ])?;
    git(
        &repo.0,
        &[
            "update-index",
            "--cacheinfo",
            "100644,1234567890123456789012345678901234567890,README.md",
        ],
    )?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(3), "{}", err(&output));
    assert!(err(&output).contains("internal error"), "{}", err(&output));
    assert!(err(&output).contains("README.md"), "{}", err(&output));
    assert!(output.stdout.is_empty());
    Ok(())
}

#[test]
fn exit_4_outside_a_git_repository() -> Test {
    let scratch = Scratch::new("no-repository")?;
    write(&scratch.0, "codebase.toml", &contract(""))?;
    let output = Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(["check", "--today", TODAY])
        .current_dir(&scratch.0)
        .env("GIT_CEILING_DIRECTORIES", &scratch.0)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    assert_eq!(output.status.code(), Some(4), "{}", err(&output));
    assert!(
        err(&output).starts_with("error[CBK-0203]"),
        "{}",
        err(&output)
    );
    Ok(())
}

// ----------------------------------------------------------------- severities

#[test]
fn a_warning_does_not_fail_unless_strict() -> Test {
    let repo = violating("severity = \"warning\"\n")?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(0));
    let found = findings(&output)?;
    assert_eq!(found.first().map(|f| field(f, "severity")), Some("warning"));
    let strict = check(&repo.0, &["--strict"])?;
    assert_eq!(strict.status.code(), Some(1));
    assert_eq!(
        findings(&strict)?,
        found,
        "--strict changes the exit status, not the findings"
    );
    Ok(())
}

#[test]
fn an_info_never_fails() -> Test {
    let repo = violating("severity = \"info\"\n")?;
    for extra in [&[][..], &["--strict"][..]] {
        let output = check(&repo.0, extra)?;
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(findings(&output)?.len(), 1);
    }
    Ok(())
}

#[test]
fn the_policy_sets_the_default_severity() -> Test {
    let repo = repo(&[
        (
            "codebase.toml",
            &format!(
                "{}\n[policy]\nseverity_default = \"warning\"\n",
                contract("")
            ),
        ),
        ("apps/web/package.json", PACKAGE),
    ])?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        findings(&output)?.first().map(|f| field(f, "severity")),
        Some("warning")
    );
    Ok(())
}

#[test]
fn becomes_error_is_a_warning_before_the_date_and_an_error_from_it() -> Test {
    let repo = violating("becomes_error = \"2026-12-01\"\n")?;
    let before = codebase(
        &repo.0,
        &["check", "--format", "json", "--today", "2026-11-30"],
    )?;
    assert_eq!(before.status.code(), Some(0));
    let found = findings(&before)?;
    let first = found.first().ok_or("a finding")?;
    assert_eq!(field(first, "severity"), "warning");
    assert!(
        field(first, "why").contains("2026-12-01"),
        "the date is announced: {}",
        field(first, "why")
    );
    let strict = codebase(
        &repo.0,
        &[
            "check",
            "--format",
            "json",
            "--today",
            "2026-11-30",
            "--strict",
        ],
    )?;
    assert_eq!(strict.status.code(), Some(1));
    let on = codebase(
        &repo.0,
        &["check", "--format", "json", "--today", "2026-12-01"],
    )?;
    assert_eq!(on.status.code(), Some(1));
    assert_eq!(
        findings(&on)?.first().map(|f| field(f, "severity")),
        Some("error")
    );
    let after = codebase(
        &repo.0,
        &["check", "--format", "json", "--today", "2027-03-01"],
    )?;
    assert_eq!(after.status.code(), Some(1));
    Ok(())
}

#[test]
fn becomes_error_works_on_a_dependency_rule_and_is_validated() -> Test {
    let deps = "schema = 1\n[kinds.app]\npaths = [\"apps/*\"]\n[kinds.lib]\npaths = [\"libs/*\"]\n[[deps.rule]]\nid = \"apps-are-leaves\"\ndeny = { from = \"kind:lib\", to = \"kind:app\" }\nbecomes_error = \"2027-01-01\"\n";
    let repo = repo(&[
        ("codebase.toml", deps),
        (
            "package.json",
            "{ \"name\": \"root\", \"private\": true, \"workspaces\": [\"apps/*\", \"libs/*\"] }\n",
        ),
        ("apps/web/package.json", PACKAGE),
        (
            "libs/ui/package.json",
            "{ \"name\": \"ui\", \"version\": \"1.0.0\", \"dependencies\": { \"web\": \"workspace:*\" } }\n",
        ),
    ])?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(0), "{}", err(&output));
    assert_eq!(
        findings(&output)?.first().map(|f| field(f, "severity")),
        Some("warning")
    );
    let bad = violating("becomes_error = \"soon\"\n")?;
    let output = check(&bad.0, &[])?;
    assert_eq!(output.status.code(), Some(2));
    assert!(
        err(&output).starts_with("error[CBK-0113]"),
        "{}",
        err(&output)
    );
    Ok(())
}

// -------------------------------------------------------------------- waivers

fn waiver(rule: &str, expires: &str) -> String {
    format!(
        "\n[[waiver]]\nrule = \"{rule}\"\nproject = \"apps/web\"\nreason = \"Being rewritten.\"\ncreated = \"2026-11-01\"\nexpires = \"{expires}\"\nowner = \"@alice\"\n"
    )
}

#[test]
fn an_active_waiver_switches_the_rule_off_for_its_project() -> Test {
    let repo = violating(&waiver("apps-have-readme", "2026-12-15"))?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(0), "{}", err(&output));
    assert!(findings(&output)?.is_empty());
    let document: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(
        document
            .get("summary")
            .and_then(|s| s.get("waived"))
            .and_then(Value::as_u64),
        Some(1)
    );
    // The day it expires it still holds.
    let last_day = codebase(
        &repo.0,
        &["check", "--format", "json", "--today", "2026-12-15"],
    )?;
    assert_eq!(last_day.status.code(), Some(0));
    Ok(())
}

#[test]
fn a_waiver_for_another_project_does_not_hide_this_one() -> Test {
    let other = waiver("apps-have-readme", "2026-12-15").replace("apps/web", "apps/other");
    let repo = violating(&other)?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(1));
    let found = findings(&output)?;
    assert!(found.iter().any(|f| field(f, "rule") == "apps-have-readme"));
    assert!(
        found.iter().any(|f| field(f, "rule") == "waiver-unused"),
        "a waiver that matches nothing is reported: {found:?}"
    );
    Ok(())
}

#[test]
fn an_expired_waiver_is_an_error_that_names_its_owner_and_the_rule_applies_again() -> Test {
    let repo = violating(&waiver("apps-have-readme", "2026-11-22"))?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(1), "{}", err(&output));
    let found = findings(&output)?;
    let expired = found
        .iter()
        .find(|f| field(f, "rule") == "waiver-expired")
        .ok_or("an expired-waiver finding")?;
    assert_eq!(field(expired, "severity"), "error");
    assert_eq!(field(expired, "code"), "CBK-0330");
    assert_eq!(field(expired, "path"), "codebase.toml");
    assert!(
        field(expired, "message").contains("@alice"),
        "{}",
        field(expired, "message")
    );
    assert!(field(expired, "message").contains("2026-11-22"));
    assert!(
        expired
            .get("line")
            .and_then(Value::as_u64)
            .is_some_and(|l| l > 1)
    );
    assert!(
        found.iter().any(|f| field(f, "rule") == "apps-have-readme"),
        "the violation is back: {found:?}"
    );
    Ok(())
}

#[test]
fn an_unused_waiver_is_an_info() -> Test {
    let repo = repo(&[
        (
            "codebase.toml",
            &contract(&waiver("apps-have-readme", "2026-12-15")),
        ),
        ("apps/web/package.json", PACKAGE),
        ("apps/web/README.md", "# web\n"),
    ])?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(0));
    let found = findings(&output)?;
    let [unused] = found.as_slice() else {
        return Err(format!("one finding expected: {found:?}").into());
    };
    assert_eq!(field(unused, "rule"), "waiver-unused");
    assert_eq!(field(unused, "severity"), "info");
    assert_eq!(field(unused, "code"), "CBK-0331");
    assert!(field(unused, "fix").starts_with("delete the waiver"));
    Ok(())
}

#[test]
fn a_locked_rule_cannot_be_waived() -> Test {
    let repo = violating(&format!(
        "locked = true\n{}",
        waiver("apps-have-readme", "2026-12-15")
    ))?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(1));
    let found = findings(&output)?;
    let locked = found
        .iter()
        .find(|f| field(f, "rule") == "waiver-locked")
        .ok_or("a locked-waiver finding")?;
    assert_eq!(field(locked, "severity"), "error");
    assert_eq!(field(locked, "code"), "CBK-0332");
    assert!(field(locked, "message").contains("apps-have-readme"));
    assert!(
        found.iter().any(|f| field(f, "rule") == "apps-have-readme"),
        "the waiver has no effect: {found:?}"
    );
    Ok(())
}

#[test]
fn a_waiver_longer_than_the_policy_allows_is_a_contract_error() -> Test {
    let repo = violating(&waiver("apps-have-readme", "2027-06-01"))?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(2));
    assert!(
        err(&output).starts_with("error[CBK-0112]"),
        "{}",
        err(&output)
    );
    Ok(())
}

// -------------------------------------------------------------------- staged

fn two_apps() -> Result<Scratch, Box<dyn Error>> {
    repo(&[
        ("codebase.toml", &contract("")),
        ("apps/a/package.json", PACKAGE),
        ("apps/b/package.json", PACKAGE),
        ("apps/a/src/index.ts", "export {};\n"),
    ])
}

#[test]
fn staged_looks_only_at_the_projects_of_the_staged_files() -> Test {
    let repo = two_apps()?;
    let all = check(&repo.0, &[])?;
    assert_eq!(findings(&all)?.len(), 2);
    // Nothing staged: nothing to check.
    let none = check(&repo.0, &["--staged"])?;
    assert_eq!(none.status.code(), Some(0));
    assert!(findings(&none)?.is_empty());
    // A change to apps/a, staged: only apps/a is judged. A change to apps/b, not staged: ignored.
    write(&repo.0, "apps/a/src/index.ts", "export const a = 1;\n")?;
    write(&repo.0, "apps/b/src/index.ts", "export const b = 1;\n")?;
    git(&repo.0, &["add", "apps/a/src/index.ts"])?;
    let staged = check(&repo.0, &["--staged"])?;
    assert_eq!(staged.status.code(), Some(1));
    let found = findings(&staged)?;
    let projects: Vec<&str> = found.iter().map(|f| field(f, "project")).collect();
    assert_eq!(projects, ["apps/a"]);
    // Staging the fix makes it conform.
    write(&repo.0, "apps/a/README.md", "# a\n")?;
    git(&repo.0, &["add", "apps/a/README.md"])?;
    let fixed = check(&repo.0, &["--staged"])?;
    assert_eq!(fixed.status.code(), Some(0), "{}", out(&fixed));
    Ok(())
}

#[test]
fn staged_sees_the_staged_content_and_a_staged_deletion() -> Test {
    let repo = repo(&[
        ("codebase.toml", &contract("")),
        ("apps/a/package.json", PACKAGE),
        ("apps/a/README.md", "# a\n"),
    ])?;
    git(&repo.0, &["rm", "-q", "apps/a/README.md"])?;
    let output = check(&repo.0, &["--staged"])?;
    assert_eq!(output.status.code(), Some(1), "{}", out(&output));
    assert_eq!(findings(&output)?.len(), 1);
    Ok(())
}

#[test]
fn staged_on_a_thousand_files_is_fast() -> Test {
    let scratch = Scratch::new("big")?;
    git(&scratch.0, &["init", "-q"])?;
    write(&scratch.0, "codebase.toml", &contract(""))?;
    for project in 0..100 {
        let dir = format!("apps/app{project:03}");
        write(&scratch.0, &format!("{dir}/package.json"), PACKAGE)?;
        write(&scratch.0, &format!("{dir}/README.md"), "# app\n")?;
        for file in 0..8 {
            write(
                &scratch.0,
                &format!("{dir}/src/file{file}.ts"),
                "export {};\n",
            )?;
        }
    }
    git(&scratch.0, &["add", "-A"])?;
    git(&scratch.0, &["commit", "-q", "-m", "big"])?;
    write(
        &scratch.0,
        "apps/app042/src/file1.ts",
        "export const x = 1;\n",
    )?;
    git(&scratch.0, &["add", "-A"])?;
    // A coarse bound: CI runners are noisy. The target of design/10 is under one second.
    let started = Instant::now();
    let output = check(&scratch.0, &["--staged"])?;
    let elapsed = started.elapsed();
    assert_eq!(output.status.code(), Some(0), "{}", err(&output));
    assert!(
        elapsed.as_secs_f64() < 2.0,
        "check --staged took {elapsed:?} on 1,000 files"
    );
    let full = Instant::now();
    let output = check(&scratch.0, &[])?;
    assert_eq!(output.status.code(), Some(0));
    assert!(
        full.elapsed().as_secs_f64() < 5.0,
        "check took {:?}",
        full.elapsed()
    );
    Ok(())
}

// ---------------------------------------------------------------- more checks

#[test]
fn delegate_and_expression_rules_are_reported_as_not_evaluated() -> Test {
    let repo = conform()?;
    let extended = format!(
        "{}\n[[rule]]\nid = \"import-rules\"\ndelegate = {{ task = \"deps\" }}\n",
        contract("")
    );
    write(&repo.0, "codebase.toml", &extended)?;
    git(&repo.0, &["add", "-A"])?;
    let output = check(&repo.0, &[])?;
    assert_eq!(output.status.code(), Some(0));
    let found = findings(&output)?;
    assert_eq!(found.len(), 1);
    assert_eq!(found.first().map(|f| field(f, "code")), Some("CBK-0340"));
    assert_eq!(found.first().map(|f| field(f, "severity")), Some("info"));
    Ok(())
}

#[test]
fn the_check_is_deterministic_and_does_not_depend_on_the_directory() -> Test {
    let repo = violating("")?;
    let first = check(&repo.0, &[])?;
    let second = check(&repo.0, &[])?;
    assert_eq!(first.stdout, second.stdout);
    assert!(!first.stdout.contains(&b'\r'));
    assert!(
        !out(&first).contains(repo.0.to_string_lossy().as_ref()),
        "no absolute path in the output"
    );
    Ok(())
}
