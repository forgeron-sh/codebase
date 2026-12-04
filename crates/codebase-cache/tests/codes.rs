//! The codes check of MIS-0055 (J6): every code of the store is described once, in
//! `docs/cache.md`, as a list item that starts with the code, and nowhere else in `docs/`.

use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_cache::store::codes;

fn docs() -> Result<std::path::PathBuf, Box<dyn Error>> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    Ok(manifest.join("..").join("..").join("docs").canonicalize()?)
}

#[test]
fn every_code_of_the_store_is_described_once_in_the_cache_document() -> Result<(), Box<dyn Error>> {
    let text = fs::read_to_string(docs()?.join("cache.md"))?;
    for code in codes::ALL {
        let item = format!("- {code}:");
        let count = text.lines().filter(|line| line.starts_with(&item)).count();
        assert_eq!(count, 1, "{code} must be described once as `{item}`");
    }
    Ok(())
}

#[test]
fn no_other_document_describes_a_code_of_the_store() -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(docs()?)? {
        let path = entry?.path();
        if path.extension().is_none_or(|ext| ext != "md") || path.ends_with("cache.md") {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        for code in codes::ALL {
            let item = format!("- {code}:");
            assert!(
                !text.lines().any(|line| line.starts_with(&item)),
                "{code} is described in {} as well as in docs/cache.md",
                path.display()
            );
        }
    }
    Ok(())
}

#[test]
fn the_codes_are_in_order_and_distinct() {
    let mut seen = codes::ALL.to_vec();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, codes::ALL.to_vec());
}
