//! Milestone J1 acceptance check, end to end: `codebase check --format sarif` and
//! `--format github` print the findings of a run in the formats of design/08. The renderers are
//! golden-tested in `codebase-report`; this proves the command line reaches them.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

struct Scratch(PathBuf);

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

/// A repository with one app that lacks the README its rule requires.
fn violating() -> Result<Scratch, Box<dyn Error>> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "codebase-formats-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(dir.join("apps/web"))?;
    let scratch = Scratch(dir.clone());
    fs::write(
        dir.join("codebase.toml"),
        "schema = 1\n\n[kinds.app]\npaths = [\"apps/*\"]\n\n[[rule]]\nid = \"apps-have-readme\"\nfor = \"kind:app\"\nrequires = [\"README.md\"]\n",
    )?;
    fs::write(
        dir.join("apps/web/package.json"),
        "{ \"name\": \"web\", \"version\": \"1.0.0\" }\n",
    )?;
    git(&dir, &["init", "-q"])?;
    git(&dir, &["add", "-A"])?;
    git(&dir, &["commit", "-q", "-m", "fixture"])?;
    Ok(scratch)
}

fn check(dir: &Path, format: &str) -> Result<Output, Box<dyn Error>> {
    Ok(Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(["check", "--today", "2026-11-23", "--format", format])
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?)
}

#[test]
fn github_annotations() -> Test {
    let repo = violating()?;
    let output = check(&repo.0, "github")?;
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "::error file=apps/web/README.md,title=CBK-0310 apps-have-readme::`apps/web` is missing `README.md`%0Afix: create the file `apps/web/README.md`\n"
    );
    Ok(())
}

#[test]
fn sarif_validates_and_names_the_rule_and_the_file() -> Test {
    let repo = violating()?;
    let output = check(&repo.0, "sarif")?;
    assert_eq!(output.status.code(), Some(1));
    let document: Value = serde_json::from_slice(&output.stdout)?;
    let schema: Value = serde_json::from_str(&fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/sarif/sarif-schema-2.1.0.json"),
    )?)?;
    assert!(jsonschema::validator_for(&schema)?.is_valid(&document));
    assert_eq!(
        document.pointer("/runs/0/results/0/ruleId"),
        Some(&Value::from("apps-have-readme"))
    );
    assert_eq!(
        document.pointer("/runs/0/results/0/locations/0/physicalLocation/artifactLocation/uri"),
        Some(&Value::from("apps/web/README.md"))
    );
    Ok(())
}

#[test]
fn a_conform_repository_gives_an_empty_github_output_and_exit_0() -> Test {
    let repo = violating()?;
    fs::write(repo.0.join("apps/web/README.md"), "# web\n")?;
    git(&repo.0, &["add", "-A"])?;
    let output = check(&repo.0, "github")?;
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty());
    Ok(())
}

#[test]
fn an_unknown_format_is_refused() -> Test {
    let repo = violating()?;
    let output = check(&repo.0, "xml")?;
    assert_eq!(output.status.code(), Some(2));
    Ok(())
}
