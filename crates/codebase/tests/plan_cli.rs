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
    // The plan's codes from CBK-0517, the first free code after CBK-0516 (MIS-0023), then
    // those of the long-running checks from CBK-0680 (MIS-0120), then those of `--affected`
    // from CBK-0701, the first of the `07xx` range of `design/10` section 4 (MIS-0039); each
    // range without a gap.
    let first = codebase_plan::codes::ALL
        .iter()
        .take_while(|code| number(code) < 600)
        .count();
    let second = codebase_plan::codes::ALL
        .iter()
        .take_while(|code| number(code) < 700)
        .count()
        - first;
    assert_eq!(
        codebase_plan::codes::ALL.first().copied(),
        Some("CBK-0517"),
        "the first free code after CBK-0516 (MIS-0023)"
    );
    assert_eq!(second, 5, "CBK-0680 to CBK-0684 (MIS-0120)");
    for (index, code) in codebase_plan::codes::ALL.iter().enumerate() {
        let expected = if index < first {
            517 + index
        } else if index < first + second {
            680 + index - first
        } else {
            701 + index - first - second
        };
        assert_eq!(number(code), expected, "{code}");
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

// ------------------------------------------------- MIS-0028 J1: selectors too deep

/// The depth limit of a selector: levels of `!` and `(` (MIS-0028).
const SELECTOR_LIMIT: usize = 64;

/// The deepest selector of the tests. On Windows a command line is at most 32 767
/// characters, so the command-line case is shorter there; it still overflowed the stack
/// before MIS-0028 (10 000 levels already did on a 1 MiB main thread).
const DEEP: usize = 50_000;
const DEEP_ARGUMENT: usize = if cfg!(windows) { 30_000 } else { DEEP };

fn nots(levels: usize) -> String {
    format!("{}kind:app", "!".repeat(levels))
}

fn parens(levels: usize) -> String {
    format!("{}kind:app{}", "(".repeat(levels), ")".repeat(levels))
}

/// The selectors that must be refused, with the depth of the deepest of the tests.
fn too_deep(deep: usize) -> Vec<String> {
    vec![
        nots(deep),
        "(".repeat(deep),
        nots(SELECTOR_LIMIT + 1),
        parens(SELECTOR_LIMIT + 1),
    ]
}

/// The output of a selector too deep: the code and exit status of `short`, the output of a
/// selector that is wrong in another way at the same place, and the limit named.
fn same_as(short: &Output, deep: &Output, code: &str) {
    assert_eq!(
        deep.status.code(),
        short.status.code(),
        "a selector too deep exits like any wrong selector (and never aborts): {}",
        err(deep)
    );
    assert!(
        err(short).contains(&format!("error[{code}]")),
        "{}",
        err(short)
    );
    assert!(
        err(deep).contains(&format!("error[{code}]")),
        "{}",
        err(deep)
    );
    assert!(
        err(deep).contains(&format!("limit of {SELECTOR_LIMIT} levels")),
        "{}",
        err(deep)
    );
    assert!(out(deep).is_empty());
}

#[test]
fn a_selector_too_deep_on_the_command_line_is_an_error_not_an_abort() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("graph")?;
    let short = plan(&repo.0, &["kind:app &#build"])?;
    assert_eq!(code(&short), 1, "stderr: {}", err(&short));
    for selector in too_deep(DEEP_ARGUMENT) {
        let deep = plan(&repo.0, &[&format!("{selector}#build")])?;
        same_as(&short, &deep, "CBK-0520");
    }
    for selector in [nots(SELECTOR_LIMIT), parens(SELECTOR_LIMIT)] {
        let output = plan(&repo.0, &[&format!("{selector}#build")])?;
        assert_eq!(code(&output), 0, "at the limit: {}", err(&output));
    }
    Ok(())
}

/// Replaces `from` by `to` in `file` of the repository and commits.
fn edit(repo: &Path, file: &str, from: &str, to: &str) -> Test {
    let path = repo.join(file);
    let text = fs::read_to_string(&path)?;
    assert!(text.contains(from), "{file} has no {from}");
    fs::write(&path, text.replace(from, to))?;
    git(repo, &["commit", "-q", "-am", "edit"])
}

#[test]
fn a_task_selector_too_deep_is_an_error_not_an_abort() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let original = "for = \"kind:package\"";
    let repo = repository("graph")?;
    edit(
        &repo.0,
        "codebase.toml",
        original,
        "for = \"kind:package &\"",
    )?;
    let short = plan(&repo.0, &["test"])?;
    assert_eq!(code(&short), 1, "stderr: {}", err(&short));
    for selector in too_deep(DEEP) {
        let repo = repository("graph")?;
        edit(
            &repo.0,
            "codebase.toml",
            original,
            &format!("for = \"{selector}\""),
        )?;
        let deep = plan(&repo.0, &["test"])?;
        same_as(&short, &deep, "CBK-0520");
        assert!(
            err(&deep).contains("--> codebase.toml:16"),
            "{}",
            err(&deep)
        );
    }
    let repo = repository("graph")?;
    let at_limit = format!(
        "{}kind:package{}",
        "(".repeat(SELECTOR_LIMIT),
        ")".repeat(SELECTOR_LIMIT)
    );
    edit(
        &repo.0,
        "codebase.toml",
        original,
        &format!("for = \"{at_limit}\""),
    )?;
    let output = plan(&repo.0, &["test"])?;
    assert_eq!(code(&output), 0, "at the limit: {}", err(&output));
    assert_eq!(out(&output), expected("cli-test.txt")?);
    Ok(())
}

#[test]
fn a_selector_too_deep_in_a_layer_is_an_error_not_an_abort() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let layered = |selector: &str| -> Result<Scratch, Box<dyn Error>> {
        let repo = repository("cli-layered")?;
        edit(
            &repo.0,
            "layer/rules/checks/rule.toml",
            "for = \"*\"",
            &format!("for = \"{selector}\""),
        )?;
        let output = codebase(&repo.0, &["lock"])?;
        assert_eq!(code(&output), 0, "stderr: {}", err(&output));
        git(&repo.0, &["add", "-A"])?;
        git(&repo.0, &["commit", "-q", "-m", "lock"])?;
        Ok(repo)
    };
    let repo = layered("* &")?;
    let short = plan(&repo.0, &["check"])?;
    assert_eq!(code(&short), 1, "stderr: {}", err(&short));
    for selector in too_deep(DEEP) {
        let repo = layered(&selector)?;
        let deep = plan(&repo.0, &["check"])?;
        same_as(&short, &deep, "CBK-0520");
        assert!(
            err(&deep).contains("rules/checks/rule.toml"),
            "{}",
            err(&deep)
        );
    }
    Ok(())
}

/// `[[rule]] for` through `codebase check`: exit 2 and CBK-0300, as any wrong selector of
/// a rule.
#[test]
fn a_rule_selector_too_deep_is_an_invalid_contract_not_an_abort() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let rule = |selector: &str| -> Result<Scratch, Box<dyn Error>> {
        let repo = repository("graph")?;
        let path = repo.0.join("codebase.toml");
        let mut text = fs::read_to_string(&path)?;
        text.push_str(&format!(
            "\n[[rule]]\nid = \"x\"\nfor = \"{selector}\"\nrequires = [\"package.json\"]\n"
        ));
        fs::write(&path, text)?;
        git(&repo.0, &["commit", "-q", "-am", "rule"])?;
        Ok(repo)
    };
    let repo = rule("kind:app &")?;
    let short = codebase(&repo.0, &["check", "--format", "json"])?;
    assert_eq!(code(&short), 2, "stderr: {}", err(&short));
    for selector in too_deep(DEEP) {
        let repo = rule(&selector)?;
        let deep = codebase(&repo.0, &["check", "--format", "json"])?;
        same_as(&short, &deep, "CBK-0300");
    }
    let repo = rule(&nots(SELECTOR_LIMIT))?;
    let output = codebase(&repo.0, &["check", "--format", "json"])?;
    assert_eq!(code(&output), 0, "at the limit: {}", err(&output));
    Ok(())
}

// ------------------------------------------------- MIS-0033 J1: workflows

/// `codebase plan <workflow>`: the union of its steps, as one graph. Before MIS-0033 a
/// workflow was read as a task name: `check` selected no task (CBK-0522, exit 1).
#[test]
fn a_workflow_is_planned_as_the_union_of_its_steps() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("workflow")?;
    let output = plan(&repo.0, &["check"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(out(&output), expected("workflow-check.txt")?);
    assert!(err(&output).is_empty(), "{}", err(&output));

    let output = plan(&repo.0, &["ci"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(out(&output), expected("workflow-ci.txt")?);

    // The JSON validates against the committed schema and names the steps of each task.
    let output = plan(&repo.0, &["check", "ci", "--format", "json"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let text = out(&output);
    assert!(valid(&text)?, "{text}");
    let json: Value = serde_json::from_str(&text)?;
    assert_eq!(json["targets"], serde_json::json!(["check", "ci"]));
    let tasks = json["tasks"].as_array().ok_or("no tasks")?;
    let lint = tasks
        .iter()
        .find(|t| t["id"] == "lib#lint")
        .ok_or("no lib#lint")?;
    assert_eq!(
        lint["workflow_steps"],
        serde_json::json!([
            {"workflow": "check", "position": 1, "step": "lint"},
            {"workflow": "check", "position": 4, "step": "lib#lint"},
        ])
    );
    assert_eq!(
        json["builtins"],
        serde_json::json!([{
            "id": "codebase:check",
            "workflow_steps": [{"workflow": "ci", "position": 1, "step": "codebase:check"}],
        }])
    );
    // Each task once.
    let mut ids: Vec<&str> = tasks.iter().filter_map(|t| t["id"].as_str()).collect();
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count);
    Ok(())
}

#[test]
fn workflows_and_tasks_mix_on_the_command_line() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("workflow")?;
    let output = plan(&repo.0, &["ci", "lint"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(
        out(&output),
        "codebase:check\napp#lint\nlib#build\nlib#lint\nui#build  needs lib#build\nui#lint\nui#test  needs ui#build\n"
    );
    Ok(())
}

/// MIS-0033 J3: the code of the workflows is a code of the contract, described once in
/// `docs/plan.md` (outside its list of the plan's own codes), and the three documents say what
/// a workflow does not support yet.
#[test]
fn the_workflows_are_documented() -> Test {
    let plan_doc = fs::read_to_string(root().join("docs/plan.md"))?;
    let code = codebase_model::contract::codes::WORKFLOW;
    let described = plan_doc
        .lines()
        .filter(|line| line.starts_with(&format!("{code}: ")))
        .count();
    assert_eq!(described, 1, "{code} is described {described} times");
    for doc in ["docs/plan.md", "docs/run.md", "docs/cli.md"] {
        let text = fs::read_to_string(root().join(doc))?;
        for needed in [
            "codebase:check",
            "`matrix`",
            "`when`",
            "`design/06` section 14",
        ] {
            assert!(text.contains(needed), "{doc} does not say {needed}");
        }
    }
    Ok(())
}

/// MIS-0035 K3: a consumer of the plan JSON learns that the built-in steps are under
/// `builtins`, not `tasks`, and that running a plan means running both.
#[test]
fn the_plan_json_tells_consumers_to_run_the_builtins_too() -> Test {
    let docs = fs::read_to_string(root().join("docs/plan.md"))?;
    for needed in [
        "The built-in steps are listed under `builtins`, not under `tasks`",
        "a consumer that runs a plan must run both",
    ] {
        assert!(docs.contains(needed), "docs/plan.md does not say: {needed}");
    }
    Ok(())
}

/// Appends `more` to the contract of the repository and commits.
fn append(repo: &Path, more: &str) -> Test {
    let path = repo.join("codebase.toml");
    let mut text = fs::read_to_string(&path)?;
    text.push_str(more);
    fs::write(&path, text)?;
    git(repo, &["commit", "-q", "-am", "append"])
}

/// A step that selects nothing: the error of its target, with the workflow, the step's
/// position and where it is written.
#[test]
fn a_step_that_selects_nothing_exits_1_with_the_step() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("workflow")?;
    append(
        &repo.0,
        "\n[workflows.bad]\nsteps = [\"lint\",\n  \"nothing\"]\n",
    )?;
    let output = plan(&repo.0, &["bad"])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    let stderr = err(&output);
    assert!(
        stderr.contains(
            "error[CBK-0522]: workflow `bad`, step 2 (`nothing`): target `nothing` selects no task"
        ),
        "{stderr}"
    );
    assert!(stderr.contains("  --> codebase.toml:32\n"), "{stderr}");
    assert!(out(&output).is_empty());
    Ok(())
}

/// The problems a contract alone shows are contract errors: CBK-0539, exit 2, for
/// `codebase plan` whatever its targets and for `codebase check`.
#[test]
fn the_problems_of_a_workflow_are_contract_errors() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let cases = [
        ("\n[workflows.empty]\n", "workflow `empty` has no steps", 30),
        (
            "\n[workflows.lint]\nsteps = [\"build\"]\n",
            "workflow `lint` has the name of a task",
            30,
        ),
        (
            "\n[workflows.all]\nsteps = [\"check\"]\n",
            "workflow `all`, step 1 (`check`) names a workflow",
            31,
        ),
        (
            "\n[workflows.other]\nsteps = [\"codebase:lock\"]\n",
            "workflow `other`, step 1 (`codebase:lock`) is no built-in step; the built-ins are `codebase:check`",
            31,
        ),
    ];
    for (more, what, line) in cases {
        let repo = repository("workflow")?;
        append(&repo.0, more)?;
        for args in [&["plan", "build"][..], &["check"]] {
            let output = codebase(&repo.0, args)?;
            assert_eq!(code(&output), 2, "{args:?} {more}: {}", err(&output));
            let shown = format!("{}{}", out(&output), err(&output));
            assert!(
                shown.contains(&format!("error[CBK-0539]: {what}")),
                "{args:?}: {shown}"
            );
            assert!(
                shown.contains(&format!("--> codebase.toml:{line}:")),
                "{args:?}: {shown}"
            );
        }
    }
    Ok(())
}

// ------------------------------------------------- MIS-0035 J1: the merged contract

/// Writes `files` (path, text) in the repository, locks its layers and commits.
fn rewrite(repo: &Path, files: &[(&str, &str)]) -> Test {
    for (path, text) in files {
        fs::write(repo.join(path), text)?;
    }
    let output = codebase(repo, &["lock"])?;
    assert_eq!(code(&output), 0, "codebase lock: {}", err(&output));
    git(repo, &["add", "-A"])?;
    git(repo, &["commit", "-q", "-m", "lock"])
}

const RULE: &str = "layer/rules/flow/rule.toml";

/// A case of the merged contract: its name, the files written over the fixture (path, text),
/// what the error says and where.
type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str, &'a str);

/// A workflow problem that only the merge of the layers of `extends` with the repository's
/// contract shows is a contract error: `codebase check` reports it with CBK-0539, exit 2, and
/// the text and line of the workflow or step, as `codebase plan` does; `codebase plan` and
/// `codebase run` meet it in the same loading of the contract, with the same exit code. Before
/// MIS-0035 `codebase check` passed (exit 0) and `codebase plan` refused the plan with exit 1.
#[test]
fn a_workflow_problem_of_the_merged_contract_is_a_contract_error() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let task_check = "schema = 1\n\n[tasks.check]\nfor = \"*\"\nrun = \"check\"\n";
    let cases: [Case<'_>; 3] = [
        // The layer's workflow `check`, the repository's task `check`: the fixture as it is.
        (
            "layer workflow, repository task",
            &[],
            "workflow `check` has the name of a task",
            "  --> rules/flow/rule.toml:8 (layer path:layer)\n",
        ),
        // The reverse: the layer's task `check`, the repository's workflow `check`.
        (
            "layer task, repository workflow",
            &[
                (RULE, task_check),
                (
                    "codebase.toml",
                    "schema = 1\nextends = [\"path:layer\"]\n\n[tasks.lint]\nfor = \"*\"\nrun = \"lint\"\n\n[workflows.check]\nsteps = [\"lint\"]\n",
                ),
            ],
            "workflow `check` has the name of a task",
            "  --> codebase.toml:8\n",
        ),
        // A step of the layer's workflow that names a workflow of the repository: the line of
        // the step in the layer.
        (
            "layer step names a repository workflow",
            &[
                (
                    RULE,
                    "schema = 1\n\n[tasks.lint]\nfor = \"*\"\nrun = \"lint\"\n\n[workflows.ci]\nsteps = [\n  \"lint\",\n  \"all\",\n]\n",
                ),
                (
                    "codebase.toml",
                    "schema = 1\nextends = [\"path:layer\"]\n\n[workflows.all]\nsteps = [\"lint\"]\n",
                ),
            ],
            "workflow `ci`, step 2 (`all`) names a workflow",
            "  --> rules/flow/rule.toml:10 (layer path:layer)\n",
        ),
    ];
    for (case, files, what, origin) in cases {
        let repo = repository("workflow-layered")?;
        rewrite(&repo.0, files)?;
        for args in [&["check"][..], &["plan", "lint"], &["run", "lint"]] {
            let output = codebase(&repo.0, args)?;
            let stderr = err(&output);
            assert_eq!(code(&output), 2, "{case}, {args:?}: {stderr}");
            assert!(
                stderr.contains(&format!("error[CBK-0539]: {what}\n{origin}")),
                "{case}, {args:?}: {stderr}"
            );
            assert!(
                stderr.contains("   = docs: https://"),
                "{case}, {args:?}: {stderr}"
            );
            assert!(
                out(&output).is_empty(),
                "{case}, {args:?}: {}",
                out(&output)
            );
        }
    }
    Ok(())
}

/// A merged contract with a workflow and no problem is unchanged: `codebase check` passes, and
/// the workflow of the layer is planned.
#[test]
fn a_valid_merged_contract_with_a_workflow_passes_check() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("workflow-layered")?;
    rewrite(
        &repo.0,
        &[(
            "codebase.toml",
            "schema = 1\nextends = [\"path:layer\"]\n\n[tasks.verify]\nfor = \"*\"\nrun = \"verify\"\n",
        )],
    )?;
    let output = codebase(&repo.0, &["check"])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    assert!(err(&output).is_empty(), "{}", err(&output));
    let output = plan(&repo.0, &["check"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(out(&output), "packages/a#lint\n");
    Ok(())
}

/// MIS-0041 J3: `reports` is carried by the plan JSON when a task sets it, and the JSON still
/// validates; a task without it has no `reports` key.
#[test]
fn the_plan_json_carries_reports_when_set() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("graph")?;
    let contract = fs::read_to_string(repo.0.join("codebase.toml"))?.replace("\r\n", "\n");
    rewrite(
        &repo.0,
        &[(
            "codebase.toml",
            &format!(
                "{contract}\n[project.\"packages/lib\".tasks.codegen]\nreports = [\"junit:reports/*.xml\"]\n"
            ),
        )],
    )?;
    let output = plan(&repo.0, &["codegen", "--format", "json"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let text = out(&output);
    assert!(valid(&text)?, "{text}");
    let value: Value = serde_json::from_str(&text)?;
    let tasks = value["tasks"].as_array().ok_or("no tasks")?;
    let with: Vec<&Value> = tasks
        .iter()
        .filter(|t| t.get("reports").is_some())
        .collect();
    assert_eq!(with.len(), 1, "{text}");
    assert_eq!(with[0]["id"], "packages/lib#codegen");
    assert_eq!(
        with[0]["reports"],
        serde_json::json!(["junit:reports/*.xml"])
    );
    Ok(())
}

/// MIS-0041 J3: a `reports` entry the contract refuses is a contract error, CBK-0560, exit 2,
/// through `codebase check` and through `codebase plan`.
#[test]
fn a_refused_reports_entry_is_a_contract_error() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("graph")?;
    let contract = fs::read_to_string(repo.0.join("codebase.toml"))?.replace("\r\n", "\n");
    for entry in ["xunit:x", "junit:", "junit:/abs", "junit:../x"] {
        fs::write(
            repo.0.join("codebase.toml"),
            format!(
                "{contract}\n[project.\"packages/lib\".tasks.codegen]\nreports = [\"{entry}\"]\n"
            ),
        )?;
        for command in [&["check"][..], &["plan", "codegen"]] {
            let output = codebase(&repo.0, command)?;
            assert_eq!(
                code(&output),
                2,
                "{entry} {command:?}: {}{}",
                out(&output),
                err(&output)
            );
            assert!(
                err(&output).contains("CBK-0560"),
                "{entry} {command:?}: {}",
                err(&output)
            );
        }
    }
    Ok(())
}

// ------------------------------------------------- MIS-0120: long-running tasks

#[test]
fn a_plan_with_a_service_shows_ready_when_and_interactive_and_passes_the_checks() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("long-running")?;
    let output = plan(&repo.0, &["web", "shell", "--format", "json"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let json: Value = serde_json::from_str(&out(&output))?;
    let tasks = json
        .get("tasks")
        .and_then(Value::as_array)
        .ok_or("no tasks")?;
    let task = |id: &str| -> Result<&Value, Box<dyn Error>> {
        tasks
            .iter()
            .find(|t| t.get("id").and_then(Value::as_str) == Some(id))
            .ok_or_else(|| format!("no task {id}").into())
    };
    let dev = task("packages/a#dev")?;
    assert_eq!(dev.get("persistent"), Some(&Value::Bool(true)));
    assert_eq!(
        dev.get("ready_when"),
        Some(&serde_json::json!({ "port": 3000, "log": "listening", "timeout": "30s" }))
    );
    assert_eq!(
        task("packages/b#shell")?.get("interactive"),
        Some(&Value::Bool(true))
    );
    // Not stated: absent.
    assert!(task("packages/b#web")?.get("interactive").is_none());
    assert!(valid(&out(&output))?);
    Ok(())
}

#[test]
fn the_long_running_checks_exit_1_with_a_code_the_task_and_the_fix() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("long-running-bad")?;
    // Only `up` is asked for: every task of the plan is checked all the same.
    let output = plan(&repo.0, &["up"])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    assert!(out(&output).is_empty());
    let stderr = err(&output);
    for (code, task) in [
        ("CBK-0680", "packages/a#plain"),
        ("CBK-0682", "packages/b#web"),
        ("CBK-0683", "packages/a#svc"),
        ("CBK-0684", "packages/b#shell"),
    ] {
        let line = stderr
            .lines()
            .find(|l| l.starts_with(&format!("error[{code}]")))
            .ok_or_else(|| format!("no {code} in {stderr}"))?;
        assert!(line.contains(&format!("`{task}`")), "{line}");
        assert_eq!(
            stderr.matches(&format!("error[{code}]")).count(),
            1,
            "{stderr}"
        );
    }
    assert!(stderr.contains("fix: "), "{stderr}");
    assert!(stderr.ends_with("error: 4 problems\n"), "{stderr}");
    Ok(())
}

#[test]
fn a_ready_when_the_contract_refuses_exits_2_and_the_string_form_names_the_table() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("long-running")?;
    let contract = repo.0.join("codebase.toml");
    let text = fs::read_to_string(&contract)?;
    fs::write(
        &contract,
        text.replace(
            r#"{ port = 3000, log = "listening", timeout = "30s" }"#,
            r#""listening""#,
        ),
    )?;
    let output = codebase(&repo.0, &["plan", "web"])?;
    assert_eq!(code(&output), 2, "stderr: {}", err(&output));
    let stderr = err(&output);
    assert!(stderr.contains("CBK-0108"), "{stderr}");
    assert!(stderr.contains("table"), "{stderr}");
    assert!(stderr.contains("port"), "{stderr}");
    Ok(())
}

/// MIS-0120 R4: the docs say that the cache is on by default and document the new fields.
#[test]
fn the_docs_say_the_cache_is_on_and_document_the_long_running_fields() -> Test {
    let run = fs::read_to_string(root().join("docs/run.md"))?;
    let plan = fs::read_to_string(root().join("docs/plan.md"))?;
    for (name, doc) in [("docs/run.md", &run), ("docs/plan.md", &plan)] {
        assert!(!doc.contains("off unless"), "{name} says the cache is off");
    }
    assert!(run.contains("on by default (DEC-0066"), "docs/run.md");
    assert!(plan.contains("`--no-cache` or `[cache] enabled = false`"));
    for needed in ["`ready_when`", "`interactive`", "`port`", "`log`", "`http`"] {
        assert!(plan.contains(needed), "docs/plan.md lacks {needed}");
    }
    for needed in ["`ready_when`", "`interactive`", "Long-running tasks"] {
        assert!(run.contains(needed), "docs/run.md lacks {needed}");
    }
    Ok(())
}
