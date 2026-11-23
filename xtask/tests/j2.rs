//! Milestone J2 acceptance check: licences and bans are enforced and proven.
//! `cargo deny check` exits 0 and `cargo xtask lint-selftest` exits 0.

use std::process::Command;

fn succeeds(command: &mut Command) -> Result<(), Box<dyn std::error::Error>> {
    let status = command.status()?;
    assert!(status.success(), "{command:?} exited with {status}");
    Ok(())
}

#[test]
fn cargo_deny_check_passes() -> Result<(), Box<dyn std::error::Error>> {
    succeeds(
        Command::new("cargo")
            .args(["deny", "check"])
            .current_dir(env!("CARGO_MANIFEST_DIR")),
    )
}

#[test]
fn lint_selftest_passes() -> Result<(), Box<dyn std::error::Error>> {
    succeeds(Command::new(env!("CARGO_BIN_EXE_xtask")).arg("lint-selftest"))
}
