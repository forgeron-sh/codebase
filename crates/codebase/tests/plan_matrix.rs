//! MIS-0051 J1 and J2 at the command line: `matrix` and `when` of the steps (DEC-0058). The
//! problems of the contract are exit 2 from every command that loads it, each with its code and
//! its line, and a name of `env` that no `[env]` declares is refused without running anything;
//! `codebase plan` expands the steps into instances, byte for byte as `tests/expect/plan/matrix-*`
//! say; the limits are plan errors (exit 1).
//!
//! Each case runs in a git repository made in a temporary directory from a fixture of
//! `tests/fixtures/plan/`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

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
            "cb-mx-{name}-{}-{}",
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

fn has_git() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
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
        .env_remove("FROM_LAYER")
        .env_remove("DECLARED")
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

/// 12 lines: the workflow table is on line 14 and its `steps` on line 15.
const HEAD: &str = "schema = 1\n\n[kinds.package]\npaths = [\"app\", \"lib\"]\n\n[tasks.fmt]\nfor = \"*\"\nrun = \"fmt\"\n\n[tasks.test]\nfor = \"*\"\nrun = \"test\"\n\n";

/// The contract of the problem, its code, and the line it is found on.
const PROBLEMS: [(&str, &str, u32); 9] = [
    (
        "[workflows.check]\nsteps = [{ id = \"t\", targets = [\"fmt\"], matrix = { Target = [\"a\"] } }]\n",
        "CBK-0573",
        15,
    ),
    (
        "[workflows.check]\nsteps = [{ id = \"t\", targets = [\"fmt\"], matrix = { target = [] } }]\n",
        "CBK-0574",
        15,
    ),
    (
        "[workflows.check]\nsteps = [{ id = \"t\", targets = [\"fmt\"], matrix = { project = [\"a\"] } }]\n",
        "CBK-0575",
        15,
    ),
    (
        "[workflows.check]\nsteps = [{ id = \"t\", targets = [\"fmt\"], matrix = { platform = [\"plan9\"] } }]\n",
        "CBK-0576",
        15,
    ),
    (
        "[workflows.check]\nsteps = [\"fmt\", { id = \"g\", targets = [], needs = [\"fmt\"], matrix = { target = [\"a\"] } }]\n",
        "CBK-0577",
        15,
    ),
    (
        "[workflows.check]\nsteps = [{ id = \"t\", targets = [\"fmt\"], when = \"1 +\" }]\n",
        "CBK-0578",
        15,
    ),
    (
        "[workflows.check]\nsteps = [{ id = \"t\", targets = [\"fmt\"], when = \"env.UNDECLARED == 'x'\" }]\n",
        "CBK-0579",
        15,
    ),
    (
        "[workflows.check]\nsteps = [{ id = \"t\", targets = [\"fmt\"], when = \"env[\\\"UNDECLARED\\\"] == 'x'\" }]\n",
        "CBK-0579",
        15,
    ),
    (
        "[workflows.check]\nsteps = [{ id = \"t\", targets = [\"fmt\"], when = \"env[ci ? 'A' : 'B'] == 'x'\" }]\n",
        "CBK-0579",
        15,
    ),
];

#[test]
fn each_problem_of_a_matrix_or_a_when_gives_its_code_and_line_and_exit_2() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let binary = env!("CARGO_BIN_EXE_codebase");
    for (more, code_text, line) in PROBLEMS {
        let repo = repository("matrix-project", Some(&format!("{HEAD}{more}")))?;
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
                stderr.contains(&format!("error[{code_text}]: ")),
                "{code_text}, {args:?}: {stderr}"
            );
            assert!(
                stderr.contains(&format!("--> codebase.toml:{line}:"))
                    || stderr.contains(&format!("--> codebase.toml:{line}\n")),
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

#[test]
fn a_declared_name_of_env_is_accepted_and_read() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let contract = format!(
        "{HEAD}[env]\npass = [\"DECLARED\"]\n\n[workflows.check]\nsteps = [{{ id = \"t\", targets = [\"fmt\"], when = \"has(env.DECLARED) && env.DECLARED == 'yes'\" }}]\n"
    );
    let repo = repository("matrix-project", Some(&contract))?;
    let off = codebase(&repo.0, &["plan", "check", "--platform", "linux-x64-gnu"])?;
    assert_eq!(code(&off), 0, "{}", err(&off));
    assert!(
        out(&off).contains("skipped: when"),
        "unset is not 'yes': {}",
        out(&off)
    );
    // Without `has`, a declared name that is not set is an error of the `when`: exit 2.
    let bare = format!(
        "{HEAD}[env]\npass = [\"DECLARED\"]\n\n[workflows.check]\nsteps = [{{ id = \"t\", targets = [\"fmt\"], when = \"env.DECLARED == 'yes'\" }}]\n"
    );
    let repo_bare = repository("matrix-project", Some(&bare))?;
    let unset = codebase(
        &repo_bare.0,
        &["plan", "check", "--platform", "linux-x64-gnu"],
    )?;
    assert_eq!(code(&unset), 2, "{}", err(&unset));
    assert!(err(&unset).contains("error[CBK-0362]"), "{}", err(&unset));
    let on = Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(["plan", "check", "--platform", "linux-x64-gnu"])
        .current_dir(&repo.0)
        .env("DECLARED", "yes")
        .output()?;
    assert_eq!(code(&on), 0, "{}", err(&on));
    assert!(!out(&on).contains("skipped"), "{}", out(&on));
    Ok(())
}

#[test]
fn a_name_declared_by_a_layer_is_accepted_in_the_merged_contract() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    // The text alone declares nothing, and `check --contract` of it alone does not refuse the
    // name: a layer may. The merged contract is where it is checked.
    let repo = repository("matrix-layered", None)?;
    let locked = codebase(&repo.0, &["lock"])?;
    assert_eq!(code(&locked), 0, "codebase lock: {}", err(&locked));
    let output = codebase(&repo.0, &["plan", "check", "--platform", "linux-x64-gnu"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let output = codebase(&repo.0, &["check"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    // The layer no longer declares it: the merged contract refuses it, at the line of the step.
    fs::write(repo.0.join("layer/rules/flow/rule.toml"), "schema = 1\n")?;
    let locked = codebase(&repo.0, &["lock"])?;
    assert_eq!(code(&locked), 0, "codebase lock: {}", err(&locked));
    let output = codebase(&repo.0, &["plan", "check", "--platform", "linux-x64-gnu"])?;
    assert_eq!(code(&output), 2, "{}", err(&output));
    assert!(err(&output).contains("error[CBK-0579]"), "{}", err(&output));
    Ok(())
}

// ------------------------------------------------------------------ J2: the plan

const LINUX: &str = "linux-x64-gnu";

/// `codebase plan check --platform <platform>` in text and in JSON against the goldens.
fn golden(fixture: &str, platform: &str, name: &str) -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository(fixture, None)?;
    let text = codebase(&repo.0, &["plan", "check", "--platform", platform])?;
    assert_eq!(code(&text), 0, "{}", err(&text));
    assert!(err(&text).is_empty(), "{}", err(&text));
    assert_eq!(out(&text), expected(&format!("{name}.txt"))?);
    let json = codebase(
        &repo.0,
        &["plan", "check", "--platform", platform, "--format", "json"],
    )?;
    assert_eq!(code(&json), 0, "{}", err(&json));
    assert_eq!(out(&json), expected(&format!("{name}.json"))?);
    assert!(valid(&out(&json))?, "the plan JSON is not valid");
    Ok(())
}

#[test]
fn a_project_axis_makes_an_instance_for_each_project_of_the_kind() -> Test {
    golden("matrix-project", LINUX, "matrix-project")
}

#[test]
fn a_platform_axis_skips_the_instances_of_the_other_platforms_linux() -> Test {
    golden("matrix-platform", LINUX, "matrix-platform-linux")
}

#[test]
fn a_platform_axis_skips_the_instances_of_the_other_platforms_darwin() -> Test {
    golden("matrix-platform", "darwin-arm64", "matrix-platform-darwin")
}

#[test]
fn a_literal_axis_with_a_project_axis_plans_a_shared_needed_task_once() -> Test {
    golden("matrix-literal", LINUX, "matrix-literal")
}

#[test]
fn needs_on_a_matrix_step_and_a_gate_over_it() -> Test {
    golden("matrix-needs", LINUX, "matrix-needs")
}

#[test]
fn the_plan_without_a_matrix_or_a_when_has_none_of_their_fields() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("steps-fanout", None)?;
    let json = codebase(&repo.0, &["plan", "check", "--format", "json"])?;
    assert_eq!(code(&json), 0, "{}", err(&json));
    let text = out(&json);
    for key in ["\"matrix\"", "\"when\"", "\"when_value\"", "\"reason\""] {
        assert!(
            !text.contains(key),
            "{key} in a plan with no matrix or when"
        );
    }
    assert_eq!(text, expected("steps-fanout.json")?);
    Ok(())
}

fn many(axes: usize, values: usize) -> String {
    let list: Vec<String> = (0..values).map(|i| format!("\"v{i}\"")).collect();
    let axes: Vec<String> = (0..axes)
        .map(|i| format!("a{i} = [{}]", list.join(", ")))
        .collect();
    format!(
        "{HEAD}[workflows.check]\nsteps = [{{ id = \"t\", targets = [\"fmt\"], matrix = {{ {} }} }}]\n",
        axes.join(", ")
    )
}

#[test]
fn a_product_over_256_of_literal_axes_is_a_plan_error_before_any_expansion() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    // 4 x 4 x 4 x 5.
    let contract = format!(
        "{HEAD}[workflows.check]\nsteps = [{{ id = \"t\", targets = [\"fmt\"], matrix = {{ a = [\"1\", \"2\", \"3\", \"4\"], b = [\"1\", \"2\", \"3\", \"4\"], c = [\"1\", \"2\", \"3\", \"4\"], d = [\"1\", \"2\", \"3\", \"4\", \"5\"] }} }}]\n"
    );
    let repo = repository("matrix-project", Some(&contract))?;
    let output = codebase(&repo.0, &["plan", "check", "--platform", LINUX])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert!(err(&output).contains("error[CBK-0705]"), "{}", err(&output));
    assert!(err(&output).contains("320 instances"), "{}", err(&output));
    assert!(out(&output).is_empty());
    // 256 is the most: 4 x 4 x 4 x 4.
    let contract = contract.replace(", \"5\"", "");
    let repo = repository("matrix-project", Some(&contract))?;
    let output = codebase(&repo.0, &["plan", "check", "--platform", LINUX])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    Ok(())
}

/// A workspace of `count` projects `p0/` to ..., the kind `crate`.
fn workspace_of(count: usize, contract: &str) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("many")?;
    fs::write(
        scratch.0.join("package.json"),
        "{\"name\": \"many\", \"private\": true, \"workspaces\": [\"p/*\"]}\n",
    )?;
    for index in 0..count {
        let dir = scratch.0.join(format!("p/p{index}"));
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("package.json"),
            format!("{{\"name\": \"@many/p{index}\", \"version\": \"1.0.0\"}}\n"),
        )?;
    }
    fs::write(scratch.0.join("codebase.toml"), contract)?;
    git(&scratch.0, &["init", "-q"])?;
    git(&scratch.0, &["add", "-A"])?;
    git(&scratch.0, &["commit", "-q", "-m", "many"])?;
    Ok(scratch)
}

#[test]
fn a_project_axis_of_257_projects_is_refused_and_of_256_is_planned() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let contract = "schema = 1\n\n[kinds.crate]\npaths = [\"p/*\"]\n\n[tasks.test]\nfor = \"*\"\nrun = \"test\"\n\n[workflows.check]\nsteps = [{ id = \"t\", targets = [\"test\"], matrix = { project = \"kind:crate\" } }]\n";
    let many = workspace_of(257, contract)?;
    let output = codebase(&many.0, &["plan", "check", "--platform", LINUX])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert!(err(&output).contains("error[CBK-0705]"), "{}", err(&output));
    assert!(err(&output).contains("257 instances"), "{}", err(&output));
    assert!(out(&output).is_empty());
    let enough = workspace_of(256, contract)?;
    let output = codebase(&enough.0, &["plan", "check", "--platform", LINUX])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    Ok(())
}

#[test]
fn four_axes_of_64_values_fail_at_once() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let repo = repository("matrix-project", Some(&many(4, 64)))?;
    let started = Instant::now();
    let output = codebase(&repo.0, &["plan", "check", "--platform", LINUX])?;
    let took = started.elapsed();
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert!(err(&output).contains("error[CBK-0705]"), "{}", err(&output));
    assert!(
        err(&output).contains("16777216 instances"),
        "{}",
        err(&output)
    );
    // Under a second in a release build: nothing is expanded before the product is checked.
    let limit = if cfg!(debug_assertions) { 10 } else { 1 };
    assert!(took.as_secs() < limit, "took {took:?}");
    Ok(())
}

#[test]
fn a_selector_that_leaves_no_instance_is_a_plan_error() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    let contract = format!(
        "{HEAD}[workflows.check]\nsteps = [{{ id = \"t\", targets = [\"fmt\"], matrix = {{ project = \"kind:nothing\" }} }}]\n"
    );
    let repo = repository("matrix-project", Some(&contract))?;
    let output = codebase(&repo.0, &["plan", "check", "--platform", LINUX])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert!(err(&output).contains("error[CBK-0706]"), "{}", err(&output));
    Ok(())
}

#[test]
fn a_when_that_gives_no_bool_is_exit_2() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not on the PATH");
        return Ok(());
    }
    for (when, found) in [("'yes'", "CBK-0363"), ("1 / 0 == 1", "CBK-0362")] {
        let contract = format!(
            "{HEAD}[workflows.check]\nsteps = [{{ id = \"t\", targets = [\"fmt\"], when = \"{when}\" }}]\n"
        );
        let repo = repository("matrix-project", Some(&contract))?;
        let output = codebase(&repo.0, &["plan", "check", "--platform", LINUX])?;
        assert_eq!(code(&output), 2, "{when}: {}", err(&output));
        assert!(
            err(&output).contains(&format!("error[{found}]")),
            "{when}: {}",
            err(&output)
        );
        assert!(out(&output).is_empty(), "{when}");
    }
    Ok(())
}

#[test]
fn the_codes_of_matrix_and_when_are_documented_once() -> Test {
    let docs = fs::read_to_string(root().join("docs/plan.md"))?;
    let all = codebase_model::contract::codes::MATRIX
        .iter()
        .chain(&codebase_rules::codes::WHEN);
    for code in all {
        let described = docs
            .lines()
            .filter(|line| line.starts_with(&format!("{code}: ")))
            .count();
        assert_eq!(described, 1, "{code} is described {described} times");
    }
    for needed in [
        "CODEBASE_MATRIX_",
        "--platform",
        "`when_inputs`",
        "256 instances",
    ] {
        assert!(docs.contains(needed), "docs/plan.md does not say: {needed}");
    }
    Ok(())
}
