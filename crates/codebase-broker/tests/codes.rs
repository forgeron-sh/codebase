//! The codes of the broker follow those of `codebase run`, are unique, and each is described
//! once in `docs/resources.md` (DEC-0039).

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_broker::codes;

#[test]
fn every_code_is_new_unique_and_described_once_in_docs_resources() -> Result<(), Box<dyn Error>> {
    let unique: BTreeSet<&str> = codes::ALL.iter().copied().collect();
    assert_eq!(unique.len(), codes::ALL.len(), "a code is listed twice");
    // The last code of `codebase run` (MIS-0026) is CBK-0535: these follow it.
    for (index, code) in codes::ALL.iter().enumerate() {
        assert_eq!(*code, format!("CBK-{:04}", 536 + index));
    }
    let docs =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/resources.md"))?;
    for code in codes::ALL {
        let described = docs
            .lines()
            .filter(|line| line.starts_with(&format!("- {code}: ")))
            .count();
        assert_eq!(
            described, 1,
            "{code} is described {described} times in docs/resources.md"
        );
    }
    Ok(())
}
