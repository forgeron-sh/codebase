//! Every error code of the crate is listed once in `docs/store.md`, in order from `CBK-0493`
//! (the code after the last one of `codebase-fetch`), and none is used by another crate.

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_store::codes;

type Test = Result<(), Box<dyn Error>>;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every `CBK-` followed by four digits in a text.
fn codes_in(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("CBK-") {
        let tail = rest.get(at + 4..).unwrap_or_default();
        let digits: String = tail.chars().take(4).collect();
        if digits.len() == 4 && digits.chars().all(|c| c.is_ascii_digit()) {
            found.push(format!("CBK-{digits}"));
        }
        rest = tail;
    }
    found
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            rust_files(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    Ok(())
}

#[test]
fn the_codes_follow_those_of_codebase_fetch_without_a_gap() {
    let unique: BTreeSet<&str> = codes::ALL.iter().copied().collect();
    assert_eq!(unique.len(), codes::ALL.len(), "a code is listed twice");
    // The number after the last code of `codebase-fetch`, read from its registry (a code of
    // that crate is never written in another one).
    let last_of_fetch: usize = codebase_fetch::codes::ALL
        .last()
        .and_then(|code| code.strip_prefix("CBK-"))
        .and_then(|digits| digits.parse().ok())
        .unwrap_or_default();
    assert!(last_of_fetch > 0);
    for (index, code) in codes::ALL.iter().enumerate() {
        assert_eq!(*code, format!("CBK-{:04}", last_of_fetch + 1 + index));
    }
    assert_eq!(codes::ALL.first().copied(), Some("CBK-0493"));
}

#[test]
fn every_code_is_defined_in_the_registry_and_listed_once_in_the_documentation() -> Test {
    let source = fs::read_to_string(repo().join("crates/codebase-store/src/error.rs"))?;
    let defined: BTreeSet<String> = source
        .lines()
        .filter(|line| line.contains("pub const") && line.contains("\"CBK-"))
        .flat_map(codes_in)
        .collect();
    let all: BTreeSet<String> = codes::ALL.iter().map(|code| (*code).to_owned()).collect();
    assert_eq!(defined, all);

    let docs = fs::read_to_string(repo().join("docs/store.md"))?;
    let lines: Vec<&str> = docs.lines().filter(|l| l.starts_with("- CBK-")).collect();
    assert_eq!(lines.len(), codes::ALL.len(), "{lines:?}");
    for code in codes::ALL {
        let count = lines
            .iter()
            .filter(|line| line.starts_with(&format!("- {code}: ")))
            .count();
        assert_eq!(count, 1, "{code} is listed {count} times in docs/store.md");
    }
    Ok(())
}

#[test]
fn no_other_crate_and_no_other_document_uses_a_code_of_this_crate() -> Test {
    let ours: BTreeSet<&str> = codes::ALL.iter().copied().collect();
    let mut files = Vec::new();
    for entry in fs::read_dir(repo().join("crates"))? {
        let krate = entry?.path();
        if krate.file_name().and_then(|n| n.to_str()) == Some("codebase-store") {
            continue;
        }
        rust_files(&krate, &mut files)?;
    }
    rust_files(&repo().join("xtask"), &mut files)?;
    assert!(files.len() > 50, "only {} files were scanned", files.len());
    let mut clashes = Vec::new();
    for file in &files {
        for code in codes_in(&fs::read_to_string(file)?) {
            if ours.contains(code.as_str()) {
                clashes.push(format!("{code} in {}", file.display()));
            }
        }
    }
    for entry in fs::read_dir(repo().join("docs"))? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if name == "store.md" || path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        for line in fs::read_to_string(&path)?
            .lines()
            .filter(|l| l.starts_with("- CBK-"))
        {
            for code in codes_in(line) {
                if ours.contains(code.as_str()) {
                    clashes.push(format!("{code} defined in {}", path.display()));
                }
            }
        }
    }
    assert!(clashes.is_empty(), "{clashes:#?}");
    Ok(())
}
