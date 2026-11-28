//! Milestone J5 acceptance check: every error code of the crate is listed once in
//! `docs/fetch.md`, in order from `CBK-0456`, and none is used by another crate (NB-0006).

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_fetch::codes;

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
fn the_codes_are_distinct_and_run_from_0456_without_a_gap() {
    let unique: BTreeSet<&str> = codes::ALL.iter().copied().collect();
    assert_eq!(unique.len(), codes::ALL.len(), "a code is listed twice");
    for (index, code) in codes::ALL.iter().enumerate() {
        assert_eq!(*code, format!("CBK-{:04}", 456 + index));
    }
}

#[test]
fn every_code_is_defined_in_the_registry_and_listed_once_in_the_documentation() -> Test {
    // The registry: the source of the constants holds exactly the codes of `ALL`.
    let source = fs::read_to_string(repo().join("crates/codebase-fetch/src/error.rs"))?;
    let defined: BTreeSet<String> = source
        .lines()
        .filter(|line| line.contains("pub const") && line.contains("\"CBK-"))
        .flat_map(codes_in)
        .collect();
    let all: BTreeSet<String> = codes::ALL.iter().map(|code| (*code).to_owned()).collect();
    assert_eq!(defined, all);

    // The documentation: one definition line, `- CBK-nnnn: ...`, for each, and no other.
    let docs = fs::read_to_string(repo().join("docs/fetch.md"))?;
    let lines: Vec<&str> = docs.lines().filter(|l| l.starts_with("- CBK-")).collect();
    assert_eq!(lines.len(), codes::ALL.len(), "{lines:?}");
    for code in codes::ALL {
        let count = lines
            .iter()
            .filter(|line| line.starts_with(&format!("- {code}: ")))
            .count();
        assert_eq!(count, 1, "{code} is listed {count} times in docs/fetch.md");
    }
    Ok(())
}

#[test]
fn no_other_crate_and_no_other_document_uses_a_code_of_this_crate() -> Test {
    let ours: BTreeSet<&str> = codes::ALL.iter().copied().collect();
    let mut files = Vec::new();
    for entry in fs::read_dir(repo().join("crates"))? {
        let krate = entry?.path();
        if krate.file_name().and_then(|n| n.to_str()) == Some("codebase-fetch") {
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
    // The other documents of the repository that define codes: `docs/*.md` but this one.
    for entry in fs::read_dir(repo().join("docs"))? {
        let path = entry?.path();
        if path.file_name().and_then(|n| n.to_str()) == Some("fetch.md") {
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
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

    // And the first code of this crate is the one after the last of `codebase-tools`.
    let last_of_tools = codebase_tools::codes::ALL
        .last()
        .copied()
        .unwrap_or_default();
    assert_eq!(last_of_tools, "CBK-0455");
    assert_eq!(codes::ALL.first().copied(), Some("CBK-0456"));
    Ok(())
}
