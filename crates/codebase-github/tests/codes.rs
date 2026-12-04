//! MIS-0040, milestone J5: the codes of the mission, `CBK-0540` and `CBK-0541` of the SARIF
//! output (`codebase-report`) and those of this crate, are in the mission's range, one after the
//! other, and each is described once in `docs/ci.md` (DEC-0039).

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_github::codes;

#[test]
fn every_code_is_in_the_range_unique_and_described_once_in_docs_ci() -> Result<(), Box<dyn Error>> {
    let unique: BTreeSet<&str> = codes::ALL.iter().copied().collect();
    assert_eq!(unique.len(), codes::ALL.len(), "a code is listed twice");
    // CBK-0540 and CBK-0541 are the SARIF output's; this crate's follow them.
    for (index, code) in codes::ALL.iter().enumerate() {
        assert_eq!(*code, format!("CBK-{:04}", 542 + index));
    }
    assert!(
        codes::ALL.len() <= 18,
        "the mission's range ends at CBK-0559"
    );
    let docs = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/ci.md"))?;
    for code in ["CBK-0540", "CBK-0541"].into_iter().chain(codes::ALL) {
        let described = docs
            .lines()
            .filter(|line| line.starts_with(&format!("- {code}: ")))
            .count();
        assert_eq!(
            described, 1,
            "{code} is described {described} times in docs/ci.md"
        );
    }
    Ok(())
}
