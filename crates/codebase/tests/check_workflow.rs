//! MIS-0053 J3: the `check.yml` that the layer `base` generates. With the layer `rust` in the
//! composition (which declares a workflow `check`) the job may write checks and runs
//! `codebase run check --report-md "$GITHUB_STEP_SUMMARY" --checks github` after `codebase check
//! --strict`; without it the job has neither. Both are compared with their goldens in
//! `tests/golden/ci/`, and neither passes `--cache` (DEC-0064).
//!
//! Since base 1.3.0 (MIS-0045) both start with the step `Install codebase`. Rendered here from a
//! `path:` policy, which pins no release of `codebase`, that step fails and says why
//! (`ci_install.rs` has the step of a `gh:` policy and `tests/golden/ci/check-from-release.yml`).

mod support;

use std::fs;

use support::{Scratch, Test, code, codebase, err, repo_root};

fn render(shape: &str, name: &str) -> Result<String, Box<dyn std::error::Error>> {
    let scratch = Scratch::new(name)?;
    let policy = format!("path:{}", repo_root().to_string_lossy());
    let output = codebase(
        &scratch.0,
        &[
            "new",
            "demo",
            "--shape",
            shape,
            "--policy",
            &policy,
            "--defaults",
            "--today",
            "2026-11-23",
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let text = fs::read_to_string(scratch.0.join("demo/.github/workflows/check.yml"))?;
    Ok(text.replace("\r\n", "\n"))
}

fn golden(name: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(fs::read_to_string(repo_root().join("tests/golden/ci").join(name))?.replace("\r\n", "\n"))
}

/// From a `path:` policy the step `Install codebase` comes before `codebase check --strict`, and
/// fails with an error that says what to answer.
fn assert_install_step_fails_first(text: &str) -> Test {
    let install = text.find("- name: Install codebase").ok_or("install")?;
    let strict = text.find("codebase check --strict").ok_or("strict")?;
    assert!(install < strict, "the install step comes first: {text}");
    assert!(
        text.contains("echo \"::error::codebase_install is release, but no layer is read from gh:forgeron-sh/codebase@<tag>"),
        "{text}"
    );
    assert!(
        !text.contains("must be on the PATH of the runner"),
        "{text}"
    );
    Ok(())
}

#[test]
fn with_the_rust_layer_the_job_writes_checks_and_runs_the_workflow_as_checks() -> Test {
    let text = render("rust-workspace", "check-yml-rust")?;
    assert_eq!(text, golden("check-with-rust.yml")?);
    assert!(text.contains("checks: write"), "{text}");
    let strict = text.find("codebase check --strict").ok_or("strict")?;
    let run = text
        .find("codebase run check --report-md \"$GITHUB_STEP_SUMMARY\" --checks github")
        .ok_or("run")?;
    assert!(strict < run, "the run step comes after `check --strict`");
    assert!(!text.contains("--cache"), "{text}");
    assert_install_step_fails_first(&text)?;
    Ok(())
}

#[test]
fn without_the_rust_layer_the_file_has_no_run_step_and_no_checks_permission() -> Test {
    let text = render("simple", "check-yml-plain")?;
    assert_eq!(text, golden("check-without-rust.yml")?);
    assert!(!text.contains("codebase run"), "{text}");
    assert!(!text.contains("checks: write"), "{text}");
    assert_install_step_fails_first(&text)?;
    Ok(())
}
