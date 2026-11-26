//! Milestone J1 acceptance check (MIS-0016): `GUIDE.md` is a pure, golden-tested function of
//! the state.
//!
//! Every `tests/fixtures/update/states/<case>/state.json` has a guide in
//! `tests/golden/update/<case>/GUIDE.md`, compared byte for byte. The states are written by
//! hand, not by an update: the guide reads nothing else.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_update::{GUIDE_HEADER, State, guide};

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests")
}

fn cases() -> Result<Vec<String>, Box<dyn Error>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(root().join("fixtures/update/states"))? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

fn state_of(case: &str) -> Result<State, Box<dyn Error>> {
    let path = root()
        .join("fixtures/update/states")
        .join(case)
        .join("state.json");
    let text = fs::read_to_string(path)?;
    State::parse(&text).map_err(|why| format!("{case}: {why}").into())
}

fn golden(case: &str) -> Result<String, Box<dyn Error>> {
    let path = root().join("golden/update").join(case).join("GUIDE.md");
    Ok(fs::read_to_string(&path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .replace("\r\n", "\n"))
}

/// The lines of the first fenced block after the line `heading`.
fn block_after(text: &str, heading: &str) -> Vec<String> {
    let mut lines = text.lines().skip_while(|line| *line != heading);
    let mut block = Vec::new();
    let mut inside = false;
    for line in lines.by_ref() {
        if line.starts_with("```") {
            if inside {
                break;
            }
            inside = true;
        } else if inside {
            block.push(line.to_owned());
        }
    }
    block
}

#[test]
fn the_cases_of_the_contract_are_there() -> Test {
    let names = cases()?;
    for wanted in [
        "one-file",
        "two-layers",
        "special-kinds",
        "migration",
        "failed-continue",
        "long-diff",
        "legacy",
    ] {
        assert!(
            names.iter().any(|name| name == wanted),
            "{wanted} in {names:?}"
        );
    }
    Ok(())
}

#[test]
fn each_state_gives_its_golden_guide() -> Test {
    for case in cases()? {
        let text = guide(&state_of(&case)?);
        assert_eq!(text, golden(&case)?, "the guide of `{case}`");
    }
    Ok(())
}

#[test]
fn every_guide_is_well_formed() -> Test {
    for case in cases()? {
        let state = state_of(&case)?;
        let text = guide(&state);
        assert_eq!(text.lines().next(), Some(GUIDE_HEADER), "{case}");
        assert_eq!(GUIDE_HEADER, "<!-- codebase-update-guide/1 -->");
        assert!(!text.contains('\r'), "{case}: no carriage return");
        assert!(
            text.ends_with('\n') && !text.ends_with("\n\n"),
            "{case}: one final newline"
        );
        assert!(!text.contains('\u{1b}'), "{case}: no terminal colour");
        assert_eq!(text, guide(&state), "{case}: a pure function");

        // "Files to edit" is exactly the allowed paths, sorted, so that a program can read it.
        let listed = block_after(&text, "## Files to edit");
        let mut allowed = state.allowed.clone();
        allowed.sort();
        assert_eq!(listed, allowed, "{case}: the block of files to edit");

        // The sections come in the order of the contract.
        let headings: Vec<&str> = text
            .lines()
            .filter(|line| line.starts_with("## "))
            .collect();
        let position = |name: &str| headings.iter().position(|line| *line == name);
        let order = [
            "## Goal",
            "## Files to edit",
            "## Conflicts",
            "## Migrations that ran",
            "## Findings to fix",
            "## Rules of resolution",
            "## How to finish",
        ];
        let found: Vec<usize> = order.iter().filter_map(|name| position(name)).collect();
        assert!(
            found.windows(2).all(|pair| pair[0] < pair[1]),
            "{case}: {headings:?}"
        );
        for needed in [
            "## Goal",
            "## Files to edit",
            "## Rules of resolution",
            "## How to finish",
        ] {
            assert!(position(needed).is_some(), "{case}: {needed}");
        }
        // One section per conflicted file, and the three versions of each (a state written
        // before the handoff has none to point to).
        for path in &state.conflicts {
            assert!(text.contains(&format!("### `{path}`")), "{case}: {path}");
            let recorded = state
                .path(path)
                .and_then(|entry| entry.conflict.as_ref())
                .is_some_and(|conflict| conflict.versions.is_some());
            assert_eq!(
                text.contains(&format!(".codebase/update/conflicts/{path}/")),
                recorded,
                "{case}: the versions of {path}"
            );
        }
        // Nothing of the machine.
        for forbidden in ["/tmp", "/home/", "/Users/", "C:\\", "\\\\"] {
            assert!(!text.contains(forbidden), "{case}: {forbidden}");
        }
    }
    Ok(())
}

#[test]
fn a_long_local_diff_is_cut_at_200_lines() -> Test {
    let text = guide(&state_of("long-diff")?);
    let shown = block_after(&text, "#### What your side changed");
    assert_eq!(shown.len(), 200, "{text}");
    assert!(
        text.contains("more lines"),
        "a pointer to the files: {text}"
    );
    // The pointer names the files that hold everything.
    assert!(text.contains(".codebase/update/conflicts/LIST.md/yours"));
    Ok(())
}

#[test]
fn the_guide_says_what_each_kind_of_conflict_is() -> Test {
    let text = guide(&state_of("special-kinds")?);
    for needed in [
        "no base: the base could not be reproduced, `CBK-0412`",
        "removed upstream",
        "removed here",
        "Binary",
        "logo.png.upstream",
    ] {
        assert!(text.contains(needed), "{needed}: {text}");
    }
    let text = guide(&state_of("two-layers")?);
    for needed in [
        "tools.fmt.indent",
        "The layer `kit` has no changelog.",
        "agents/kit",
        "## [1.2.0] - 2026-03-01",
        "## [1.1.0]",
    ] {
        assert!(text.contains(needed), "{needed}: {text}");
    }
    assert!(
        !text.contains("## 1.0.0"),
        "the section of the old version is not part of the excerpt"
    );
    Ok(())
}

#[test]
fn a_guide_after_a_failed_continue_lists_the_findings() -> Test {
    let text = guide(&state_of("failed-continue")?);
    for needed in [
        "## Findings to fix",
        "`POLICY.md:1`",
        "policy-title",
        "`docs/ARCHITECTURE.md`",
        "architecture-lists-projects",
    ] {
        assert!(text.contains(needed), "{needed}: {text}");
    }
    let without = guide(&state_of("one-file")?);
    assert!(!without.contains("## Findings to fix"));
    Ok(())
}

#[test]
fn a_migration_is_listed_with_its_origin() -> Test {
    let text = guide(&state_of("migration")?);
    assert!(text.contains("## Migrations that ran"));
    assert!(text.contains("docs/a.md moved to docs/guide.md"));
    assert!(text.contains("base/2.0.0/rename-guide"));
    Ok(())
}

#[test]
fn a_state_without_the_new_fields_still_gives_a_guide() -> Test {
    let text = guide(&state_of("legacy")?);
    assert!(text.contains("### `POLICY.md`"));
    assert!(text.contains("not recorded"), "{text}");
    Ok(())
}
