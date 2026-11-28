//! Milestone J2 acceptance check (MIS-0024, NB-0019): `codebase lock` keeps what it cannot
//! read. A lock that parses keeps its `[[tool]]` entries byte for byte; a lock that exists and
//! cannot be read as a lock is refused with exit 2, a message naming `codebase.lock`, and the
//! file as it was; with no lock, one is created as before.
//!
//! The tools are those of `tests/expect/tools/lock-two-tools.toml` (MIS-0019): `acme-scan` was
//! made from a manifest hash that is not the one of its fixture, a failure of `codebase check`
//! that `codebase lock` does not look at.

mod support;

use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::Output;

use support::{Scratch, Test, code, codebase, err, repo_root, tree};

const CONTRACT: &str = "schema = 1\n";

/// The `[[tool]]` entries of the lock of MIS-0019, without its layer and its files.
fn two_tools() -> Result<String, Box<dyn Error>> {
    let text = fs::read_to_string(repo_root().join("tests/expect/tools/lock-two-tools.toml"))?
        .replace("\r\n", "\n");
    let start = text.find("[[tool]]").ok_or("no tool")?;
    let end = text.find("\n[files.").ok_or("no files")?;
    Ok(text.get(start..end).ok_or("slice")?.to_owned())
}

/// A directory with the contract and, when given, the lock.
fn repo(lock: Option<&[u8]>) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("lock-keeps")?;
    fs::write(scratch.0.join("codebase.toml"), CONTRACT)?;
    if let Some(lock) = lock {
        fs::write(scratch.0.join("codebase.lock"), lock)?;
    }
    Ok(scratch)
}

/// The command refused the lock, said why and how out, and left it as it was.
fn assert_refused(dir: &Path, output: &Output, before: &[u8]) -> Test {
    let stderr = err(output);
    assert_eq!(code(output), 2, "{stderr}");
    assert!(stderr.contains("codebase.lock"), "{stderr}");
    assert!(
        stderr.contains("fix or remove the file by hand"),
        "{stderr}"
    );
    assert_eq!(fs::read(dir.join("codebase.lock"))?, before);
    assert_eq!(names(dir)?, ["codebase.lock", "codebase.toml"]);
    Ok(())
}

fn names(dir: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        out.push(entry?.file_name().to_string_lossy().into_owned());
    }
    out.sort();
    Ok(out)
}

#[test]
fn a_lock_with_two_tools_keeps_them_byte_for_byte() -> Test {
    let lock = format!("version = 1\n\n{}", two_tools()?);
    let scratch = repo(Some(lock.as_bytes()))?;
    let output = codebase(&scratch.0, &["lock"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(fs::read_to_string(scratch.0.join("codebase.lock"))?, lock);
    assert_eq!(names(&scratch.0)?, ["codebase.lock", "codebase.toml"]);
    Ok(())
}

#[test]
fn a_lock_that_is_not_valid_toml_is_refused_and_left_as_it_was() -> Test {
    let lock = format!("version = 1\n\n{}\n[[tool\n", two_tools()?);
    let scratch = repo(Some(lock.as_bytes()))?;
    let output = codebase(&scratch.0, &["lock"])?;
    assert_refused(&scratch.0, &output, lock.as_bytes())
}

#[test]
fn a_lock_of_another_version_is_refused_and_left_as_it_was() -> Test {
    let lock = format!("version = 2\n\n{}", two_tools()?);
    let scratch = repo(Some(lock.as_bytes()))?;
    let output = codebase(&scratch.0, &["lock"])?;
    assert_refused(&scratch.0, &output, lock.as_bytes())
}

#[test]
fn a_lock_with_an_unknown_key_is_refused_and_left_as_it_was() -> Test {
    let lock = format!("version = 1\nunknown = true\n\n{}", two_tools()?);
    let scratch = repo(Some(lock.as_bytes()))?;
    let output = codebase(&scratch.0, &["lock"])?;
    assert_refused(&scratch.0, &output, lock.as_bytes())
}

#[test]
fn a_lock_that_is_not_utf8_is_refused_and_left_as_it_was() -> Test {
    let lock = b"version = 1\n# \xff\xfe\n";
    let scratch = repo(Some(lock))?;
    let output = codebase(&scratch.0, &["lock"])?;
    assert_refused(&scratch.0, &output, lock)
}

#[test]
fn a_lock_that_is_a_directory_is_refused_and_left_as_it_was() -> Test {
    let scratch = repo(None)?;
    fs::create_dir(scratch.0.join("codebase.lock"))?;
    let output = codebase(&scratch.0, &["lock"])?;
    let stderr = err(&output);
    assert_eq!(code(&output), 2, "{stderr}");
    assert!(stderr.contains("codebase.lock"), "{stderr}");
    assert!(
        stderr.contains("fix or remove the file by hand"),
        "{stderr}"
    );
    assert!(scratch.0.join("codebase.lock").is_dir());
    assert_eq!(names(&scratch.0)?, ["codebase.lock", "codebase.toml"]);
    Ok(())
}

#[test]
fn with_no_lock_one_is_created_as_before() -> Test {
    let scratch = repo(None)?;
    let output = codebase(&scratch.0, &["lock"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        fs::read_to_string(scratch.0.join("codebase.lock"))?,
        "version = 1\n"
    );
    assert_eq!(names(&scratch.0)?, ["codebase.lock", "codebase.toml"]);
    Ok(())
}

#[test]
fn the_lock_of_this_repository_is_written_again_byte_for_byte() -> Test {
    // The contract, the lock and the layers of the repository, copied: the command must not
    // change the files of the checkout it runs from.
    let root = repo_root();
    let scratch = Scratch::new("lock-self")?;
    for file in ["codebase.toml", "codebase.lock"] {
        fs::copy(root.join(file), scratch.0.join(file))?;
    }
    for (path, bytes) in tree(&root.join("layers"))? {
        let full = scratch.0.join("layers").join(&path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(full, bytes)?;
    }
    let before = fs::read(scratch.0.join("codebase.lock"))?;
    let output = codebase(&scratch.0, &["lock"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(fs::read(scratch.0.join("codebase.lock"))?, before);
    Ok(())
}
