//! The pieces `codebase explain hash` prints (MIS-0054 K4): the digest of each component of a
//! key, and the digest of the list of files of a dependency project (DEC-0060 4, `dep_projects`).

use std::fs;
use std::path::Path;

use codebase_cache::key::{
    Components, FileEntry, InputFile, Link, Sum, file_list_digest, header, parts, preimage,
};
use serde::Deserialize;

type Test = Result<(), Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Golden {
    components: Components,
}

fn components(name: &str) -> Result<Components, Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/cache/key-schema-1")
        .join(name);
    let golden: Golden = serde_json::from_str(&fs::read_to_string(path)?)?;
    Ok(golden.components)
}

#[test]
fn the_preimage_is_the_header_then_the_parts_in_order() -> Test {
    for name in [
        "01-minimal.json",
        "14-inputs-unsorted.json",
        "25-everything.json",
    ] {
        let c = components(name)?;
        let mut joined = header();
        for part in parts(&c) {
            joined.extend_from_slice(&part.bytes);
        }
        assert_eq!(joined, preimage(&c), "{name}");
    }
    Ok(())
}

#[test]
fn the_parts_are_named_in_the_order_of_dec_0060() -> Test {
    let c = components("25-everything.json")?;
    let names: Vec<&str> = parts(&c).iter().map(|p| p.name).collect();
    assert_eq!(
        names,
        [
            "platform",
            "task",
            "command",
            "cwd",
            "toolchain",
            "env_hashed",
            "env_pass_names",
            "env_files",
            "inputs",
            "input_symlinks",
            "dep_keys",
            "dep_projects",
            "manifests",
            "lockfiles",
            "global",
            "outputs_decl",
            "options",
        ]
    );
    // The count of a list part is its length; the others have none.
    let counted: Vec<(&str, Option<usize>)> = parts(&c)
        .iter()
        .filter(|p| p.count.is_some())
        .map(|p| (p.name, p.count))
        .collect();
    assert!(counted.contains(&("inputs", Some(2))), "{counted:?}");
    assert!(counted.contains(&("env_files", Some(1))), "{counted:?}");
    assert!(!counted.iter().any(|(name, _)| *name == "platform"));
    Ok(())
}

#[test]
fn a_part_changes_when_its_component_does_and_the_others_do_not() -> Test {
    let one = components("25-everything.json")?;
    let mut two = one.clone();
    two.cwd.push('x');
    let (a, b) = (parts(&one), parts(&two));
    for (before, after) in a.iter().zip(&b) {
        assert_eq!(
            before.bytes == after.bytes,
            before.name != "cwd",
            "{}",
            before.name
        );
    }
    Ok(())
}

fn file(path: &str, executable: bool, content: &str) -> FileEntry {
    FileEntry::File(InputFile {
        path: path.to_owned(),
        executable,
        digest: Sum::of(content.as_bytes()),
    })
}

fn link(path: &str, target: &str) -> FileEntry {
    FileEntry::Link(Link {
        path: path.to_owned(),
        target: target.to_owned(),
    })
}

/// The digest of this list was computed apart from the crate, by a script that encodes it as
/// `docs/cache.md` describes.
#[test]
fn the_digest_of_a_file_list_is_frozen_and_does_not_depend_on_the_order() {
    let list = [
        file("crates/core/src/lib.rs", false, "lib"),
        link("crates/core/current", "src"),
        file("crates/core/build.sh", true, "sh"),
    ];
    let expected = "dfa2bb8e8236e2ec0384a0b79a35b6863281237b1fa02ca1b69e080267264dc3";
    assert_eq!(file_list_digest(&list).hex(), expected);
    let reversed = [list[2].clone(), list[1].clone(), list[0].clone()];
    assert_eq!(file_list_digest(&reversed).hex(), expected);
}

#[test]
fn the_digest_of_a_file_list_sees_a_byte_a_mode_a_target_a_name_and_a_kind() {
    let base = [file("a", false, "x"), link("l", "a")];
    let digest = file_list_digest(&base);
    for (what, other) in [
        ("a byte", [file("a", false, "y"), link("l", "a")]),
        ("the executable bit", [file("a", true, "x"), link("l", "a")]),
        ("a target", [file("a", false, "x"), link("l", "b")]),
        ("a name", [file("b", false, "x"), link("l", "a")]),
        ("a kind", [file("a", false, "x"), file("l", false, "a")]),
    ] {
        assert_ne!(file_list_digest(&other), digest, "{what}");
    }
    assert_ne!(file_list_digest(&[]), digest);
    assert_ne!(file_list_digest(&base[..1]), digest);
}
