//! Milestone J1 acceptance check: the binary prints its version and exits 0.

use std::process::Command;

#[test]
fn binary_prints_its_version_and_exits_zero() -> Result<(), Box<dyn std::error::Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_codebase")).output()?;
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    assert_eq!(
        stdout.trim_end(),
        format!("codebase {}", env!("CARGO_PKG_VERSION"))
    );
    Ok(())
}
