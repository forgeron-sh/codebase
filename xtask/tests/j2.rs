//! Milestone J2 acceptance check: licences and bans are enforced and proven.
//! `cargo deny check` exits 0 and `cargo xtask lint-selftest` exits 0.
//!
//! Since MIS-0037 these tests are the only run of `cargo deny check` and of the lint self-test
//! in CI (inside `cargo nextest run --workspace`, on the three systems): the check must cover
//! the graph of every crate of the workspace, as the CI step it replaced did at the root.

use std::path::Path;
use std::process::Command;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn succeeds(command: &mut Command) -> Result<()> {
    let status = command.status()?;
    assert!(status.success(), "{command:?} exited with {status}");
    Ok(())
}

/// The directory `cargo deny` runs in: the root of the workspace, a virtual manifest, so that
/// every member is a root of the graph, as the removed CI step `Licences and bans` had it.
fn deny_dir() -> Result<&'static Path> {
    Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has a parent directory")?)
}

fn cargo_deny(args: &[&str]) -> Result<Command> {
    let mut command = Command::new("cargo");
    command.arg("deny").args(args).current_dir(deny_dir()?);
    Ok(command)
}

#[test]
fn cargo_deny_check_passes() -> Result<()> {
    succeeds(&mut cargo_deny(&["check"])?)
}

/// MIS-0037, fix round 1: run from `xtask/`, cargo-deny checked xtask's 10 crates instead of
/// the workspace's 155. Every crate of `crates/` (and their dependencies, `webpki-roots` the
/// one under `CDLA-Permissive-2.0`) must be in the graph that `cargo_deny_check_passes` checks.
#[test]
fn cargo_deny_check_covers_every_crate_of_the_workspace() -> Result<()> {
    let output = cargo_deny(&["list", "--layout", "crate", "--format", "tsv"])?.output()?;
    assert!(
        output.status.success(),
        "cargo deny list: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let listed: Vec<String> = String::from_utf8(output.stdout)?
        .lines()
        .filter_map(|line| line.split('\t').next())
        .filter_map(|cell| cell.split_once('@').map(|(name, _)| name.to_owned()))
        .collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has a parent directory")?;
    let mut expected = vec!["xtask".to_owned(), "webpki-roots".to_owned()];
    for entry in std::fs::read_dir(root.join("crates"))? {
        let entry = entry?;
        if entry.path().join("Cargo.toml").is_file() {
            expected.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    assert!(expected.len() > 3, "the crates are found: {expected:?}");
    let missing: Vec<&String> = expected
        .iter()
        .filter(|name| !listed.contains(name))
        .collect();
    assert!(
        missing.is_empty(),
        "cargo deny does not check {missing:?} (it lists {} crates)",
        listed.len()
    );
    Ok(())
}

#[test]
fn lint_selftest_passes() -> Result<()> {
    succeeds(Command::new(env!("CARGO_BIN_EXE_xtask")).arg("lint-selftest"))
}
