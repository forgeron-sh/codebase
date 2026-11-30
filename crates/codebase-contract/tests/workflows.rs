//! Milestone J1 acceptance check (MIS-0033): the problems of a workflow that a contract alone
//! shows are contract errors, CBK-0539 (DEC-0039), each where it is written: a workflow with no
//! steps, a workflow named like a task (no shadowing), a step that names a workflow (no
//! nesting), and a `codebase:` step that is no built-in.

use std::error::Error;

use codebase_contract::{Diagnostic, parse};

type Test = Result<(), Box<dyn Error>>;

const TASKS: &str = "schema = 1\n\n[tasks.lint]\nfor = \"*\"\nrun = \"lint\"\n\n[project.\"app\".tasks.e2e]\nrun = \"e2e\"\n";

fn problems(more: &str) -> Vec<Diagnostic> {
    match parse(&format!("{TASKS}{more}")) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics,
    }
}

/// The one diagnostic of `more`, with its code checked.
fn only(more: &str) -> Result<Diagnostic, Box<dyn Error>> {
    let mut found = problems(more);
    assert_eq!(found.len(), 1, "{found:#?}");
    let diagnostic = found.pop().ok_or("no diagnostic")?;
    assert_eq!(diagnostic.code, "CBK-0539");
    Ok(diagnostic)
}

fn line(diagnostic: &Diagnostic) -> Option<u32> {
    diagnostic.location.map(|l| l.line)
}

#[test]
fn a_workflow_of_tasks_and_the_built_in_is_valid() {
    let found = problems(
        "\n[workflows.check]\nsteps = [\"codebase:check\", \"lint\", \"app#e2e\", \"tag:ui#lint\"]\n",
    );
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_workflow_with_no_steps_is_refused() -> Test {
    for more in ["\n[workflows.empty]\n", "\n[workflows.empty]\nsteps = []\n"] {
        let diagnostic = only(more)?;
        assert_eq!(diagnostic.what, "workflow `empty` has no steps");
        assert_eq!(line(&diagnostic), Some(10), "{more}");
    }
    Ok(())
}

#[test]
fn a_workflow_named_like_a_task_is_refused() -> Test {
    // A task of `[tasks]`, and one that only an override of a project defines.
    for name in ["lint", "e2e"] {
        let diagnostic = only(&format!("\n[workflows.{name}]\nsteps = [\"app#e2e\"]\n"))?;
        assert_eq!(
            diagnostic.what,
            format!("workflow `{name}` has the name of a task")
        );
        assert_eq!(line(&diagnostic), Some(10));
    }
    Ok(())
}

#[test]
fn a_step_that_names_a_workflow_is_refused() -> Test {
    let found = problems(
        "\n[workflows.a]\nsteps = [\"lint\"]\n\n[workflows.all]\nsteps = [\"lint\",\n  \"a\"]\n\n[workflows.self]\nsteps = [\"self\"]\n",
    );
    let shown: Vec<(&str, &str, Option<u32>)> = found
        .iter()
        .map(|d| (d.code, d.what.as_str(), line(d)))
        .collect();
    assert_eq!(
        shown,
        [
            (
                "CBK-0539",
                "workflow `all`, step 2 (`a`) names a workflow",
                Some(15)
            ),
            (
                "CBK-0539",
                "workflow `self`, step 1 (`self`) names a workflow",
                Some(18)
            ),
        ]
    );
    Ok(())
}

#[test]
fn a_codebase_step_that_is_no_built_in_is_refused_with_the_built_ins() -> Test {
    for step in ["codebase:lock", "codebase:", "codebase:check --delegates"] {
        let diagnostic = only(&format!(
            "\n[workflows.ci]\nsteps = [\"lint\", \"{step}\"]\n"
        ))?;
        assert_eq!(
            diagnostic.what,
            format!(
                "workflow `ci`, step 2 (`{step}`) is no built-in step; the built-ins are `codebase:check`"
            )
        );
        assert_eq!(line(&diagnostic), Some(11));
    }
    Ok(())
}
