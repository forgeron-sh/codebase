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

/// MIS-0110 J1: with the layer `rust` the toolchain of `rust-toolchain.toml` is installed once,
/// by one step whose `run` is `rustup toolchain install`, after the checkout and before the step
/// that runs the tasks in parallel (each `cargo` would otherwise install it at the same moment
/// and the installs race on `~/.rustup/downloads`).
fn assert_toolchain_installed_once_before_the_tasks(text: &str) -> Test {
    let runs = text
        .lines()
        .filter(|line| line.trim_start().strip_prefix("run: ") == Some("rustup toolchain install"))
        .count();
    assert_eq!(runs, 1, "one step installs the toolchain: {text}");
    let checkout = text.find("actions/checkout@").ok_or("checkout")?;
    let install = text
        .find("run: rustup toolchain install")
        .ok_or("install")?;
    let run = text.find("- run: codebase run check").ok_or("run")?;
    assert!(checkout < install, "after the checkout: {text}");
    assert!(install < run, "before `codebase run check`: {text}");
    // The step has a name, and no third-party action, no `rustup default`, no version.
    // `install` points at `run:`, in the middle of its line: the line before it is the name.
    let step_head = text[..install].lines().rev().nth(1).unwrap_or_default();
    assert!(
        step_head.trim_start().starts_with("- name: "),
        "the step has a name: {text}"
    );
    assert!(!text.contains("rustup default"), "{text}");
    assert!(!text.contains("rustup toolchain install "), "{text}");
    assert!(
        !text.contains("dtolnay") && !text.contains("actions-rs"),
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
    assert_toolchain_installed_once_before_the_tasks(&text)?;
    Ok(())
}

#[test]
fn without_the_rust_layer_the_file_has_no_run_step_and_no_checks_permission() -> Test {
    let text = render("simple", "check-yml-plain")?;
    assert_eq!(text, golden("check-without-rust.yml")?);
    assert!(!text.contains("codebase run"), "{text}");
    assert!(!text.contains("checks: write"), "{text}");
    assert!(!text.contains("rustup"), "no toolchain step: {text}");
    assert_install_step_fails_first(&text)?;
    Ok(())
}

/// MIS-0059 J3 (NB-0111 N7): every action of the generated `check.yml` is pinned by a 40-hex
/// commit, with its tag as a comment (`actions/checkout@<sha> # v4.2.2`): in the template of
/// the layer `base`, in the goldens and in the examples that `cargo xtask shop` writes.
#[test]
fn every_action_of_the_generated_check_yml_is_pinned_by_a_commit() -> Test {
    let files = [
        "layers/base/files/.github/workflows/check.yml.j2",
        "tests/golden/ci/check-with-rust.yml",
        "tests/golden/ci/check-without-rust.yml",
        "tests/golden/ci/check-from-release.yml",
        "examples/shop/.github/workflows/check.yml",
        "examples/shop-rust/.github/workflows/check.yml",
    ];
    for file in files {
        let text = fs::read_to_string(repo_root().join(file))?;
        let uses: Vec<&str> = text
            .lines()
            .filter_map(|line| {
                let line = line.trim_start();
                let line = line.strip_prefix("- ").unwrap_or(line);
                line.strip_prefix("uses: ")
            })
            .collect();
        assert!(!uses.is_empty(), "{file}: no action");
        for action in uses {
            let (pin, comment) = action
                .split_once(" # ")
                .ok_or(format!("{file}: `{action}` has no tag as a comment"))?;
            let (_, sha) = pin
                .split_once('@')
                .ok_or(format!("{file}: `{action}` has no version"))?;
            assert!(
                sha.len() == 40
                    && sha
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "{file}: `{action}` is not pinned by a commit"
            );
            assert!(comment.starts_with('v'), "{file}: `{action}` names no tag");
        }
    }
    Ok(())
}
