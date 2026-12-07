//! The fixture of the tests of the first config renderer (MIS-0100): the official layers `base`
//! and `rust` on crates whose files `rustfmt` would or would not change.

#![allow(dead_code)]

use std::error::Error;
use std::fs;

use super::engines::write;
use super::{Scratch, code, codebase, copy_dir, err, git, repo_root};

/// A line of 90 columns at an indent of two: `rustfmt` leaves it alone at the default width
/// (100) and moves the string to the next line at a width of 80.
pub fn long_file() -> String {
    format!(
        "pub fn f() -> &'static str {{\n  let message = \"{}\";\n  message\n}}\n",
        "x".repeat(71)
    )
}

/// The official layers on the crates `names`, each a library that requires `format`, with
/// `contract` added to `codebase.toml` and `files` added to the repository.
pub fn repository(
    names: &[&str],
    contract: &str,
    files: &[(&str, &str)],
) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("engine-config")?;
    let dir = &scratch.0;
    copy_dir(&repo_root().join("layers"), &dir.join("layers"))?;
    let members: Vec<String> = names.iter().map(|n| format!("\"crates/{n}\"")).collect();
    write(
        dir,
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [{}]\nresolver = \"2\"\n",
            members.join(", ")
        ),
    )?;
    for name in names {
        write(
            dir,
            &format!("crates/{name}/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
        )?;
        write(dir, &format!("crates/{name}/src/lib.rs"), &long_file())?;
    }
    write(
        dir,
        "rust-toolchain.toml",
        &fs::read_to_string(repo_root().join("rust-toolchain.toml"))?,
    )?;
    for (path, text) in files {
        write(dir, path, text)?;
    }
    write(
        dir,
        "codebase.toml",
        &format!(
            "schema = 1\nextends = [\"path:layers/base\", \"path:layers/rust\"]\n\n\
             [toolchain]\nrust = {{ from = \"rust-toolchain.toml\" }}\n\n\
             [ecosystems.cargo]\nprojects = \"members\"\n\n\
             [kinds.library]\npaths = [\"crates/*\"]\nlanguage = \"rust\"\nrequires_capabilities = [\"format\"]\n\n{contract}"
        ),
    )?;
    git(dir, &["init", "-q"])?;
    let locked = codebase(dir, &["lock"])?;
    assert_eq!(code(&locked), 0, "{}", err(&locked));
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", "fixture"])?;
    Ok(scratch)
}

pub fn project(name: &str, body: &str) -> String {
    format!("[project.\"crates/{name}\".capabilities.format]\n{body}\n")
}

