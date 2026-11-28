//! Milestone J3 acceptance check (MIS-0025): `codebase plan <target>... [--format text|json]`.
//!
//! The command runs in a git repository made in a temporary directory from a fixture of
//! `tests/fixtures/plan/`. The expected outputs are written by hand in `tests/expect/plan/`;
//! the JSON validates against `schema/codebase-plan-1.json`, which is the generated one. Exit
//! codes: 0 a plan, 1 a plan error (a cycle, an unknown task), 2 an invalid contract. The
//! command writes nothing.

use std::collections::BTreeMap;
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
            "cb-plan-{name}-{}-{}",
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

fn git_command(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command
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
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
}

/// Whether `git` can be started: the tests that need it are skipped otherwise.
fn has_git() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn git(dir: &Path, args: &[&str]) -> Test {
    let output = git_command(dir).args(args).output()?;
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
        &root().join("tests/fixtures/plan").join(fixture),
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

/// Every file under `dir` but `.git`, with its bytes.
fn snapshot(dir: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>, Box<dyn Error>> {
    fn walk(
        root: &Path,
        dir: &Path,
        out: &mut BTreeMap<PathBuf, Vec<u8>>,
    ) -> Result<(), Box<dyn Error>> {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out)?;
            } else {
                out.insert(path.strip_prefix(root)?.to_path_buf(), fs::read(&path)?);
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

/// Runs `codebase plan` and checks that it wrote nothing.
fn plan(dir: &Path, args: &[&str]) -> Result<Output, Box<dyn Error>> {
    let before = snapshot(dir)?;
    let mut all = vec!["plan"];
    all.extend_from_slice(args);
    let output = codebase(dir, &all)?;
    assert_eq!(
        snapshot(dir)?,
        before,
        "codebase plan wrote in the repository"
    );
    let status = git_command(dir).args(["status", "--porcelain"]).output()?;
    assert!(
        status.stdout.is_empty(),
        "git status: {}",
        String::from_utf8_lossy(&status.stdout)
    );
    Ok(output)
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn code(output: &Output) -> i32 {
    output.status.code().unwrap_or(-1)
}

fn expected(file: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        root().join("tests/expect/plan").join(file),
    )?)
}

fn schema() -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        root().join("schema/codebase-plan-1.json"),
    )?)?)
}

fn valid(text: &str) -> Result<bool, Box<dyn Error>> {
    let validator = jsonschema::validator_for(&schema()?)?;
    Ok(validator.is_valid(&serde_json::from_str::<Value>(text)?))
}

#[test]
fn plan_of_a_name_in_text_and_json() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("graph")?;
    let output = plan(&repo.0, &["test"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(out(&output), expected("cli-test.txt")?);
    assert!(err(&output).is_empty(), "{}", err(&output));

    let output = plan(&repo.0, &["test", "--format", "json"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let text = out(&output);
    assert_eq!(text, expected("cli-test.json")?);
    assert!(valid(&text)?);
    // `--format text` is the default.
    let output = plan(&repo.0, &["test", "--format", "text"])?;
    assert_eq!(out(&output), expected("cli-test.txt")?);
    Ok(())
}

#[test]
fn a_cycle_exits_1_with_its_path() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("cycle-two")?;
    let output = plan(&repo.0, &["build"])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    assert!(out(&output).is_empty());
    assert_eq!(err(&output), expected("cycle-two.txt")?);
    let output = plan(&repo.0, &["build", "--format", "json"])?;
    assert_eq!(code(&output), 1);
    assert!(out(&output).is_empty());
    Ok(())
}

#[test]
fn an_unknown_task_and_an_unknown_project_exit_1_and_are_both_reported() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("graph")?;
    let output = plan(&repo.0, &["nothing", "packages/zzz#build"])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    let stderr = err(&output);
    assert!(stderr.contains("error[CBK-0522]: target `nothing` selects no task"));
    assert!(stderr.contains("error[CBK-0518]: target `packages/zzz#build`"));
    assert!(stderr.ends_with("error: 2 problems\n"), "{stderr}");
    Ok(())
}

#[test]
fn an_invalid_contract_exits_2() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("graph")?;
    let contract = repo.0.join("codebase.toml");
    let text = fs::read_to_string(&contract)?;
    fs::write(&contract, text.replace("[tasks.build]", "[tasks.build"))?;
    git(&repo.0, &["commit", "-q", "-am", "break"])?;
    let output = plan(&repo.0, &["test"])?;
    assert_eq!(code(&output), 2, "stderr: {}", err(&output));
    assert!(err(&output).contains("error[CBK-0101]"), "{}", err(&output));
    assert!(out(&output).is_empty());
    Ok(())
}

/// A task given by a layer of `extends`: it is in the plan, and its fields name the layer.
#[test]
fn a_task_of_a_layer_is_planned_with_the_provenance_of_the_layer() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("cli-layered")?;
    let output = codebase(&repo.0, &["lock"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    git(&repo.0, &["add", "-A"])?;
    git(&repo.0, &["commit", "-q", "-m", "lock"])?;
    let output = plan(&repo.0, &["check", "--format", "json"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let text = out(&output);
    assert!(valid(&text)?);
    let json: Value = serde_json::from_str(&text)?;
    let task = &json["tasks"][0];
    assert_eq!(task["id"], "packages/a#check");
    assert_eq!(task["command"]["run"], "check-all");
    assert_eq!(task["inputs"], serde_json::json!(["a/**", "b/**"]));
    let layer =
        serde_json::json!({"file": "rules/checks/rule.toml", "layer": "path:layer", "line": 6});
    assert_eq!(task["provenance"]["run"], serde_json::json!([layer]));
    assert_eq!(
        task["provenance"]["inputs"],
        serde_json::json!([
            {"file": "rules/checks/rule.toml", "layer": "path:layer", "line": 7},
            {"file": "codebase.toml", "line": 5},
        ])
    );
    Ok(())
}

#[test]
fn the_committed_schema_is_the_generated_one() -> Test {
    let committed = fs::read_to_string(root().join("schema/codebase-plan-1.json"))?;
    assert_eq!(
        committed,
        codebase_plan::json_schema(),
        "schema/codebase-plan-1.json is out of date: regenerate it with \
         `cargo run -p codebase-plan --example generate-plan-schema > schema/codebase-plan-1.json`"
    );
    Ok(())
}

#[test]
fn every_code_of_the_plan_follows_the_last_and_is_described_once_in_docs_plan() -> Test {
    let number = |code: &str| -> usize {
        code.strip_prefix("CBK-")
            .and_then(|digits| digits.parse().ok())
            .unwrap_or_default()
    };
    let first = codebase_plan::codes::ALL
        .first()
        .map_or(0, |code| number(code));
    assert_eq!(first, 517, "the first free code after CBK-0516 (MIS-0023)");
    for (index, code) in codebase_plan::codes::ALL.iter().enumerate() {
        assert_eq!(number(code), first + index, "{code}");
    }
    let docs = fs::read_to_string(root().join("docs/plan.md"))?;
    let lines: Vec<&str> = docs.lines().filter(|l| l.starts_with("- CBK-")).collect();
    assert_eq!(lines.len(), codebase_plan::codes::ALL.len(), "{lines:#?}");
    for code in codebase_plan::codes::ALL {
        let count = lines
            .iter()
            .filter(|line| line.starts_with(&format!("- {code}: ")))
            .count();
        assert_eq!(
            count, 1,
            "{code} is described {count} times in docs/plan.md"
        );
    }
    Ok(())
}
