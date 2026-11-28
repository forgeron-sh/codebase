//! Every code of `codebase_store::exec_codes` (MIS-0023) follows the store's own codes without a
//! gap, and is described once in `docs/exec.md`, which describes no other code.

use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_store::{codes, exec_codes};

#[test]
fn the_codes_follow_those_of_the_store_and_are_described_once_in_docs_exec()
-> Result<(), Box<dyn Error>> {
    let number = |code: &str| -> usize {
        code.strip_prefix("CBK-")
            .and_then(|digits| digits.parse().ok())
            .unwrap_or_default()
    };
    let last_of_store = codes::ALL.last().map_or(0, |code| number(code));
    assert!(last_of_store > 0);
    for (index, code) in exec_codes::ALL.iter().enumerate() {
        assert_eq!(number(code), last_of_store + 1 + index, "{code}");
    }
    let docs =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/exec.md"))?;
    let lines: Vec<&str> = docs.lines().filter(|l| l.starts_with("- CBK-")).collect();
    assert_eq!(lines.len(), exec_codes::ALL.len(), "{lines:#?}");
    for code in exec_codes::ALL {
        let count = lines
            .iter()
            .filter(|line| line.starts_with(&format!("- {code}: ")))
            .count();
        assert_eq!(
            count, 1,
            "{code} is described {count} times in docs/exec.md"
        );
    }
    Ok(())
}
