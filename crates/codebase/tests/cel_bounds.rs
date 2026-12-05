//! MIS-0060 J1 at the command line: no CEL text aborts `codebase`. A `when` and a level-2 rule
//! longer than 8192 bytes or nested more than 24 levels deep are contract errors (exit 2) with
//! their syntax code, `CBK-0578` for a `when` and `CBK-0303` for a rule, through `codebase check`,
//! and for the `when` through `codebase plan` too; never a signal. Before MIS-0060 the first
//! three texts ended the process with a stack overflow or an allocation failure (NB-0101 N1).
//! A `when` at the depth bound is planned within the deadline.

mod support;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use support::{Scratch, Test, code, codebase, err, init_repository};

/// 12 lines: two projects of one kind and a task.
const HEAD: &str = "schema = 1\n\n[kinds.package]\npaths = [\"app\", \"lib\"]\n\n[tasks.test]\nfor = \"*\"\nrun = \"test\"\n\n";

fn chained_maps(count: usize) -> String {
    format!("['a']{}.size() > 0", ".map(s, s + s)".repeat(count))
}

/// The texts of NB-0101 N1 and one byte over the length bound.
fn hostile() -> Vec<(&'static str, String)> {
    vec![
        (
            "80 nested parentheses",
            format!("{}true{}", "(".repeat(80), ")".repeat(80)),
        ),
        (
            "100 nested brackets",
            format!("{}true{} == []", "[".repeat(100), "]".repeat(100)),
        ),
        ("34 chained maps", chained_maps(34)),
        (
            "one byte over the length bound",
            format!("true{}", " ".repeat(8192 - 3)),
        ),
    ]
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

fn has_git() -> bool {
    std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Exit 2, never a signal, with the code.
fn assert_contract_error(dir: &Path, args: &[&str], wanted: &str, label: &str) -> Test {
    let output = codebase(dir, args)?;
    assert_eq!(
        output.status.code(),
        Some(2),
        "{label}, {args:?}: {:?} {}",
        output.status,
        err(&output)
    );
    assert!(
        err(&output).contains(&format!("error[{wanted}]")),
        "{label}, {args:?}: {}",
        err(&output)
    );
    assert!(err(&output).contains("bound"), "{label}: {}", err(&output));
    Ok(())
}

#[test]
fn a_hostile_when_is_exit_2_from_check_and_plan() -> Test {
    if !has_git() {
        return Ok(());
    }
    for (label, text) in hostile() {
        let contract = format!(
            "{HEAD}[workflows.check]\nsteps = [{{ id = \"t\", targets = [\"test\"], when = '''{text}''' }}]\n"
        );
        let repo = repository("cel-when", &contract)?;
        assert_contract_error(&repo.0, &["check"], "CBK-0578", label)?;
        assert_contract_error(&repo.0, &["plan", "check"], "CBK-0578", label)?;
    }
    Ok(())
}

#[test]
fn a_hostile_rule_is_exit_2_from_check() -> Test {
    if !has_git() {
        return Ok(());
    }
    for (label, text) in hostile() {
        let contract = format!("{HEAD}[[rule]]\nid = \"probe\"\nexpr = '''{text}'''\n");
        let repo = repository("cel-rule", &contract)?;
        assert_contract_error(&repo.0, &["check"], "CBK-0303", label)?;
    }
    Ok(())
}

#[test]
fn a_when_at_the_depth_bound_is_planned_within_the_deadline() -> Test {
    if !has_git() {
        return Ok(());
    }
    let contract = format!(
        "{HEAD}[workflows.check]\nsteps = [{{ id = \"t\", targets = [\"test\"], when = \"{}\" }}]\n",
        chained_maps(22)
    );
    let repo = repository("cel-at-bound", &contract)?;
    let started = Instant::now();
    let output = codebase(&repo.0, &["plan", "check"])?;
    let elapsed = started.elapsed();
    // A result, or the budget's finding: never a signal.
    assert!(
        matches!(output.status.code(), Some(0 | 2)),
        "{:?} {}",
        output.status,
        err(&output)
    );
    if code(&output) == 2 {
        assert!(err(&output).contains("CBK-0364"), "{}", err(&output));
    }
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
    Ok(())
}
