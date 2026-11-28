//! Milestone J2 acceptance check (MIS-0023): the toolchain identity, printed by
//! `codebase exec --print-identity`, is exact and byte-for-byte stable: the same text and hash
//! on the three systems for the same repository and store, a different hash when an archive,
//! a version or a native pin file changes, and no process is run to make it.
//!
//! The identity of the fixture repository is asked for `--platform linux-x64-gnu` on every
//! system, so that it is the same text everywhere; it is compared with
//! `tests/expect/exec/identity-tools.txt`.

#[path = "support/exec_tool.rs"]
mod exec_tool;
mod support;

use std::error::Error;

use codebase_tools::Platform;
use exec_tool::{
    Entry, ExecRepo, MARK_VARIABLE, NATIVE_PIN, TOOL_ARGS, TOOL_VARIABLE, TREE_NOT_LOCKED,
    expected, lock_text,
};
use support::{Test, code, err, out};

/// The fixture tool's own test: it does nothing unless the test binary runs as a fixture tool.
#[test]
fn fixture_tool() {
    exec_tool::act_as_tool();
}

const PLATFORM: &str = "linux-x64-gnu";
const SHA_ACME: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const SHA_TWO: &str = "2222222222222222222222222222222222222222222222222222222222222222";

const CONTRACT: &str = "schema = 1\n\n[toolchain]\nrust = { from = \"rust-toolchain.toml\" }\ngo = { from = \"go.mod\" }\n\n[toolchain.tools]\nacme-two = \"2.0.0\"\nacme = \"1.0.0\"\n";
const RUST_TOOLCHAIN: &str = "[toolchain]\nchannel = \"1.93.0\"\nprofile = \"minimal\"\n";
const GO_MOD: &str = "module example.invalid/acme\n\ngo 1.23.0\n\ntoolchain go1.23.4\n";

fn entries<'a>(platform: &'a str, acme: &'a str, acme_version: &'a str) -> [Entry<'a>; 2] {
    [
        Entry {
            name: "acme",
            version: acme_version,
            platform,
            sha256: acme,
        },
        Entry {
            name: "acme-two",
            version: "2.0.0",
            platform,
            sha256: SHA_TWO,
        },
    ]
}

/// The fixture repository, its tools installed and locked for `platform`.
fn repo(label: &str, platform: &str) -> Result<ExecRepo, Box<dyn Error>> {
    let repo = ExecRepo::new(label, CONTRACT, &["acme", "acme-two"])?;
    repo.write("rust-toolchain.toml", RUST_TOOLCHAIN)?;
    repo.write("go.mod", GO_MOD)?;
    repo.install("acme", "1.0.0", platform, SHA_ACME)?;
    repo.install("acme-two", "2.0.0", platform, SHA_TWO)?;
    repo.write(
        "codebase.lock",
        &lock_text(&entries(platform, SHA_ACME, "1.0.0"))?,
    )?;
    Ok(repo)
}

/// `exec --print-identity --platform linux-x64-gnu`, which must succeed.
fn identity(repo: &ExecRepo) -> Result<String, Box<dyn Error>> {
    let output = repo.run(
        &["exec", "--print-identity", "--platform", PLATFORM],
        &[],
        &[],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    Ok(out(&output))
}

/// The hash on the last line of a printed identity.
fn hash(identity: &str) -> String {
    identity
        .lines()
        .last()
        .and_then(|line| line.strip_prefix("identity "))
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn the_identity_of_the_fixture_is_the_expected_text_byte_for_byte() -> Test {
    let repo = repo("text", PLATFORM)?;
    let first = identity(&repo)?;
    assert_eq!(first, expected("identity-tools.txt")?);
    // Changing nothing changes nothing.
    assert_eq!(identity(&repo)?, first);
    // The hash is `sha256:` and 64 lowercase hex digits.
    let hash = hash(&first);
    let hex = hash.strip_prefix("sha256:").unwrap_or_default();
    assert_eq!(hex.len(), 64, "{first}");
    assert!(
        hex.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    // No path of the machine is in it.
    let root = repo.root.to_string_lossy().into_owned();
    assert!(!first.contains(&root), "{first}");
    Ok(())
}

#[test]
fn changing_an_archive_a_version_or_a_native_file_changes_the_hash() -> Test {
    let repo = repo("change", PLATFORM)?;
    let original = hash(&identity(&repo)?);

    // One byte of the marker alone: the tree is no longer the lock's, which is an error.
    let other = format!("{}2", &SHA_ACME[..63]);
    std::fs::write(
        repo.tree("acme", "1.0.0", PLATFORM)
            .join(".codebase-installed"),
        format!("{other}\n"),
    )?;
    let output = repo.run(
        &["exec", "--print-identity", "--platform", PLATFORM],
        &[],
        &[],
    )?;
    assert_eq!(code(&output), 4, "{}", err(&output));
    assert!(
        err(&output).contains(&format!("error[{TREE_NOT_LOCKED}]")),
        "{}",
        err(&output)
    );
    // The marker and the lock together: another archive, another hash.
    repo.write(
        "codebase.lock",
        &lock_text(&entries(PLATFORM, &other, "1.0.0"))?,
    )?;
    let archive = hash(&identity(&repo)?);
    assert_ne!(archive, original);

    // Back to the first archive: the first hash.
    std::fs::write(
        repo.tree("acme", "1.0.0", PLATFORM)
            .join(".codebase-installed"),
        format!("{SHA_ACME}\n"),
    )?;
    repo.write(
        "codebase.lock",
        &lock_text(&entries(PLATFORM, SHA_ACME, "1.0.0"))?,
    )?;
    assert_eq!(hash(&identity(&repo)?), original);

    // Another version of `acme`, same archive.
    repo.write("codebase.toml", &CONTRACT.replace("1.0.0", "1.0.1"))?;
    repo.install("acme", "1.0.1", PLATFORM, SHA_ACME)?;
    repo.write(
        "codebase.lock",
        &lock_text(&entries(PLATFORM, SHA_ACME, "1.0.1"))?,
    )?;
    let version = hash(&identity(&repo)?);
    assert_ne!(version, original);
    assert_ne!(version, archive);
    repo.write("codebase.toml", CONTRACT)?;
    repo.write(
        "codebase.lock",
        &lock_text(&entries(PLATFORM, SHA_ACME, "1.0.0"))?,
    )?;
    assert_eq!(hash(&identity(&repo)?), original);

    // One byte of `rust-toolchain.toml`, the channel unchanged: the file's hash is in it.
    repo.write(
        "rust-toolchain.toml",
        &RUST_TOOLCHAIN.replace("minimal", "minimaL"),
    )?;
    let native = hash(&identity(&repo)?);
    assert_ne!(native, original);
    // Another channel.
    repo.write(
        "rust-toolchain.toml",
        &RUST_TOOLCHAIN.replace("1.93.0", "1.93.1"),
    )?;
    let channel = identity(&repo)?;
    assert!(channel.contains(" channel=1.93.1 "), "{channel}");
    assert_ne!(hash(&channel), native);
    repo.write("rust-toolchain.toml", RUST_TOOLCHAIN)?;
    assert_eq!(hash(&identity(&repo)?), original);
    Ok(())
}

#[test]
fn a_native_file_that_cannot_be_read_is_an_error() -> Test {
    let repo = repo("native", PLATFORM)?;
    std::fs::remove_file(repo.dir.join("go.mod"))?;
    let output = repo.run(
        &["exec", "--print-identity", "--platform", PLATFORM],
        &[],
        &[],
    )?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert!(
        err(&output).contains(&format!("error[{NATIVE_PIN}]")),
        "{}",
        err(&output)
    );
    assert!(err(&output).contains("`go.mod`"), "{}", err(&output));
    // A file with no pin in it.
    repo.write("go.mod", "module example.invalid/acme\n")?;
    let output = repo.run(
        &["exec", "--print-identity", "--platform", PLATFORM],
        &[],
        &[],
    )?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert!(err(&output).contains(&format!("error[{NATIVE_PIN}]")));
    Ok(())
}

#[test]
fn print_identity_runs_no_process() -> Test {
    let Some(platform) = Platform::current().map(Platform::id) else {
        eprintln!("skipped: this machine is not one of the platforms of the tools");
        return Ok(());
    };
    let repo = repo("noprocess", platform)?;
    let mark = repo.root.join("ran");
    let mark_text = mark.to_string_lossy().into_owned();
    let env = [(TOOL_VARIABLE, "1"), (MARK_VARIABLE, mark_text.as_str())];
    let mut args = vec!["exec", "--print-identity", "--", "acme"];
    args.extend_from_slice(&TOOL_ARGS);
    let output = repo.run(&args, &env, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert!(
        out(&output).starts_with("codebase-identity/1\n"),
        "{}",
        out(&output)
    );
    assert!(!mark.exists(), "--print-identity ran the command");

    // The same command without the flag runs the tool, which leaves its file.
    let mut args = vec!["exec", "--", "acme"];
    args.extend_from_slice(&TOOL_ARGS);
    let output = repo.run(&args, &env, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert!(
        mark.exists(),
        "the fixture tool did not run: {}",
        out(&output)
    );
    Ok(())
}

#[test]
fn a_native_file_with_crlf_line_ends_has_the_identity_of_its_lf_copy() -> Test {
    let repo = repo("crlf", PLATFORM)?;
    let lf = identity(&repo)?;
    repo.write("rust-toolchain.toml", &RUST_TOOLCHAIN.replace('\n', "\r\n"))?;
    repo.write("go.mod", &GO_MOD.replace('\n', "\r\n"))?;
    assert_eq!(identity(&repo)?, lf);
    assert_eq!(lf, expected("identity-tools.txt")?);
    Ok(())
}

#[test]
fn a_native_file_that_is_not_utf8_is_an_error() -> Test {
    let repo = repo("utf8", PLATFORM)?;
    std::fs::write(
        repo.dir.join("go.mod"),
        b"module example.invalid/\xff\n\ngo 1.23.0\n",
    )?;
    let output = repo.run(
        &["exec", "--print-identity", "--platform", PLATFORM],
        &[],
        &[],
    )?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert!(
        err(&output).contains(&format!("error[{NATIVE_PIN}]")),
        "{}",
        err(&output)
    );
    assert!(err(&output).contains("UTF-8"), "{}", err(&output));
    Ok(())
}
