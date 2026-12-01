//! MIS-0036 L1: the commands that load the contract through the tools' loader (`tool add`,
//! `tool outdated`, `setup`, `exec`, `doctor`) refuse a workflow problem of the merged contract
//! (CBK-0539) as `codebase check` does: exit 2, the same diagnostic, the text and line of the
//! workflow in its layer, nothing on stdout. Before MIS-0036 they accepted it (exit 0, or the
//! exit code of what they did next).
//!
//! The repository is the fixture `tests/fixtures/plan/workflow-layered` (a layer's workflow
//! `check`, the repository's task `check`), copied into the test's own temporary directory,
//! with its store home there too. Nothing reaches a network: `CODEBASE_OFFLINE` is set and the
//! contract is refused before any download.

mod support;

use std::error::Error;
use std::fs;
use std::path::Path;

use support::toolcli::ToolRepo;
use support::{Test, code, err, out, repo_root};

/// The files of the fixture, relative to its root, the repository's contract last.
const FILES: [&str; 5] = [
    "package.json",
    "packages/a/package.json",
    "layer/layer.toml",
    "layer/rules/flow/rule.toml",
    "codebase.toml",
];

/// The fixture in a fresh repository of the test, with its layer pinned by `codebase lock`;
/// `contract` replaces its `codebase.toml` when given.
fn layered(label: &str, contract: Option<&str>) -> Result<ToolRepo, Box<dyn Error>> {
    let fixture = repo_root().join("tests/fixtures/plan/workflow-layered");
    let first = match contract {
        Some(text) => text.to_owned(),
        None => fs::read_to_string(fixture.join("codebase.toml"))?,
    };
    let repo = ToolRepo::new(label, &first, &[])?;
    for file in FILES.iter().filter(|file| **file != "codebase.toml") {
        let target = repo.dir.join(file);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(fixture.join(file), target)?;
    }
    let output = repo.run(None, &["lock"], &[])?;
    assert_eq!(code(&output), 0, "codebase lock: {}", err(&output));
    Ok(repo)
}

/// The commands of the tools that load the contract, each without a network: `exec` runs the
/// binary of the tests itself, which every system has.
fn commands(binary: &Path) -> Vec<Vec<String>> {
    let exec = binary.to_string_lossy().into_owned();
    [
        vec!["tool", "add", "acme@1.0.0"],
        vec!["tool", "outdated"],
        vec!["setup", "--frozen", "--offline"],
        vec!["exec", "--", exec.as_str(), "--version"],
        vec!["doctor"],
    ]
    .into_iter()
    .map(|args| args.into_iter().map(str::to_owned).collect())
    .collect()
}

#[test]
fn the_tool_commands_refuse_a_workflow_problem_of_the_merged_contract() -> Test {
    let repo = layered("wf-bad", None)?;
    for args in commands(Path::new(env!("CARGO_BIN_EXE_codebase"))) {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = repo.run(None, &args, &[("CODEBASE_OFFLINE", "1")])?;
        let stderr = err(&output);
        assert_eq!(code(&output), 2, "{args:?}: {stderr}");
        assert!(
            stderr.starts_with(
                "error[CBK-0539]: workflow `check` has the name of a task\n  --> rules/flow/rule.toml:8 (layer path:layer)\n"
            ),
            "{args:?}: {stderr}"
        );
        assert!(
            stderr.contains("   = docs: https://docs.codebase.invalid/e/CBK-0539\n"),
            "{args:?}: {stderr}"
        );
        assert!(out(&output).is_empty(), "{args:?}: {}", out(&output));
        // Refused before anything was written.
        assert!(
            repo.home_files("").is_ok_and(|files| files.is_empty()),
            "{args:?}"
        );
    }
    // The same diagnostic as `codebase check`, byte for byte.
    let check = repo.run(None, &["check"], &[("CODEBASE_OFFLINE", "1")])?;
    assert_eq!(code(&check), 2, "{}", err(&check));
    let setup = repo.run(None, &["setup", "--frozen", "--offline"], &[])?;
    assert_eq!(err(&setup), err(&check));
    Ok(())
}

/// The same layout with no workflow problem (the repository's task is `verify`): no command
/// meets CBK-0539, and none exits 2.
#[test]
fn the_tool_commands_accept_a_valid_merged_contract_with_a_workflow() -> Test {
    let repo = layered(
        "wf-good",
        Some(
            "schema = 1\nextends = [\"path:layer\"]\n\n[tasks.verify]\nfor = \"*\"\nrun = \"verify\"\n",
        ),
    )?;
    for args in commands(Path::new(env!("CARGO_BIN_EXE_codebase"))) {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = repo.run(None, &args, &[("CODEBASE_OFFLINE", "1")])?;
        let stderr = err(&output);
        assert_ne!(code(&output), 2, "{args:?}: {stderr}");
        assert!(!stderr.contains("CBK-0539"), "{args:?}: {stderr}");
    }
    Ok(())
}
