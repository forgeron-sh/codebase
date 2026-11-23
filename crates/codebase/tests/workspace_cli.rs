//! Milestone J3 acceptance check: `codebase workspace --json` exposes the model.
//!
//! The command runs in a real git repository built in a temporary directory from the
//! fixtures of `tests/fixtures/model/`. The output is the model of what git tracks (the
//! index), is byte-identical from one run to the next, and validates against
//! `schema/codebase-workspace-1.json`. Errors follow the error standard of DEC-0039 with
//! the exit codes of design/03 section 6: 2 contract invalid, 1 manifest unreadable,
//! 4 environment (no git repository).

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

/// A temporary directory removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-j3-{name}-{}-{}",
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

fn copy_tree(from: &Path, to: &Path) -> Result<(), Box<dyn Error>> {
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

/// Runs git in `dir` with a configuration that does not depend on the machine.
fn git(dir: &Path, args: &[&str]) -> Result<(), Box<dyn Error>> {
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

/// A committed git repository holding a fixture.
fn repository(fixture: &str) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new(fixture)?;
    copy_tree(
        &root().join("tests/fixtures/model").join(fixture),
        &scratch.0,
    )?;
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

fn json(output: &Output) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_slice(&output.stdout)?)
}

fn schema() -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        root().join("schema/codebase-workspace-1.json"),
    )?)?)
}

fn expected(fixture: &str) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        root()
            .join("tests/fixtures/model")
            .join(fixture)
            .join("expected.json"),
    )?)?)
}

#[test]
fn the_json_is_byte_identical_across_two_runs() -> Test {
    for fixture in ["npm-workspace", "cargo-workspace", "mixed", "unclassified"] {
        let repo = repository(fixture)?;
        let first = codebase(&repo.0, &["workspace", "--json"])?;
        let second = codebase(&repo.0, &["workspace", "--json"])?;
        assert_eq!(first.status.code(), Some(0), "{fixture}");
        assert!(first.stderr.is_empty(), "{fixture}");
        assert!(!first.stdout.is_empty(), "{fixture}");
        assert_eq!(first.stdout, second.stdout, "{fixture}");
        assert!(
            !first.stdout.contains(&b'\r'),
            "{fixture}: no CR in the output"
        );
        assert!(first.stdout.ends_with(b"}\n"), "{fixture}");
    }
    Ok(())
}

#[test]
fn the_json_validates_against_the_committed_schema() -> Test {
    let validator = jsonschema::validator_for(&schema()?)?;
    for fixture in ["npm-workspace", "cargo-workspace", "mixed", "unclassified"] {
        let repo = repository(fixture)?;
        let output = codebase(&repo.0, &["workspace", "--json"])?;
        let instance = json(&output)?;
        let errors: Vec<String> = validator
            .iter_errors(&instance)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{fixture}: {errors:?}");
        assert_eq!(
            instance.get("schema").and_then(Value::as_str),
            Some("codebase-workspace/1")
        );
    }
    Ok(())
}

#[test]
fn the_schema_is_not_vacuous() -> Test {
    let validator = jsonschema::validator_for(&schema()?)?;
    let repo = repository("mixed")?;
    let good = json(&codebase(&repo.0, &["workspace", "--json"])?)?;
    assert!(validator.is_valid(&good));
    let mut extra = good.clone();
    extra["surprise"] = Value::Bool(true);
    assert!(!validator.is_valid(&extra), "unknown keys are refused");
    let mut wrong = good.clone();
    wrong["schema"] = Value::String("codebase-workspace/2".to_owned());
    assert!(!validator.is_valid(&wrong), "the schema name is checked");
    let mut bad_scope = good;
    bad_scope["edges"][0]["scope"] = Value::String("sometimes".to_owned());
    assert!(!validator.is_valid(&bad_scope), "scopes are an enumeration");
    Ok(())
}

#[test]
fn the_committed_schema_is_the_generated_one() -> Test {
    let committed = fs::read_to_string(root().join("schema/codebase-workspace-1.json"))?;
    // Git may check the file out with CRLF line endings on Windows.
    let committed = committed.replace("\r\n", "\n");
    assert_eq!(
        committed,
        codebase_model::json_schema(),
        "schema/codebase-workspace-1.json is out of date: regenerate it with \
         `cargo run -p codebase-model --example generate-workspace-schema > schema/codebase-workspace-1.json`"
    );
    Ok(())
}

#[test]
fn the_command_prints_the_model_of_the_fixture() -> Test {
    for fixture in ["npm-workspace", "cargo-workspace", "mixed"] {
        let repo = repository(fixture)?;
        let output = codebase(&repo.0, &["workspace", "--json"])?;
        assert_eq!(json(&output)?, expected(fixture)?, "{fixture}");
    }
    Ok(())
}

#[test]
fn only_what_git_tracks_is_in_the_model() -> Test {
    let repo = repository("npm-workspace")?;
    // An untracked package and an ignored one are not part of the repository.
    fs::create_dir_all(repo.0.join("packages/untracked"))?;
    fs::write(
        repo.0.join("packages/untracked/package.json"),
        "{\"name\":\"@acme/untracked\",\"version\":\"1.0.0\"}",
    )?;
    fs::write(repo.0.join(".gitignore"), "packages/ignored-too/\n")?;
    fs::create_dir_all(repo.0.join("packages/ignored-too"))?;
    fs::write(
        repo.0.join("packages/ignored-too/package.json"),
        "{\"name\":\"@acme/ignored-too\",\"version\":\"1.0.0\"}",
    )?;
    let output = codebase(&repo.0, &["workspace", "--json"])?;
    assert_eq!(json(&output)?, expected("npm-workspace")?);
    // Staging it makes it part of the model.
    git(&repo.0, &["add", "packages/untracked"])?;
    let output = codebase(&repo.0, &["workspace", "--json"])?;
    let text = String::from_utf8(output.stdout)?;
    assert!(text.contains("packages/untracked"), "{text}");
    assert!(!text.contains("ignored-too"), "{text}");
    Ok(())
}

#[test]
fn without_json_the_command_prints_a_readable_summary() -> Test {
    let repo = repository("mixed")?;
    let output = codebase(&repo.0, &["workspace"])?;
    assert_eq!(output.status.code(), Some(0));
    let text = String::from_utf8(output.stdout)?;
    assert!(text.contains("packages/web"), "{text}");
    assert!(
        text.contains("packages/web -> packages/blueprint"),
        "{text}"
    );
    assert!(!text.trim_start().starts_with('{'), "{text}");
    Ok(())
}

#[test]
fn a_directory_that_is_not_a_repository_is_an_environment_error() -> Test {
    let scratch = Scratch::new("no-repository")?;
    fs::write(scratch.0.join("codebase.toml"), "schema = 1\n")?;
    // The ceiling keeps git from finding a repository above the temporary directory.
    let output = Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(["workspace", "--json"])
        .current_dir(&scratch.0)
        .env("GIT_CEILING_DIRECTORIES", &scratch.0)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    assert_eq!(output.status.code(), Some(4));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.starts_with("error[CBK-0203]"), "{stderr}");
    Ok(())
}

#[test]
fn a_missing_contract_is_cbk_0100() -> Test {
    let repo = repository("npm-workspace")?;
    git(&repo.0, &["rm", "-q", "codebase.toml"])?;
    let output = codebase(&repo.0, &["workspace", "--json"])?;
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.starts_with("error[CBK-0100]"), "{stderr}");
    Ok(())
}

#[test]
fn an_invalid_contract_exits_two() -> Test {
    let repo = repository("overlapping-kinds")?;
    let output = codebase(&repo.0, &["workspace", "--json"])?;
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.starts_with("error[CBK-0103]"), "{stderr}");
    assert!(stderr.contains("--> codebase.toml:"), "{stderr}");
    Ok(())
}

#[test]
fn a_depends_on_naming_no_project_exits_two_with_the_line_of_the_contract() -> Test {
    let repo = repository("mixed")?;
    let path = repo.0.join("codebase.toml");
    let text = fs::read_to_string(&path)?.replace("crates:fg-blueprint", "crates:nothing");
    fs::write(&path, text)?;
    let output = codebase(&repo.0, &["workspace", "--json"])?;
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.starts_with("error[CBK-0201]"), "{stderr}");
    assert!(stderr.contains("--> codebase.toml:14:"), "{stderr}");
    assert!(
        stderr.contains("depends_on = [\"crates:nothing\"]"),
        "{stderr}"
    );
    Ok(())
}

#[test]
fn an_unreadable_manifest_exits_one_naming_the_file() -> Test {
    let repo = repository("npm-workspace")?;
    fs::write(repo.0.join("apps/web/package.json"), "{\n  \"name\": \n}\n")?;
    git(&repo.0, &["add", "-A"])?;
    let output = codebase(&repo.0, &["workspace", "--json"])?;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr)?;
    let first = stderr.lines().next().ok_or("no output")?;
    assert!(first.starts_with("error[CBK-0200]"), "{stderr}");
    assert!(first.contains("apps/web/package.json"), "{stderr}");
    assert!(stderr.contains("= fix: "), "{stderr}");
    Ok(())
}
