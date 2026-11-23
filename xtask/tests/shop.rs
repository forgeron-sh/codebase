//! Milestone J1 acceptance check (MIS-0008), the generation half: `cargo xtask shop --check`
//! regenerates `examples/shop` and `examples/shop-rust` in a temporary directory and exits 0
//! only when the result equals the committed trees byte for byte. A committed tree that
//! differs from a fresh generation fails, so the examples cannot drift from the layers.

use std::process::Command;

#[test]
fn a_fresh_generation_equals_the_committed_examples() -> Result<(), Box<dyn std::error::Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["shop", "--check"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()?;
    assert!(
        output.status.success(),
        "xtask shop --check failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[test]
fn an_unknown_option_is_refused() -> Result<(), Box<dyn std::error::Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["shop", "--nonsense"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()?;
    assert!(!output.status.success());
    Ok(())
}
