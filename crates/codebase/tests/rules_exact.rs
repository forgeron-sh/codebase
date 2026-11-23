//! Milestone J2 acceptance check: findings are exact on a mid-size repository.
//!
//! `tests/fixtures/rules/repository/` is an online shop with a violation of each level-1
//! primitive and a project that conforms next to it. `codebase check --format json` on it must
//! give exactly the findings of `tests/expect/rules/repository.json`, no more and no fewer, in
//! the same bytes on every operating system, and the JSON must validate against
//! `schema/codebase-findings-1.json`. A bad commit message must give exactly
//! `tests/expect/rules/commit-msg.json`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-j2-{name}-{}-{}",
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

fn copy_tree(from: &Path, to: &Path) -> Test {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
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
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}

/// A committed git repository holding the fixture.
fn shop() -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("shop")?;
    copy_tree(&root().join("tests/fixtures/rules/repository"), &scratch.0)?;
    git(&scratch.0, &["init", "-q"])?;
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

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn expected(name: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(root().join("tests/expect/rules").join(name))?.replace("\r\n", "\n"))
}

const TODAY: &str = "2026-11-23";

#[test]
fn the_findings_are_exactly_the_expected_ones() -> Test {
    let repo = shop()?;
    let output = codebase(&repo.0, &["check", "--format", "json", "--today", TODAY])?;
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    assert_eq!(
        text(&output.stdout),
        expected("repository.json")?,
        "the findings differ from tests/expect/rules/repository.json"
    );
    Ok(())
}

#[test]
fn there_is_a_violation_of_every_primitive_and_no_other() -> Test {
    let expected: Value = serde_json::from_str(&expected("repository.json")?)?;
    let findings = expected
        .get("findings")
        .and_then(Value::as_array)
        .ok_or("findings")?;
    let mut by_code: Vec<(&str, &str)> = findings
        .iter()
        .filter_map(|f| Some((f.get("code")?.as_str()?, f.get("rule")?.as_str()?)))
        .collect();
    by_code.sort_unstable();
    let codes: Vec<&str> = by_code.iter().map(|(code, _)| *code).collect();
    // requires (twice: a kind and a rule), forbids, mention, file_contains, file_matches,
    // json_path, toml_path, deny, allow_only, versions, licence, toolchain, codeowners, then
    // the facts: a project without a kind, a rule of a level that does not run.
    assert_eq!(
        codes,
        [
            "CBK-0202", "CBK-0310", "CBK-0310", "CBK-0311", "CBK-0312", "CBK-0313", "CBK-0314",
            "CBK-0315", "CBK-0316", "CBK-0317", "CBK-0318", "CBK-0319", "CBK-0320", "CBK-0321",
            "CBK-0323", "CBK-0340"
        ]
    );
    let summary = expected.get("summary").ok_or("summary")?;
    assert_eq!(summary.get("waived").and_then(Value::as_u64), Some(1));
    Ok(())
}

#[test]
fn the_output_is_byte_identical_and_has_no_carriage_return() -> Test {
    let repo = shop()?;
    let args = ["check", "--format", "json", "--today", TODAY];
    let first = codebase(&repo.0, &args)?;
    let second = codebase(&repo.0, &args)?;
    assert_eq!(first.stdout, second.stdout);
    assert!(!first.stdout.contains(&b'\r'));
    assert!(first.stdout.ends_with(b"}\n"));
    Ok(())
}

#[test]
fn the_text_form_follows_the_error_standard() -> Test {
    let repo = shop()?;
    let output = codebase(&repo.0, &["check", "--today", TODAY])?;
    assert_eq!(output.status.code(), Some(1));
    let out = text(&output.stdout);
    assert!(
        out.contains(
            "error[CBK-0310]: `apps/admin` is missing `README.md`\n  --> apps/admin/README.md\n   = rule: required-files (project apps/admin)\n   = why: every project of this kind has this file\n   = fix: create the file `apps/admin/README.md`\n   = docs: https://docs.codebase.invalid/r/required-files\n"
        ),
        "{out}"
    );
    assert!(
        out.ends_with("not conform: 14 errors, 0 warnings, 2 infos · 15 rules · 1 waived\n"),
        "{out}"
    );
    Ok(())
}

#[test]
fn a_bad_commit_message_gives_exactly_the_expected_finding() -> Test {
    let repo = shop()?;
    let message = repo.0.join("COMMIT_EDITMSG");
    fs::write(&message, "added a checkout button\n")?;
    let output = codebase(
        &repo.0,
        &[
            "commit-msg",
            "--format",
            "json",
            "--today",
            TODAY,
            "COMMIT_EDITMSG",
        ],
    )?;
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), expected("commit-msg.json")?);
    fs::write(&message, "feat(ui): add a checkout button\n")?;
    let good = codebase(&repo.0, &["commit-msg", "--today", TODAY, "COMMIT_EDITMSG"])?;
    assert_eq!(good.status.code(), Some(0), "{}", text(&good.stdout));
    Ok(())
}

fn schema() -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        root().join("schema/codebase-findings-1.json"),
    )?)?)
}

#[test]
fn the_json_validates_against_the_committed_schema() -> Test {
    let validator = jsonschema::validator_for(&schema()?)?;
    for name in ["repository.json", "commit-msg.json"] {
        let instance: Value = serde_json::from_str(&expected(name)?)?;
        let errors: Vec<String> = validator
            .iter_errors(&instance)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{name}: {errors:?}");
    }
    let repo = shop()?;
    let output = codebase(&repo.0, &["check", "--format", "json", "--today", TODAY])?;
    let live: Value = serde_json::from_slice(&output.stdout)?;
    assert!(validator.is_valid(&live));
    let mut extra = live.clone();
    extra["surprise"] = Value::Bool(true);
    assert!(!validator.is_valid(&extra), "unknown keys are refused");
    let mut wrong = live.clone();
    wrong["schema"] = Value::String("codebase-findings/2".to_owned());
    assert!(!validator.is_valid(&wrong), "the schema name is checked");
    let mut bad = live;
    bad["findings"][0]["severity"] = Value::String("dreadful".to_owned());
    assert!(!validator.is_valid(&bad), "severities are an enumeration");
    Ok(())
}

#[test]
fn the_committed_schema_is_the_generated_one() -> Test {
    let committed = fs::read_to_string(root().join("schema/codebase-findings-1.json"))?;
    let committed = committed.replace("\r\n", "\n");
    assert_eq!(
        committed,
        codebase_report::json_schema(),
        "schema/codebase-findings-1.json is out of date: regenerate it with \
         `cargo run -p codebase-report --example generate-findings-schema > schema/codebase-findings-1.json`"
    );
    Ok(())
}
