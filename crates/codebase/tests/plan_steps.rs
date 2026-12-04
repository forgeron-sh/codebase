//! MIS-0050 J1 and J2 at the command line: workflow steps as tables with `needs` (DEC-0057).
//! The contract problems of the steps are exit 2 from every command that loads the contract,
//! each with its code and the line of the step; `codebase plan` shows the steps, byte for byte
//! as `tests/expect/plan/steps-*` say; a workflow of strings plans as it did.
//!
//! Each case runs in a git repository made in a temporary directory from a fixture of
//! `tests/fixtures/plan/`.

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
            "cb-st-{name}-{}-{}",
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

/// A committed repository holding a fixture, its `codebase.toml` replaced by `contract` when
/// given.
fn repository(fixture: &str, contract: Option<&str>) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new(fixture)?;
    copy_tree(
        &root().join("tests/fixtures/plan").join(fixture),
        &scratch.0,
    )?;
    if let Some(contract) = contract {
        fs::write(scratch.0.join("codebase.toml"), contract)?;
    }
    git(&scratch.0, &["init", "-q"])?;
    git(&scratch.0, &["add", "-A"])?;
    git(&scratch.0, &["commit", "-q", "-m", "fixture"])?;
    Ok(scratch)
}

fn codebase(dir: &Path, args: &[&str]) -> Result<Output, Box<dyn Error>> {
    Ok(Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(args)
        .current_dir(dir)
        .env("CODEBASE_OFFLINE", "1")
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
    Ok(fs::read_to_string(root().join("tests/expect/plan").join(file))?.replace("\r\n", "\n"))
}

fn valid(text: &str) -> Result<bool, Box<dyn Error>> {
    let schema: Value = serde_json::from_str(&fs::read_to_string(
        root().join("schema/codebase-plan-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    Ok(validator.is_valid(&serde_json::from_str::<Value>(text)?))
}

// ------------------------------------------------------------------ J1: the contract

const HEAD: &str = "schema = 1\n\n[kinds.package]\npaths = [\"app\", \"lib\"]\n\n[tasks.fmt]\nfor = \"*\"\nrun = \"fmt\"\n\n[tasks.test]\nfor = \"*\"\nrun = \"test\"\n\n";

/// The workflow problems of the steps: the contract, the code, the first line of the message
/// and the line of the step. `HEAD` is 12 lines, so the workflow table is on line 14.
const PROBLEMS: [(&str, &str, &str, u32); 7] = [
    (
        "[workflows.check]\nsteps = [{ id = \"a b\", targets = [\"fmt\"] }]\n",
        "CBK-0566",
        "workflow `check`, step 1 (`a b`) has an id that is not valid",
        15,
    ),
    (
        "[workflows.check]\nsteps = [\n  { id = \"a\", targets = [\"fmt\"] },\n  { id = \"a\", targets = [\"test\"] },\n]\n",
        "CBK-0567",
        "workflow `check`, step 2 (`a`) has the id of step 1, which comes first",
        17,
    ),
    (
        "[workflows.check]\nsteps = [\"fmt\", { id = \"g\", targets = [], needs = [\"lint\"] }]\n",
        "CBK-0568",
        "workflow `check`, step 2 (`g`) needs `lint`, which is no step of workflow `check`",
        15,
    ),
    (
        "[workflows.check]\nsteps = [{ id = \"fmt\", needs = [\"fmt\"] }]\n",
        "CBK-0569",
        "workflow `check`, step 1 (`fmt`) needs itself",
        15,
    ),
    (
        "[workflows.check]\nsteps = [\n  { id = \"a\", targets = [\"fmt\"], needs = [\"b\"] },\n  { id = \"b\", targets = [\"test\"], needs = [\"a\"] },\n]\n",
        "CBK-0570",
        "workflow `check`, step 1 (`a`) needs `b`, in a cycle of steps: a -> b -> a",
        16,
    ),
    (
        "[workflows.check]\nsteps = [\"fmt\", { id = \"g\", targets = [] }]\n",
        "CBK-0571",
        "workflow `check`, step 2 (`g`) is a gate (`targets = []`) that needs nothing",
        15,
    ),
    (
        "[workflows.check]\nsteps = [{ id = \"g\", targets = [\"fmt\", \"\"] }]\n",
        "CBK-0572",
        "workflow `check`, step 1 (`g`) has an empty entry in `targets`",
        15,
    ),
];

/// Every problem of the steps is a contract error, exit 2, with its own code and the line of
/// the step, from `codebase check` and from the commands that load the contract: `plan`, `run`
/// and `exec` (the shared loader of MIS-0035 and MIS-0036).
#[test]
fn the_problems_of_the_steps_are_contract_errors_from_every_command() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let binary = env!("CARGO_BIN_EXE_codebase");
    for (more, code_text, what, line) in PROBLEMS {
        let repo = repository("steps-fanout", Some(&format!("{HEAD}{more}")))?;
        for args in [
            vec!["check"],
            vec!["plan", "check"],
            vec!["run", "check"],
            vec!["exec", "--", binary, "--version"],
        ] {
            let output = codebase(&repo.0, &args)?;
            let stderr = err(&output);
            assert_eq!(code(&output), 2, "{code_text}, {args:?}: {stderr}");
            assert!(
                stderr.contains(&format!("error[{code_text}]: {what}\n")),
                "{code_text}, {args:?}: {stderr}"
            );
            assert!(
                stderr.contains(&format!("--> codebase.toml:{line}:")),
                "{code_text}, {args:?} at {line}: {stderr}"
            );
            assert!(
                stderr.contains(&format!(
                    "   = docs: https://docs.codebase.invalid/e/{code_text}\n"
                )),
                "{code_text}, {args:?}: {stderr}"
            );
            assert!(out(&output).is_empty(), "{code_text}, {args:?}");
        }
    }
    Ok(())
}

/// The cycle of steps has one line per step, each at its own line, in `codebase check`.
#[test]
fn a_cycle_of_steps_has_a_line_per_step() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let contract = format!(
        "{HEAD}[workflows.check]\nsteps = [\n  {{ id = \"a\", targets = [\"fmt\"], needs = [\"c\"] }},\n  {{ id = \"b\", targets = [\"fmt\"], needs = [\"a\"] }},\n  {{ id = \"c\", targets = [\"test\"], needs = [\"b\"] }},\n]\n"
    );
    let repo = repository("steps-fanout", Some(&contract))?;
    let output = codebase(&repo.0, &["check"])?;
    let stderr = err(&output);
    assert_eq!(code(&output), 2, "{stderr}");
    assert_eq!(stderr.matches("error[CBK-0570]").count(), 3, "{stderr}");
    for (step, line) in [("a", 16), ("b", 17), ("c", 18)] {
        assert!(
            stderr.contains(&format!("(`{step}`) needs "))
                && stderr.contains(&format!("--> codebase.toml:{line}:")),
            "{step}: {stderr}"
        );
    }
    Ok(())
}

/// `matrix` and `when` are the unknown-key error, with the suggestion of the existing one.
#[test]
fn matrix_and_when_are_unknown_keys_until_mis_0051() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    for key in ["matrix", "when"] {
        let contract =
            format!("{HEAD}[workflows.check]\nsteps = [{{ id = \"fmt\", {key} = \"x\" }}]\n");
        let repo = repository("steps-fanout", Some(&contract))?;
        let output = codebase(&repo.0, &["plan", "check"])?;
        assert_eq!(code(&output), 2, "{}", err(&output));
        assert!(
            err(&output).starts_with(&format!("error[CBK-0102]: unknown key `{key}`")),
            "{}",
            err(&output)
        );
    }
    Ok(())
}

/// Across two layers: a table of the repository replaces a layer's table of the same id and
/// keeps the repository's line; a string listed again is a no-op, and a step the repository
/// does not restate keeps the layer's line.
#[test]
fn across_layers_the_steps_merge_by_id_and_keep_their_lines() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("workflow-layered", None)?;
    fs::write(
        repo.0.join("layer/rules/flow/rule.toml"),
        "schema = 1\n\n[tasks.lint]\nfor = \"*\"\nrun = \"lint\"\n\n[tasks.test]\nfor = \"*\"\nrun = \"test\"\n\n[workflows.ci]\nsteps = [\n  \"lint\",\n  { id = \"unit\", targets = [\"test\"] },\n  { id = \"done\", targets = [], needs = [\"lint\", \"unit\"] },\n]\n",
    )?;
    fs::write(
        repo.0.join("codebase.toml"),
        "schema = 1\nextends = [\"path:layer\"]\n\n[workflows.ci]\nsteps = [\n  \"lint\",\n  { id = \"unit\", targets = [\"test\"], needs = [\"lint\"] },\n]\n",
    )?;
    let output = codebase(&repo.0, &["lock"])?;
    assert_eq!(code(&output), 0, "codebase lock: {}", err(&output));
    let output = plan(&repo.0, &["ci", "--format", "json"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let json: Value = serde_json::from_str(&out(&output))?;
    let steps = json["steps"].as_array().ok_or("no steps")?;
    let shown: Vec<(String, String, u64)> = steps
        .iter()
        .map(|step| {
            (
                step["id"].as_str().unwrap_or("").to_owned(),
                step["origin"]["file"].as_str().unwrap_or("").to_owned(),
                step["origin"]["line"].as_u64().unwrap_or(0),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("lint".to_owned(), "rules/flow/rule.toml".to_owned(), 13),
            ("unit".to_owned(), "codebase.toml".to_owned(), 7),
            ("done".to_owned(), "rules/flow/rule.toml".to_owned(), 15),
        ]
    );
    // The repository's table replaced the layer's whole: it needs `lint`.
    assert_eq!(steps[1]["needs"], serde_json::json!(["lint"]));
    assert_eq!(steps[1]["origin"].get("layer"), None);
    assert_eq!(steps[0]["origin"]["layer"], "path:layer");
    Ok(())
}

/// The repository text replaces a layer's tables and needs a step only the layer defines: the
/// merged workflow is valid, so nothing is refused (B1 of the review of MIS-0050). A problem
/// that only the merge creates is still reported after it.
#[test]
fn a_repository_text_may_need_a_step_only_its_layer_defines() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let layer = "schema = 1\n\n[tasks.lint]\nfor = \"*\"\nrun = \"lint\"\n\n[tasks.test]\nfor = \"*\"\nrun = \"test\"\n\n[workflows.ci]\nsteps = [\n  \"lint\",\n  { id = \"unit\", targets = [\"test\"] },\n  { id = \"done\", targets = [], needs = [\"lint\", \"unit\"] },\n]\n";
    let repo = repository("workflow-layered", None)?;
    fs::write(repo.0.join("layer/rules/flow/rule.toml"), layer)?;
    fs::write(
        repo.0.join("codebase.toml"),
        "schema = 1\nextends = [\"path:layer\"]\n\n[workflows.ci]\nsteps = [\n  { id = \"unit\", targets = [\"test\"], needs = [\"lint\"] },\n  { id = \"done\", targets = [], needs = [\"lint\", \"unit\"] },\n]\n",
    )?;
    let output = codebase(&repo.0, &["lock"])?;
    assert_eq!(code(&output), 0, "codebase lock: {}", err(&output));
    for args in [&["check"][..], &["plan", "ci"][..]] {
        let output = codebase(&repo.0, args)?;
        assert_ne!(code(&output), 2, "{args:?}: {}", err(&output));
        assert!(!err(&output).contains("CBK-0568"), "{}", err(&output));
    }
    // A problem the merge creates: the repository removes the step the others need.
    fs::write(
        repo.0.join("codebase.toml"),
        "schema = 1\nextends = [\"path:layer\"]\n\n[workflows.ci]\nsteps = [\"!lint\"]\n",
    )?;
    let output = codebase(&repo.0, &["plan", "ci"])?;
    assert_eq!(code(&output), 2, "{}", err(&output));
    assert!(err(&output).contains("CBK-0568"), "{}", err(&output));
    Ok(())
}

/// The rules that depend on a text alone still apply to a text that has `extends` and extends a
/// workflow of its layer (B3 of the review of MIS-0050): a duplicate id, a table with the id of
/// a string step of the same text, a self need.
#[test]
fn a_text_with_extends_keeps_its_own_step_rules() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let layer = "schema = 1\n\n[tasks.lint]\nfor = \"*\"\nrun = \"lint\"\n\n[tasks.test]\nfor = \"*\"\nrun = \"test\"\n\n[workflows.ci]\nsteps = [\"lint\", { id = \"unit\", targets = [\"test\"] }]\n";
    let repo = repository("workflow-layered", None)?;
    fs::write(repo.0.join("layer/rules/flow/rule.toml"), layer)?;
    let cases = [
        (
            "CBK-0567",
            "steps = [\n  { id = \"unit\", targets = [\"test\"] },\n  { id = \"unit\", targets = [\"lint\"] },\n]\n",
        ),
        (
            "CBK-0567",
            "steps = [\"lint\", { id = \"lint\", targets = [\"lint\"] }]\n",
        ),
        (
            "CBK-0569",
            "steps = [{ id = \"unit\", targets = [\"test\"], needs = [\"unit\"] }]\n",
        ),
    ];
    for (expected, steps) in cases {
        fs::write(
            repo.0.join("codebase.toml"),
            format!("schema = 1\nextends = [\"path:layer\"]\n\n[workflows.ci]\n{steps}"),
        )?;
        let output = codebase(&repo.0, &["lock"])?;
        assert_eq!(
            code(&output),
            2,
            "{expected}: {}{}",
            out(&output),
            err(&output)
        );
        assert!(
            err(&output).contains(expected),
            "{expected}: {}",
            err(&output)
        );
    }
    Ok(())
}

// ------------------------------------------------------------------ J2: the plan

fn plan(dir: &Path, args: &[&str]) -> Result<Output, Box<dyn Error>> {
    let mut all = vec!["plan"];
    all.extend_from_slice(args);
    codebase(dir, &all)
}

/// The fixtures `steps-*` give `tests/expect/plan/steps-*.{txt,json}` byte for byte, the JSON
/// validates against the committed schema, and the plan holds no edge for the `needs` of steps.
#[test]
fn the_plan_shows_the_steps_byte_for_byte() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    for name in ["fanout", "shared", "free"] {
        let repo = repository(&format!("steps-{name}"), None)?;
        let output = plan(&repo.0, &["check"])?;
        assert_eq!(code(&output), 0, "{name}: {}", err(&output));
        assert!(err(&output).is_empty(), "{name}: {}", err(&output));
        assert_eq!(
            out(&output),
            expected(&format!("steps-{name}.txt"))?,
            "{name}"
        );
        let output = plan(&repo.0, &["check", "--format", "json"])?;
        let text = out(&output);
        assert_eq!(text, expected(&format!("steps-{name}.json"))?, "{name}");
        assert!(valid(&text)?, "{name}: {text}");
        let json: Value = serde_json::from_str(&text)?;
        assert!(json["steps"].is_array(), "{name}: steps are in the plan");
        // No edge from the tasks of a step to those of the step that needs it: the only edges
        // are the `needs` of tasks (`test` needs `build` in `free`).
        let edges = json["edges"].as_array().map_or(0, Vec::len);
        assert_eq!(edges, if name == "free" { 2 } else { 0 }, "{name}");
    }
    Ok(())
}

/// A cycle through a task and a step is a plan error, exit 1, one line per task or step with
/// the entry that makes it wait for the next and where it is written.
#[test]
fn a_cycle_through_a_task_and_a_step_is_a_plan_error() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("steps-cycle", None)?;
    let output = plan(&repo.0, &["check"])?;
    assert_eq!(code(&output), 1, "{}", out(&output));
    assert!(out(&output).is_empty(), "{}", out(&output));
    assert_eq!(err(&output), expected("steps-cycle.txt")?);
    // Without the workflow, the same tasks plan: `x` and `y` are no cycle alone.
    let output = plan(&repo.0, &["x"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    Ok(())
}

/// A workflow of strings, and a plan with no workflow, have no `steps` and no step line.
#[test]
fn a_workflow_of_strings_has_no_steps_in_its_plan() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let contract = format!("{HEAD}[workflows.check]\nsteps = [\"fmt\", \"test\"]\n");
    let repo = repository("steps-fanout", Some(&contract))?;
    let output = plan(&repo.0, &["check", "--format", "json"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let json: Value = serde_json::from_str(&out(&output))?;
    assert!(json.get("steps").is_none(), "{json}");
    let output = plan(&repo.0, &["check"])?;
    assert!(!out(&output).contains("step "), "{}", out(&output));
    Ok(())
}

/// Replaces the ids of the merge base and of `HEAD` by placeholders, checking they were there.
fn normalised(text: &str, merge_base: &str, head: &str) -> Result<String, Box<dyn Error>> {
    let mut found = false;
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        let shown = if let Some(rest) = line.strip_prefix(&format!("affected since {merge_base} ("))
        {
            found = true;
            format!("affected since <merge-base> ({rest}")
        } else if line == format!("    \"merge_base\": \"{merge_base}\",\n") {
            "    \"merge_base\": \"<merge-base>\",\n".to_owned()
        } else if line == format!("    \"head\": \"{head}\",\n") {
            "    \"head\": \"<head>\",\n".to_owned()
        } else {
            line.to_owned()
        };
        out.push_str(&shown);
    }
    if found || text.contains(merge_base) {
        Ok(out)
    } else {
        Err(format!("no merge base {merge_base} in:\n{text}").into())
    }
}

/// With `--affected`, a step left with no task is kept in the plan, marked `not_affected`; the
/// gate stays, and the step that has an affected task keeps it.
#[test]
fn a_step_left_empty_by_affected_is_kept_and_marked() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("steps-affected", None)?;
    git(&repo.0, &["checkout", "-q", "-b", "feature"])?;
    fs::write(repo.0.join("app/test/a.test.js"), "test(\"a2\");\n")?;
    git(&repo.0, &["add", "-A"])?;
    git(&repo.0, &["commit", "-q", "-m", "change"])?;
    let merge_base = git(&repo.0, &["merge-base", "main", "HEAD"])?;
    let head = git(&repo.0, &["rev-parse", "HEAD"])?;
    for (format, extension) in [("text", "txt"), ("json", "json")] {
        let output = plan(
            &repo.0,
            &["check", "--affected", "--base", "main", "--format", format],
        )?;
        assert_eq!(code(&output), 0, "{}", err(&output));
        let text = out(&output);
        if format == "json" {
            assert!(valid(&text)?, "{text}");
        }
        assert_eq!(
            normalised(&text, &merge_base, &head)?,
            expected(&format!("steps-affected.{extension}"))?,
            "{format}"
        );
    }
    Ok(())
}

/// Each new code is described once in `docs/plan.md`, and the codes are the ones that follow
/// CBK-0565.
#[test]
fn the_codes_of_the_steps_are_documented_once() -> Test {
    let docs = fs::read_to_string(root().join("docs/plan.md"))?;
    for (index, code) in codebase_model::contract::codes::STEPS.iter().enumerate() {
        assert_eq!(*code, format!("CBK-{:04}", 566 + index));
        let described = docs
            .lines()
            .filter(|line| line.starts_with(&format!("{code}: ")))
            .count();
        assert_eq!(described, 1, "{code} is described {described} times");
    }
    for needed in [
        "`needs`",
        "gate",
        "not_affected",
        "merged by id",
        "`matrix` and `when`",
    ] {
        assert!(docs.contains(needed), "docs/plan.md does not say: {needed}");
    }
    Ok(())
}
