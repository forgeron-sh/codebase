//! The codes of `codebase run` follow those of the plan, are unique, and each is described
//! once in `docs/run.md` (DEC-0039).

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_run::codes;

#[test]
fn every_code_is_new_unique_and_described_once_in_docs_run() -> Result<(), Box<dyn Error>> {
    let unique: BTreeSet<&str> = codes::ALL.iter().copied().collect();
    assert_eq!(unique.len(), codes::ALL.len(), "a code is listed twice");
    // The last code of the plan (MIS-0025) is CBK-0526: these follow it, one after the other,
    // but for CBK-0528, removed when `run` learned to run services (MIS-0122).
    for (index, code) in codes::ALL.iter().enumerate() {
        let number = 527 + index + usize::from(index > 0);
        assert_eq!(*code, format!("CBK-{number:04}"));
    }
    assert!(!codes::ALL.contains(&"CBK-0528"));
    let docs = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/run.md"))?;
    for code in codes::ALL {
        let described = docs
            .lines()
            .filter(|line| line.starts_with(&format!("- {code}: ")))
            .count();
        assert_eq!(
            described, 1,
            "{code} is described {described} times in docs/run.md"
        );
    }
    Ok(())
}

/// MIS-0041: the codes of the reports and of the run's JSON are in the mission's range
/// (CBK-0560 to CBK-0579), after the contract's `reports` error CBK-0560, one after the other,
/// and each, with CBK-0560, is described once in `docs/run.md`.
#[test]
fn the_codes_of_the_reports_are_described_once_in_docs_run() -> Result<(), Box<dyn Error>> {
    for (index, code) in codes::REPORTS_ALL.iter().enumerate() {
        assert_eq!(*code, format!("CBK-{:04}", 561 + index));
    }
    let docs = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/run.md"))?;
    for code in std::iter::once("CBK-0560").chain(codes::REPORTS_ALL) {
        let described = docs
            .lines()
            .filter(|line| line.starts_with(&format!("- {code}: ")))
            .count();
        assert_eq!(
            described, 1,
            "{code} is described {described} times in docs/run.md"
        );
    }
    Ok(())
}

/// MIS-0122: the codes of the long-running tasks are in the range CBK-0685 to CBK-0689, one after
/// the other, and each is described once in `docs/run.md`.
#[test]
fn the_codes_of_the_services_are_described_once_in_docs_run() -> Result<(), Box<dyn Error>> {
    for (index, code) in codes::SERVICES_ALL.iter().enumerate() {
        assert_eq!(*code, format!("CBK-{:04}", 685 + index));
    }
    assert!(codes::SERVICES_ALL.len() <= 5);
    let docs = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/run.md"))?;
    for code in codes::SERVICES_ALL {
        let described = docs
            .lines()
            .filter(|line| line.starts_with(&format!("- {code}: ")))
            .count();
        assert_eq!(
            described, 1,
            "{code} is described {described} times in docs/run.md"
        );
    }
    assert!(!docs.contains("CBK-0528"), "CBK-0528 is removed");
    assert!(
        !docs
            .lines()
            .any(|line| line.contains("persistent") && line.contains("refuse")),
        "a persistent task is no longer refused"
    );
    Ok(())
}
