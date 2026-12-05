//! MIS-0060 J5: the small rules of the steps that the reviews of INI-0012 found.
//!
//! - A `platform` axis value that is an alias `--platform` accepts (`linux-x64`, `linux-arm64`)
//!   matches the run's platform of that system and architecture, either libc (NB-0101 N5); the
//!   plan shows the value as written.
//! - A `matrix` over the built-in `codebase:check` is a contract error, CBK-0554 (NB-0101 N9).
//! - `env.NAME` on a declared name that is not set says how to test it (NB-0101 N4).
//! - `codebase check --contract` on a text with `extends` still reports a `codebase:` step that
//!   is no built-in, since that rule depends on the text alone (NB-0099 point 1).
//! - `codebase run codebase:check` on the command line stays refused (NB-0051).

mod support;

use std::fs;
use std::process::{Command, Output};

use support::{Scratch, Test, code, codebase, err, init_repository, out};

/// 12 lines: two projects of one kind and a task.
const HEAD: &str = "schema = 1\n\n[kinds.package]\npaths = [\"app\", \"lib\"]\n\n[tasks.test]\nfor = \"*\"\nrun = \"test\"\n\n";

fn has_git() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn repository(name: &str, contract: &str) -> Result<Scratch, Box<dyn std::error::Error>> {
    let scratch = Scratch::new(name)?;
    for project in ["app", "lib"] {
        fs::create_dir_all(scratch.0.join(project))?;
        fs::write(
            scratch.0.join(project).join("package.json"),
            format!("{{ \"name\": \"{project}\" }}\n"),
        )?;
    }
    fs::write(scratch.0.join("codebase.toml"), contract)?;
    init_repository(&scratch.0)?;
    Ok(scratch)
}

fn plan(dir: &std::path::Path, platform: &str) -> Result<Output, Box<dyn std::error::Error>> {
    codebase(dir, &["plan", "check", "--platform", platform])
}

#[test]
fn a_platform_alias_matches_the_run_of_its_system_and_architecture() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = format!(
        "{HEAD}[workflows.check]\nsteps = [{{ id = \"t\", targets = [\"app#test\"], matrix = {{ platform = [\"linux-x64\", \"linux-arm64\"] }} }}]\n"
    );
    let repo = repository("alias", &contract)?;
    for (platform, runs, skipped) in [
        ("linux-x64-gnu", "linux-x64", "linux-arm64"),
        ("linux-x64-musl", "linux-x64", "linux-arm64"),
        ("linux-x64", "linux-x64", "linux-arm64"),
        ("linux-arm64-gnu", "linux-arm64", "linux-x64"),
    ] {
        let output = plan(&repo.0, platform)?;
        assert_eq!(code(&output), 0, "{platform}: {}", err(&output));
        let text = out(&output);
        assert!(
            text.contains(&format!("step check/t ({runs})  1 task\n")),
            "{platform}: {text}"
        );
        assert!(
            text.contains(&format!(
                "step check/t ({skipped})  0 tasks  skipped: platform\n"
            )),
            "{platform}: {text}"
        );
    }
    // Another system skips both.
    let output = plan(&repo.0, "darwin-arm64")?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        out(&output).matches("skipped: platform").count(),
        2,
        "{}",
        out(&output)
    );
    // On a Linux x64 runner, the machine's own platform runs the alias's instance.
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        let output = codebase(&repo.0, &["plan", "check"])?;
        assert_eq!(code(&output), 0, "{}", err(&output));
        assert!(
            out(&output).contains("step check/t (linux-x64)  1 task\n"),
            "{}",
            out(&output)
        );
    }
    Ok(())
}

#[test]
fn a_matrix_over_codebase_check_is_cbk_0554() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = format!(
        "{HEAD}[workflows.check]\nsteps = [{{ id = \"c\", targets = [\"codebase:check\", \"test\"], matrix = {{ target = [\"a\", \"b\"] }} }}]\n"
    );
    let repo = repository("matrix-builtin", &contract)?;
    for args in [vec!["check"], vec!["plan", "check"], vec!["run", "check"]] {
        let output = codebase(&repo.0, &args)?;
        assert_eq!(code(&output), 2, "{args:?}: {}", err(&output));
        assert!(
            err(&output).contains("error[CBK-0554]"),
            "{args:?}: {}",
            err(&output)
        );
        assert!(
            err(&output).contains("--> codebase.toml:11:"),
            "{args:?}: {}",
            err(&output)
        );
    }
    // The same text alone, through `check --contract`.
    let output = codebase(&repo.0, &["check", "--contract", "codebase.toml"])?;
    assert_eq!(code(&output), 2, "{}", err(&output));
    assert!(err(&output).contains("error[CBK-0554]"), "{}", err(&output));
    Ok(())
}

#[test]
fn an_unset_declared_name_of_env_says_how_to_test_it() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = format!(
        "{HEAD}[env]\npass = [\"DECLARED\"]\n\n[workflows.check]\nsteps = [{{ id = \"t\", targets = [\"test\"], when = \"env.DECLARED == 'yes'\" }}]\n"
    );
    let repo = repository("env-unset", &contract)?;
    let output = Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(["plan", "check", "--platform", "linux-x64-gnu"])
        .current_dir(&repo.0)
        .env_remove("DECLARED")
        .output()?;
    assert_eq!(code(&output), 2, "{}", err(&output));
    assert!(err(&output).contains("error[CBK-0362]"), "{}", err(&output));
    assert!(
        err(&output).contains("declared but not set: use has(env.DECLARED)"),
        "{}",
        err(&output)
    );
    Ok(())
}

#[test]
fn check_contract_on_a_text_with_extends_reports_a_step_that_is_no_built_in() -> Test {
    let scratch = Scratch::new("extends-builtin")?;
    let contract =
        "schema = 1\nextends = [\"path:layer\"]\n\n[workflows.ci]\nsteps = [\"codebase:x\"]\n";
    fs::write(scratch.0.join("codebase.toml"), contract)?;
    let output = codebase(&scratch.0, &["check", "--contract", "codebase.toml"])?;
    assert_eq!(code(&output), 2, "{}{}", out(&output), err(&output));
    assert!(err(&output).contains("error[CBK-0539]"), "{}", err(&output));
    assert!(
        err(&output).contains("is no built-in step"),
        "{}",
        err(&output)
    );
    // The rules that need the whole workflow are still left to the merged contract: a step
    // that names a task no text here declares is not reported.
    let partial = "schema = 1\nextends = [\"path:layer\"]\n\n[workflows.ci]\nsteps = [\"build\"]\n";
    fs::write(scratch.0.join("codebase.toml"), partial)?;
    let output = codebase(&scratch.0, &["check", "--contract", "codebase.toml"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    Ok(())
}

#[test]
fn codebase_check_is_no_target_of_the_command_line() -> Test {
    if !has_git() {
        return Ok(());
    }
    let repo = repository(
        "builtin-cli",
        &format!("{HEAD}[workflows.check]\nsteps = [\"codebase:check\", \"test\"]\n"),
    )?;
    let output = codebase(&repo.0, &["run", "codebase:check"])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert!(err(&output).contains("CBK-0522"), "{}", err(&output));
    Ok(())
}

#[test]
fn cbk_0554_is_a_code_of_the_contract_described_once_in_docs_plan() -> Test {
    assert_eq!(codebase_model::contract::codes::MATRIX_BUILTIN, "CBK-0554");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let docs = fs::read_to_string(root.join("docs/plan.md"))?;
    let described = docs
        .lines()
        .filter(|line| line.starts_with("CBK-0554: "))
        .count();
    assert_eq!(described, 1);
    Ok(())
}

// MIS-0062 K1 (NB-0101 N4 and N6).

#[test]
fn a_matches_error_prints_no_unicode_escape_for_the_characters_the_author_wrote() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = format!(
        "{HEAD}[workflows.check]\nsteps = [{{ id = \"t\", targets = [\"test\"], when = \"'a'.matches('(\\\\n')\" }}]\n"
    );
    let repo = repository("matches-escape", &contract)?;
    let output = plan(&repo.0, "linux-x64-gnu")?;
    assert_eq!(code(&output), 2, "{}", err(&output));
    let text = err(&output);
    assert!(text.contains("not a valid regex"), "{text}");
    assert!(
        !text.contains("\\u{a}") && !text.contains("\\u{9}"),
        "a newline is printed as `\\u{{a}}`: {text}"
    );
    // The message stays one line each: a newline of the engine's text is written `\n`.
    assert!(text.contains("\\n"), "{text}");
    Ok(())
}

#[test]
fn an_undeclared_process_variable_never_reaches_when() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = format!(
        "{HEAD}[env]\npass = [\"DECLARED\"]\n\n[workflows.check]\nsteps = [{{ id = \"t\", targets = [\"test\"], when = \"has(env.DECLARED) && !has(env.UNDECLARED_PROBE)\" }}]\n"
    );
    let repo = repository("env-undeclared", &contract)?;
    let output = Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args([
            "plan",
            "check",
            "--format",
            "json",
            "--platform",
            "linux-x64-gnu",
        ])
        .current_dir(&repo.0)
        .env("DECLARED", "yes")
        .env("UNDECLARED_PROBE", "a-value-that-must-not-leak")
        .output()?;
    let text = out(&output);
    // Either the name is refused or the process variable is not seen: never read.
    assert!(
        !text.contains("a-value-that-must-not-leak") && !err(&output).contains("must-not-leak"),
        "{text}{}",
        err(&output)
    );
    if code(&output) == 0 {
        let json: serde_json::Value = serde_json::from_str(&text)?;
        let step = json
            .get("steps")
            .and_then(|steps| steps.get(0))
            .ok_or("no step in the plan")?;
        // The `when` saw no `UNDECLARED_PROBE`: it is true, and its inputs name declared names only.
        assert_eq!(
            step.get("when_value"),
            Some(&serde_json::Value::Bool(true)),
            "{step}"
        );
        let env = step
            .get("when_inputs")
            .and_then(|inputs| inputs.get("env"))
            .and_then(|env| env.as_array())
            .ok_or("no env in when_inputs")?;
        let names: Vec<&str> = env.iter().filter_map(|n| n.as_str()).collect();
        assert!(names.iter().all(|n| *n == "DECLARED"), "{names:?}");
        assert!(!names.is_empty(), "the declared name is read");
    } else {
        assert!(
            err(&output).contains("UNDECLARED_PROBE"),
            "{}",
            err(&output)
        );
    }
    Ok(())
}
