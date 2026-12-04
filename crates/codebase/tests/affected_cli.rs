//! Acceptance checks of MIS-0039: `codebase plan --affected --base <rev>` and `codebase run
//! --affected --base <rev>`.
//!
//! - J1: the fixture `tests/fixtures/plan/affected-repo` is made a git repository by the test
//!   (a first commit on `main`, then a change on the branch `feature`, committed or left in
//!   the index, the working tree or as an untracked file), and the plan of each case equals
//!   `tests/expect/plan/affected-<case>.{json,txt}` byte for byte. The commit ids are not in
//!   the goldens: the test checks that `merge_base` and `head` are the real ones and replaces
//!   them with `<merge-base>` and `<head>`. The JSON validates against
//!   `schema/codebase-plan-1.json`.
//! - J2: a `--depth 1` clone (`file://`) without the base, then with both tips but not their
//!   merge base: CBK-0701, exit 4, the fixes named, no task started; after `git fetch
//!   --unshallow`, the plan. An unknown revision: CBK-0702, exit 2; unrelated histories:
//!   CBK-0703, exit 4; `--affected` and `--base` alone: exit 2.
//! - J3, end to end: repositories generated as for `crates/codebase-plan/tests/
//!   affected_property.rs`, the base committed on `main` and the head committed (or staged)
//!   on `feature` with real `git`: the JSON of the binary equals the pure function's.

#[path = "support/run_fixture.rs"]
mod run_fixture;

#[path = "../../codebase-plan/tests/support/generate.rs"]
mod generate;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A temporary directory removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "cb-aff-{name}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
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

/// `git` in `dir`, with the configuration of the test only: never the machine's.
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
            "-c",
            "protocol.file.allow=always",
        ])
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z");
    command
}

/// Whether `git` can be started: the tests that need it are skipped otherwise.
fn has_git() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn git(dir: &Path, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = git_command(dir).args(args).output()?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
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
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn code(output: &Output) -> i32 {
    output.status.code().unwrap_or(-1)
}

fn expected(file: &str) -> Result<String, Box<dyn Error>> {
    let path = root().join("tests/expect/plan").join(file);
    fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()).into())
}

fn valid(text: &str) -> Result<bool, Box<dyn Error>> {
    let schema: Value = serde_json::from_str(&fs::read_to_string(
        root().join("schema/codebase-plan-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    Ok(validator.is_valid(&serde_json::from_str::<Value>(text)?))
}

/// Writes `text` to `file` of the repository, making its directory.
fn write(repo: &Path, file: &str, text: &str) -> Test {
    let path = repo.join(file);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, text)?;
    Ok(())
}

/// Replaces `from` by `to` in `file` of the repository.
fn replace(repo: &Path, file: &str, from: &str, to: &str) -> Test {
    let path = repo.join(file);
    let text = fs::read_to_string(&path)?;
    if !text.contains(from) {
        return Err(format!("{file} has no {from:?}").into());
    }
    fs::write(&path, text.replace(from, to))?;
    Ok(())
}

fn commit_all(repo: &Path, message: &str) -> Test {
    git(repo, &["add", "-A"])?;
    git(repo, &["commit", "-q", "-m", message])?;
    Ok(())
}

/// The fixture as a git repository: its layer locked, one commit on `main`, then the branch
/// `feature` checked out.
fn repository() -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("repo")?;
    copy_tree(
        &root().join("tests/fixtures/plan/affected-repo"),
        scratch.path(),
    )?;
    git(scratch.path(), &["init", "-q"])?;
    let output = codebase(scratch.path(), &["lock"])?;
    if code(&output) != 0 {
        return Err(format!("codebase lock: {}", err(&output)).into());
    }
    commit_all(scratch.path(), "fixture")?;
    git(scratch.path(), &["checkout", "-q", "-b", "feature"])?;
    Ok(scratch)
}

/// The output of `plan --affected` with the ids of the merge base and of `HEAD` checked and
/// replaced by placeholders.
fn normalised(text: &str, merge_base: &str, head: &str) -> Result<String, Box<dyn Error>> {
    let mut found_merge_base = false;
    let mut found_head = false;
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        let shown = if let Some(rest) = line.strip_prefix(&format!("affected since {merge_base} ("))
        {
            found_merge_base = true;
            found_head = true;
            format!("affected since <merge-base> ({rest}")
        } else if line == format!("    \"merge_base\": \"{merge_base}\",\n") {
            found_merge_base = true;
            "    \"merge_base\": \"<merge-base>\",\n".to_owned()
        } else if line == format!("    \"head\": \"{head}\",\n") {
            found_head = true;
            "    \"head\": \"<head>\",\n".to_owned()
        } else {
            line.to_owned()
        };
        out.push_str(&shown);
    }
    if !(found_merge_base && found_head) {
        return Err(format!("no merge base {merge_base} or head {head} in:\n{text}").into());
    }
    Ok(out)
}

/// Runs `codebase plan <targets> --affected --base <base>` in both formats and compares them
/// with the goldens of `case`.
fn check_case(repo: &Path, case: &str, base: &str, targets: &[&str]) -> Test {
    let merge_base = git(repo, &["merge-base", base, "HEAD"])?;
    let head = git(repo, &["rev-parse", "HEAD"])?;
    for (format, extension) in [("text", "txt"), ("json", "json")] {
        let mut args = vec!["plan"];
        args.extend_from_slice(targets);
        args.extend_from_slice(&["--affected", "--base", base, "--format", format]);
        let output = codebase(repo, &args)?;
        assert_eq!(code(&output), 0, "{case}: {}", err(&output));
        assert!(err(&output).is_empty(), "{case}: {}", err(&output));
        let text = out(&output);
        assert!(!text.contains('\r'), "{case}: a CR in the output");
        if format == "json" {
            assert!(valid(&text)?, "{case}: the JSON is not valid:\n{text}");
        }
        let shown = normalised(&text, &merge_base, &head)?;
        let file = format!("affected-{case}.{extension}");
        assert_eq!(shown, expected(&file)?, "{case}: {file}");
    }
    Ok(())
}

/// Every task of the fixture.
const ALL: [&str; 6] = ["build", "test", "lint", "bundle", "docs", "check"];

// ------------------------------------------------- J1: the goldens

/// A change matched by a project-relative input (`src/**` of `packages/lib`): its tasks with
/// inputs that match, the tasks with no inputs and those with an entry the matcher does not
/// read, the dependants of `packages/lib` (`apps/web`) by the project edges, and
/// `packages/core#build`, which `packages/lib#build` needs, planned with no reason.
#[test]
fn a_project_input() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    replace(repo.path(), "packages/lib/src/index.ts", "1", "2")?;
    commit_all(repo.path(), "lib")?;
    check_case(repo.path(), "input", "main", &ALL)
}

/// A change matched by a root input (`/shared/config.json`) of every `build`: the `test` of
/// each project is affected only because it needs its `build`. `docs` matches nothing.
#[test]
fn a_root_input_and_needs() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    write(repo.path(), "shared/config.json", "{ \"level\": 2 }\n")?;
    commit_all(repo.path(), "config")?;
    check_case(repo.path(), "root-input", "main", &["test", "docs"])
}

/// A change that matches no input of the tasks that have inputs: only the tasks with an
/// unsupported entry (`^:outputs`) are affected.
#[test]
fn a_change_that_matches_no_input() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    write(repo.path(), "apps/site/notes.md", "More notes.\n")?;
    commit_all(repo.path(), "notes")?;
    check_case(
        repo.path(),
        "no-match",
        "main",
        &["build", "test", "docs", "bundle"],
    )
}

/// A manifest of `packages/core` changed: its tasks (`manifest`), and the tasks of the projects
/// that depend on it, directly (`packages/lib`) or not (`apps/web`).
#[test]
fn a_manifest() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    replace(
        repo.path(),
        "packages/core/package.json",
        "\"version\": \"1.0.0\"",
        "\"version\": \"1.1.0\"",
    )?;
    commit_all(repo.path(), "core")?;
    check_case(repo.path(), "manifest", "main", &["build", "docs"])
}

/// The npm lockfile changed: every task of an npm project, none of the Cargo project.
#[test]
fn a_lockfile() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    replace(
        repo.path(),
        "package-lock.json",
        "\"packages\": {}",
        "\"packages\": { \"\": {} }",
    )?;
    commit_all(repo.path(), "lock")?;
    check_case(repo.path(), "lockfile", "main", &["build"])
}

/// A change in `crates/engine` reaches `apps/web#docs` through `depends_on` alone: the task
/// needs nothing. `apps/site#docs` is not affected.
#[test]
fn a_dependency_project_through_depends_on() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    write(
        repo.path(),
        "crates/engine/src/lib.rs",
        "pub fn engine() -> u8 { 1 }\n",
    )?;
    commit_all(repo.path(), "engine")?;
    check_case(repo.path(), "depends-on", "main", &["docs"])
}

/// A change of `codebase.toml` only: a new `run`, a new task and an override. The tasks whose
/// resolved definition did not change are not affected.
#[test]
fn a_definition() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    replace(
        repo.path(),
        "codebase.toml",
        "run = \"docs\"",
        "run = \"docs --strict\"",
    )?;
    let path = repo.path().join("codebase.toml");
    let mut text = fs::read_to_string(&path)?;
    text.push_str(
        "\n[tasks.fmt]\nfor = \"kind:package\"\nrun = \"fmt\"\ninputs = [\"src/**\"]\n\n[project.\"apps/site\".tasks.test]\nrun = \"test-site\"\n",
    );
    fs::write(&path, text)?;
    commit_all(repo.path(), "definition")?;
    check_case(repo.path(), "definition", "main", &["docs", "fmt", "test"])
}

/// The pin of the layer changed (`[[layer]]` of `codebase.lock`): every task, with the reason.
#[test]
fn a_layer_pin() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    replace(
        repo.path(),
        "layer/rules/checks/rule.toml",
        "run = \"check\"",
        "run = \"check --all\"",
    )?;
    let output = codebase(repo.path(), &["lock"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    commit_all(repo.path(), "layer")?;
    check_case(repo.path(), "layer", "main", &["docs", "check"])
}

/// A manifest of `tools/` and the `[[tool]]` entries of `codebase.lock`: global, every task.
#[test]
fn the_tools_and_the_lock_are_global() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    write(repo.path(), "tools/node.toml", "name = \"node\"\n")?;
    commit_all(repo.path(), "tools")?;
    check_case(repo.path(), "tools", "main", &["docs"])?;

    let repo = repository()?;
    let path = repo.path().join("codebase.lock");
    let mut text = fs::read_to_string(&path)?;
    text.push_str(&format!(
        "\n[[tool]]\nname = \"node\"\nversion = \"22.0.0\"\nmanifest = \"sha256:{}\"\n",
        "0".repeat(64)
    ));
    fs::write(&path, text)?;
    commit_all(repo.path(), "lock tools")?;
    check_case(repo.path(), "lock-tools", "main", &["docs"])?;

    let repo = repository()?;
    write(repo.path(), "ci.env", "MODE=release\n")?;
    commit_all(repo.path(), "env")?;
    check_case(repo.path(), "env-file", "main", &["docs"])
}

/// A change in the index, one in the working tree only and an untracked file, with nothing
/// committed since the base: each counts.
#[test]
fn the_index_the_working_tree_and_untracked_files() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    replace(repo.path(), "packages/core/src/index.ts", "1", "3")?;
    git(repo.path(), &["add", "packages/core/src/index.ts"])?;
    write(repo.path(), "apps/web/docs/guide.md", "# Guide, edited\n")?;
    write(repo.path(), "apps/site/docs/new.md", "# New\n")?;
    check_case(repo.path(), "worktree", "main", &["docs", "check"])
}

/// A rename is its old and its new path.
#[test]
fn a_rename_is_both_paths() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    git(
        repo.path(),
        &["mv", "apps/site/notes.md", "apps/web/docs/notes.md"],
    )?;
    commit_all(repo.path(), "move")?;
    check_case(repo.path(), "rename", "main", &["docs"])
}

/// A base given by a sha, and the base on another line of history than `HEAD`: the change is
/// read from the merge base, not from the base.
#[test]
fn a_sha_and_a_base_that_moved_on() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    write(repo.path(), "apps/web/docs/guide.md", "# Guide 2\n")?;
    commit_all(repo.path(), "guide")?;
    git(repo.path(), &["checkout", "-q", "main"])?;
    write(repo.path(), "apps/site/docs/main.md", "# Main\n")?;
    commit_all(repo.path(), "main moves on")?;
    let tip = git(repo.path(), &["rev-parse", "HEAD"])?;
    git(repo.path(), &["checkout", "-q", "feature"])?;
    // `apps/site/docs/main.md` is a change of `main` only: not in the change of `feature`.
    let merge_base = git(repo.path(), &["merge-base", "main", "HEAD"])?;
    assert_ne!(merge_base, tip);
    let output = codebase(repo.path(), &["plan", "docs", "--affected", "--base", &tip])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let text = normalised(&out(&output), &merge_base, "")?;
    assert_eq!(
        text.replace(&tip, "<tip>"),
        "affected since <merge-base> (<tip>): 1 changed paths\napps/web#docs  affected by input apps/web/docs/guide.md\n"
    );
    Ok(())
}

/// A workflow as the target: its built-in step stays when a path changed.
#[test]
fn a_workflow() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    write(
        repo.path(),
        "packages/core/test/core.test.ts",
        "test(\"core 2\");\n",
    )?;
    commit_all(repo.path(), "test")?;
    check_case(repo.path(), "workflow", "main", &["ci"])
}

/// No change at all: an empty plan, exit 0, and no built-in step.
#[test]
fn no_change() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    check_case(repo.path(), "none", "main", &["ci"])
}

/// Without `--affected`, the plan of the same targets is the plan of every task: the affected
/// plan is a part of it, in the same order.
#[test]
fn the_affected_plan_is_a_part_of_the_plan() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository()?;
    replace(repo.path(), "packages/lib/src/index.ts", "1", "2")?;
    commit_all(repo.path(), "lib")?;
    let ids = |args: &[&str]| -> Result<Vec<String>, Box<dyn Error>> {
        let output = codebase(repo.path(), args)?;
        assert_eq!(code(&output), 0, "{}", err(&output));
        let json: Value = serde_json::from_str(&out(&output))?;
        Ok(json["tasks"]
            .as_array()
            .ok_or("no tasks")?
            .iter()
            .filter_map(|t| t["id"].as_str().map(str::to_owned))
            .collect())
    };
    let mut all = vec!["plan"];
    all.extend_from_slice(&ALL);
    all.extend_from_slice(&["--format", "json"]);
    let full = ids(&all)?;
    all.extend_from_slice(&["--affected", "--base", "main"]);
    let affected = ids(&all)?;
    assert!(affected.len() < full.len());
    let kept: Vec<String> = full
        .iter()
        .filter(|id| affected.contains(id))
        .cloned()
        .collect();
    assert_eq!(kept, affected);
    // The plain plan has no `affected` and no `affected_by`.
    let output = codebase(repo.path(), &["plan", "build", "--format", "json"])?;
    assert!(!out(&output).contains("affected"), "{}", out(&output));
    Ok(())
}

/// `codebase run --affected` runs exactly the tasks of the plan: the summary's lines.
#[test]
fn run_affected_runs_the_planned_tasks() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"src/**\"]\nneeds = [\"^build\"]\n",
        run_fixture::fx("write:built.txt")
    );
    let repo = run_fixture::RunRepo::new("affected", &contract, &["a", "b", "c"])?;
    // `b` depends on `a`.
    repo.write(
        "packages/b/package.json",
        "{\n  \"name\": \"b\",\n  \"version\": \"1.0.0\",\n  \"dependencies\": { \"a\": \"workspace:*\" }\n}\n",
    )?;
    repo.write(".gitignore", "built.txt\n")?;
    git(&repo.dir, &["add", "-A"])?;
    git(&repo.dir, &["commit", "-q", "-m", "edge"])?;
    git(&repo.dir, &["checkout", "-q", "-b", "feature"])?;
    repo.write("packages/b/src/x.ts", "x\n")?;
    git(&repo.dir, &["add", "-A"])?;
    git(&repo.dir, &["commit", "-q", "-m", "b"])?;
    let output = repo.run(&["run", "build", "--affected", "--base", "main"], &[])?;
    let stdout = run_fixture::out(&output);
    assert_eq!(code(&output), 0, "{stdout}{}", run_fixture::err(&output));
    // `b` changed and needs `a`: both run, `c` does not. The summary's lines, not the tasks'.
    let states: Vec<String> = stdout
        .lines()
        .filter(|line| !line.contains(" |"))
        .map(|line| {
            let mut words = line.split_whitespace();
            format!(
                "{} {}",
                words.next().unwrap_or_default(),
                words.next().unwrap_or_default()
            )
        })
        .collect();
    assert_eq!(
        states,
        ["ok packages/a#build", "ok packages/b#build", "2 tasks:"],
        "{stdout}"
    );
    assert!(repo.project_file("a", "built.txt").exists());
    assert!(repo.project_file("b", "built.txt").exists());
    assert!(!repo.project_file("c", "built.txt").exists());

    // No change since `HEAD`: no task, exit 0.
    let output = repo.run(&["run", "build", "--affected", "--base", "HEAD"], &[])?;
    let stdout = run_fixture::out(&output);
    assert_eq!(code(&output), 0, "{stdout}{}", run_fixture::err(&output));
    assert!(stdout.starts_with("0 tasks:"), "{stdout}");
    Ok(())
}

// ------------------------------------------------- J2: shallow clones and bad revisions

/// A `file://` URL of a directory, which `git clone --depth` honours (a plain path ignores
/// it), on every system.
fn file_url(dir: &Path) -> String {
    let path = dir.to_string_lossy().replace('\\', "/");
    if path.starts_with('/') {
        format!("file://{path}")
    } else {
        format!("file:///{path}")
    }
}

/// A repository of the projects `a` and `b`, whose task `build` writes `built.txt`: `main`, then
/// `feature` with a change of `packages/a`, then one more commit on `main`, so that the merge
/// base is neither tip.
fn diverged() -> Result<run_fixture::RunRepo, Box<dyn Error>> {
    let contract = format!(
        "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = '''{}'''\ninputs = [\"src/**\"]\n",
        run_fixture::fx("write:built.txt")
    );
    let repo = run_fixture::RunRepo::new("shallow", &contract, &["a", "b"])?;
    repo.write(".gitignore", "built.txt\n")?;
    commit_all(&repo.dir, "ignore")?;
    git(&repo.dir, &["checkout", "-q", "-b", "feature"])?;
    repo.write("packages/a/src/x.ts", "x\n")?;
    commit_all(&repo.dir, "a")?;
    git(&repo.dir, &["checkout", "-q", "main"])?;
    repo.write("packages/b/notes.md", "notes\n")?;
    commit_all(&repo.dir, "main moves on")?;
    git(&repo.dir, &["checkout", "-q", "feature"])?;
    Ok(repo)
}

/// `codebase <args>` in `dir`, with the store home of `repo`.
fn in_dir(
    repo: &run_fixture::RunRepo,
    dir: &Path,
    args: &[&str],
) -> Result<Output, Box<dyn Error>> {
    Ok(repo.command(args, &[]).current_dir(dir).output()?)
}

/// The shallow error: exit 4, CBK-0701 with the fixes, nothing on stdout, and for `run` no task
/// started (no `built.txt`).
fn assert_shallow(repo: &run_fixture::RunRepo, clone: &Path, base: &str, what: &str) -> Test {
    for command in ["plan", "run"] {
        let output = in_dir(
            repo,
            clone,
            &[command, "build", "--affected", "--base", base],
        )?;
        let stderr = run_fixture::err(&output);
        assert_eq!(code(&output), 4, "{command}: {stderr}");
        assert!(
            stderr.contains(&format!("error[CBK-0701]: `--base {base}`: {what}")),
            "{command}: {stderr}"
        );
        assert!(stderr.contains("`fetch-depth: 0`"), "{stderr}");
        assert!(stderr.contains("`git fetch --unshallow`"), "{stderr}");
        assert!(out(&output).is_empty(), "{command}: {}", out(&output));
        for project in ["a", "b"] {
            assert!(
                !clone
                    .join("packages")
                    .join(project)
                    .join("built.txt")
                    .exists(),
                "{command} started a task"
            );
        }
    }
    Ok(())
}

#[test]
fn a_shallow_clone_without_the_base_then_without_the_merge_base_then_unshallowed() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = diverged()?;
    let clone = repo.root.join("clone");
    git(
        &repo.root,
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            "--branch",
            "feature",
            &file_url(&repo.dir),
            "clone",
        ],
    )?;
    assert_eq!(
        git(&clone, &["rev-parse", "--is-shallow-repository"])?,
        "true"
    );
    // The base is not in the clone.
    assert_shallow(
        &repo,
        &clone,
        "origin/main",
        "this shallow clone does not have the revision",
    )?;
    // Both tips, not their merge base.
    git(
        &clone,
        &[
            "fetch",
            "-q",
            "--depth",
            "1",
            "origin",
            "main:refs/remotes/origin/main",
        ],
    )?;
    assert_shallow(
        &repo,
        &clone,
        "origin/main",
        "this shallow clone does not have the merge base of the revision and `HEAD`",
    )?;
    // The whole history: the plan, and `run` runs it.
    git(&clone, &["fetch", "-q", "--unshallow"])?;
    let output = in_dir(
        &repo,
        &clone,
        &["plan", "build", "--affected", "--base", "origin/main"],
    )?;
    assert_eq!(code(&output), 0, "{}", run_fixture::err(&output));
    let merge_base = git(&clone, &["merge-base", "origin/main", "HEAD"])?;
    assert_eq!(
        normalised(&out(&output), &merge_base, "")?,
        "affected since <merge-base> (origin/main): 1 changed paths\npackages/a#build  affected by input packages/a/src/x.ts\n"
    );
    let output = in_dir(
        &repo,
        &clone,
        &["run", "build", "--affected", "--base", "origin/main"],
    )?;
    assert_eq!(code(&output), 0, "{}", run_fixture::err(&output));
    assert!(clone.join("packages/a/built.txt").exists());
    assert!(!clone.join("packages/b/built.txt").exists());
    Ok(())
}

#[test]
fn an_unknown_revision_exits_2() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = diverged()?;
    for command in ["plan", "run"] {
        for (base, shown) in [
            ("nope", "nope"),
            ("-x", "-x"),
            ("ma\u{1b}[31min", "ma\\u{1b}[31min"),
        ] {
            // `--base=-x`: a revision that starts with `-` reaches Codebase, never `git`.
            let option = format!("--base={base}");
            let output = repo.run(&[command, "build", "--affected", &option], &[])?;
            let stderr = run_fixture::err(&output);
            assert_eq!(code(&output), 2, "{command} {base}: {stderr}");
            assert!(
                stderr.contains(&format!(
                    "error[CBK-0702]: `--base {shown}` names no commit of this repository"
                )),
                "{stderr}"
            );
            assert!(!stderr.contains('\u{1b}'), "{stderr}");
            assert!(out(&output).is_empty());
        }
    }
    assert!(!repo.project_file("a", "built.txt").exists());
    Ok(())
}

#[test]
fn unrelated_histories_exit_4() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = diverged()?;
    git(&repo.dir, &["checkout", "-q", "--orphan", "other"])?;
    commit_all(&repo.dir, "other")?;
    git(&repo.dir, &["checkout", "-q", "feature"])?;
    for command in ["plan", "run"] {
        let output = repo.run(&[command, "build", "--affected", "--base", "other"], &[])?;
        let stderr = run_fixture::err(&output);
        assert_eq!(code(&output), 4, "{command}: {stderr}");
        assert!(
            stderr.contains("error[CBK-0703]: `--base other` and `HEAD` have no common ancestor"),
            "{stderr}"
        );
        assert!(out(&output).is_empty());
    }
    assert!(!repo.project_file("a", "built.txt").exists());
    Ok(())
}

#[test]
fn affected_and_base_go_together() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = diverged()?;
    for command in ["plan", "run"] {
        for args in [
            &[command, "build", "--affected"][..],
            &[command, "build", "--base", "main"],
        ] {
            let output = repo.run(args, &[])?;
            let stderr = run_fixture::err(&output);
            assert_eq!(code(&output), 2, "{args:?}: {stderr}");
            // The option is known and wants the other one: not an unknown argument.
            assert_eq!(
                stderr, "error: one or more required arguments were not provided\n",
                "{args:?}"
            );
            assert!(out(&output).is_empty());
        }
    }
    assert!(!repo.project_file("a", "built.txt").exists());
    Ok(())
}

// ------------------------------------------------- fix round 1, B1: a workspace in a subdirectory

/// The fixture as the workspace `ws/` of a git repository, its layer locked, one commit on
/// `main`, then `feature` checked out. With `outer`, the root of the repository has a
/// `codebase.toml` of its own (another workspace) and a file `outside.md`.
fn nested(outer: bool) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("nested")?;
    let ws = scratch.path().join("ws");
    copy_tree(&root().join("tests/fixtures/plan/affected-repo"), &ws)?;
    if outer {
        write(
            scratch.path(),
            "codebase.toml",
            "schema = 1\n\n[tasks.build]\nfor = \"*\"\nrun = \"outer\"\n",
        )?;
        write(scratch.path(), "outside.md", "outside\n")?;
    }
    git(scratch.path(), &["init", "-q"])?;
    let output = codebase(&ws, &["lock"])?;
    if code(&output) != 0 {
        return Err(format!("codebase lock: {}", err(&output)).into());
    }
    commit_all(scratch.path(), "fixture")?;
    git(scratch.path(), &["checkout", "-q", "-b", "feature"])?;
    Ok(scratch)
}

/// `codebase plan` reads a workspace in a subdirectory of the repository; `--affected` reads
/// the change and the merge base relative to that workspace: the same plan as at the root.
/// Before the fix, the changed paths kept the `ws/` of the git root (no task matched), and the
/// contract at the merge base was the root's (or none: every task).
#[test]
fn a_workspace_in_a_subdirectory() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    for outer in [true, false] {
        let repo = nested(outer)?;
        let ws = repo.path().join("ws");
        replace(&ws, "packages/lib/src/index.ts", "1", "2")?;
        commit_all(repo.path(), "lib")?;
        check_case(&ws, "input", "main", &ALL)?;
        // Uncommitted and untracked, too.
        write(&ws, "apps/web/docs/guide.md", "# Guide, edited\n")?;
        write(&ws, "apps/site/docs/new.md", "# New\n")?;
        let output = codebase(&ws, &["plan", "docs", "--affected", "--base", "main"])?;
        assert_eq!(code(&output), 0, "{}", err(&output));
        let text = out(&output);
        assert!(
            text.contains(
                "apps/web#docs  affected by dependency-project packages/lib/src/index.ts\n"
            ),
            "{text}"
        );
        assert!(
            text.contains("apps/site#docs  affected by input apps/site/docs/new.md\n"),
            "{text}"
        );
    }
    Ok(())
}

/// A change outside the workspace is a path that starts with `../`: no input of the workspace
/// matches it, but the tasks with no inputs and those with an unsupported entry are affected.
#[test]
fn a_change_outside_the_workspace() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = nested(true)?;
    let ws = repo.path().join("ws");
    write(repo.path(), "outside.md", "changed\n")?;
    write(repo.path(), "new-outside.md", "new\n")?;
    let output = codebase(
        &ws,
        &[
            "plan",
            "lint",
            "bundle",
            "docs",
            "--affected",
            "--base",
            "main",
        ],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        out(&output).lines().skip(1).collect::<Vec<_>>(),
        [
            "apps/site#bundle  affected by unsupported-input ^:outputs",
            "apps/web#bundle  affected by unsupported-input ^:outputs",
            "packages/core#lint  affected by no-inputs ../new-outside.md (+1)",
            "packages/lib#lint  affected by no-inputs ../new-outside.md (+1)",
        ]
    );
    let output = codebase(
        &ws,
        &[
            "plan",
            "lint",
            "--affected",
            "--base",
            "main",
            "--format",
            "json",
        ],
    )?;
    let json: Value = serde_json::from_str(&out(&output))?;
    assert_eq!(
        json["affected"]["changed"],
        serde_json::json!(["../new-outside.md", "../outside.md"])
    );
    Ok(())
}

// ------------------------------------------------- J3: the binary is the pure function

/// The number of generated repositories compared.
const GENERATED: usize = 30;

/// Writes the state `files` in `dir`, removing the files of `before` it does not have.
fn write_state(dir: &Path, before: &generate::Files, files: &generate::Files) -> Test {
    for path in before.keys().filter(|p| !files.contains_key(*p)) {
        fs::remove_file(dir.join(path))?;
    }
    for (path, bytes) in files {
        let target = dir.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(target, bytes)?;
    }
    Ok(())
}

/// The JSON of the pure function, and the targets it planned.
type PureJson = (String, Vec<String>);

/// The JSON the pure function gives for a generated case, or `None` when the head cannot be
/// planned (the case is skipped, as in the property).
fn pure_json(
    case: &generate::Case,
    merge_base: &str,
    head_id: &str,
) -> Result<Option<PureJson>, Box<dyn Error>> {
    let head = generate::Side::new(&case.head)?;
    let head_sources = head.sources();
    let head_repository = head.repository(&head_sources);
    let Ok(tasks) = codebase_plan::resolve(&head_repository) else {
        return Ok(None);
    };
    let targets = generate::task_names(&tasks);
    let target_refs: Vec<&str> = targets.iter().map(String::as_str).collect();
    let base = generate::Side::new(&case.base)?;
    let base_sources = base.sources();
    let changed = generate::changed(&case.base, &case.head);
    let change = codebase_plan::Change {
        base: "main",
        merge_base,
        head: head_id,
        changed: &changed,
    };
    let Ok(plan) = codebase_plan::plan_affected(
        &head_repository,
        &codebase_plan::Base::Repository(base.repository(&base_sources)),
        &change,
        &target_refs,
    ) else {
        return Ok(None);
    };
    Ok(Some((plan.to_json(), targets)))
}

#[test]
fn the_binary_gives_the_pure_function_s_plan_on_generated_repositories() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let mut compared = 0;
    let mut seed = 100_000;
    while compared < GENERATED && seed < 100_400 {
        let case = generate::case(seed);
        seed += 1;
        // Is the head plannable at all? The ids are not known yet: placeholders.
        if pure_json(&case, "m", "h")?.is_none() {
            continue;
        }
        let repo = Scratch::new("gen")?;
        git(repo.path(), &["init", "-q"])?;
        write_state(repo.path(), &generate::Files::new(), &case.base)?;
        commit_all(repo.path(), "base")?;
        git(repo.path(), &["checkout", "-q", "-b", "feature"])?;
        write_state(repo.path(), &case.base, &case.head)?;
        // Half the cases committed, half staged only.
        git(repo.path(), &["add", "-A"])?;
        if seed % 2 == 0 {
            git(
                repo.path(),
                &["commit", "-q", "--allow-empty", "-m", "head"],
            )?;
        }
        let merge_base = git(repo.path(), &["rev-parse", "main"])?;
        let head_id = git(repo.path(), &["rev-parse", "HEAD"])?;
        let Some((expected_json, targets)) = pure_json(&case, &merge_base, &head_id)? else {
            continue;
        };
        let mut args = vec!["plan"];
        args.extend(targets.iter().map(String::as_str));
        args.extend_from_slice(&["--affected", "--base", "main", "--format", "json"]);
        let output = codebase(repo.path(), &args)?;
        assert_eq!(code(&output), 0, "seed {}: {}", case.seed, err(&output));
        assert_eq!(out(&output), expected_json, "seed {}", case.seed);
        assert!(valid(&out(&output))?, "seed {}", case.seed);
        compared += 1;
    }
    assert_eq!(compared, GENERATED, "only {compared} plannable cases");
    Ok(())
}

// ------------------------------------------------- J4: the documents and the help

#[test]
fn the_options_are_in_the_documents() -> Test {
    // The binary is built without clap's `help` feature: no command prints a `--help`. The
    // options' help strings are in `main.rs`; the documents are checked here.
    let plan = fs::read_to_string(root().join("docs/plan.md"))?;
    for needed in [
        "## Affected tasks",
        "--affected --base <rev>",
        "never a subset",
        "The working tree is always included",
        "`--include-uncommitted`",
        "no pruning of lockfile entries",
        "`^:outputs`",
        "Environment values are not seen",
        "`affected_by`",
        "`fetch-depth: 0`",
    ] {
        assert!(plan.contains(needed), "docs/plan.md does not say {needed}");
    }
    for doc in ["docs/run.md", "docs/cli.md"] {
        let text = fs::read_to_string(root().join(doc))?;
        for needed in ["--affected --base <rev>", "the tasks they need"] {
            assert!(text.contains(needed), "{doc} does not say {needed}");
        }
    }
    Ok(())
}
