//! Milestone J4 of MIS-0056 (`design/06` §15 C6): what `cache verify` compares between the record
//! of a task and what it made when run again: the output tree (bytes, executable bits, links, empty
//! directories) and nothing else. The logs may differ (timings), the order of the lists does not
//! matter, and the first difference is named by its path.

use codebase_cache::record::{ActionResult, Digest, OutputDirectory, OutputFile, OutputSymlink};
use codebase_cache::verify::first_difference;

fn file(path: &str, bytes: &[u8], executable: bool) -> OutputFile {
    OutputFile {
        path: path.to_owned(),
        digest: Some(Digest::of(bytes)),
        is_executable: executable,
        ..OutputFile::default()
    }
}

fn link(path: &str, target: &str) -> OutputSymlink {
    OutputSymlink {
        path: path.to_owned(),
        target: target.to_owned(),
        node_properties: None,
    }
}

fn empty_dir(path: &str) -> OutputDirectory {
    OutputDirectory {
        path: path.to_owned(),
        tree_digest: Some(Digest::of(b"empty")),
        ..OutputDirectory::default()
    }
}

fn result(
    files: Vec<OutputFile>,
    links: Vec<OutputSymlink>,
    dirs: Vec<OutputDirectory>,
) -> ActionResult {
    ActionResult {
        output_files: files,
        output_symlinks: links,
        output_directories: dirs,
        ..ActionResult::default()
    }
}

#[test]
fn the_same_outputs_in_any_order_are_not_a_difference() {
    let a = result(
        vec![file("out/a", b"1", false), file("out/b", b"2", true)],
        vec![link("out/l", "a")],
        vec![empty_dir("out/d")],
    );
    let b = result(
        vec![file("out/b", b"2", true), file("out/a", b"1", false)],
        vec![link("out/l", "a")],
        vec![empty_dir("out/d")],
    );
    assert_eq!(first_difference(&a, &b), None);
    assert_eq!(first_difference(&a, &a), None);
}

#[test]
fn the_logs_and_the_metadata_are_not_compared() {
    let mut a = result(vec![file("out/a", b"1", false)], vec![], vec![]);
    let mut b = a.clone();
    a.stdout_digest = Some(Digest::of(b"took 3 ms"));
    b.stdout_digest = Some(Digest::of(b"took 4 ms"));
    a.stderr_raw = b"x".to_vec();
    assert_eq!(first_difference(&a, &b), None);
}

#[test]
fn a_file_whose_bytes_differ_is_named_with_its_two_digests() {
    let a = result(
        vec![file("out/now.txt", b"1700000000", false)],
        vec![],
        vec![],
    );
    let b = result(
        vec![file("out/now.txt", b"1700000001", false)],
        vec![],
        vec![],
    );
    let said = first_difference(&a, &b).unwrap_or_default();
    assert!(said.starts_with("file out/now.txt changed ("), "{said}");
    assert!(
        said.contains(Digest::of(b"1700000000").hash.get(..12).unwrap_or("")),
        "{said}"
    );
    assert!(
        said.contains(Digest::of(b"1700000001").hash.get(..12).unwrap_or("")),
        "{said}"
    );
    // Digests only: the bytes are never in the line.
    assert!(!said.contains("1700000000"), "{said}");
}

#[test]
fn an_executable_bit_a_link_target_and_the_kind_of_a_path_are_differences() {
    let plain = result(vec![file("out/x", b"1", false)], vec![], vec![]);
    let exec = result(vec![file("out/x", b"1", true)], vec![], vec![]);
    let said = first_difference(&plain, &exec).unwrap_or_default();
    assert_eq!(said, "file out/x executable bit changed (off → on)");

    let one = result(vec![], vec![link("out/l", "a")], vec![]);
    let other = result(vec![], vec![link("out/l", "b")], vec![]);
    let said = first_difference(&one, &other).unwrap_or_default();
    assert_eq!(said, "link out/l target changed (a → b)");

    let as_file = result(vec![file("out/p", b"1", false)], vec![], vec![]);
    let as_link = result(vec![], vec![link("out/p", "a")], vec![]);
    let said = first_difference(&as_file, &as_link).unwrap_or_default();
    assert_eq!(said, "out/p was a file and is now a link");
}

#[test]
fn a_path_that_is_missing_or_new_is_a_difference() {
    let a = result(vec![file("out/a", b"1", false)], vec![], vec![]);
    let none = result(vec![], vec![], vec![]);
    assert_eq!(
        first_difference(&a, &none).unwrap_or_default(),
        "file out/a is not made any more"
    );
    assert_eq!(
        first_difference(&none, &a).unwrap_or_default(),
        "file out/a is new: the record does not have it"
    );
    let dir = result(vec![], vec![], vec![empty_dir("out/d")]);
    assert_eq!(
        first_difference(&dir, &none).unwrap_or_default(),
        "empty directory out/d is not made any more"
    );
    assert_eq!(
        first_difference(&none, &dir).unwrap_or_default(),
        "empty directory out/d is new: the record does not have it"
    );
}

#[test]
fn the_first_difference_is_the_first_path_in_order() {
    let a = result(
        vec![
            file("out/c", b"1", false),
            file("out/a", b"1", false),
            file("out/b", b"1", false),
        ],
        vec![],
        vec![],
    );
    let b = result(
        vec![
            file("out/c", b"2", false),
            file("out/a", b"1", false),
            file("out/b", b"2", false),
        ],
        vec![],
        vec![],
    );
    let said = first_difference(&a, &b).unwrap_or_default();
    assert!(said.starts_with("file out/b changed"), "{said}");
}

#[test]
fn a_path_is_escaped_for_a_terminal() {
    let a = result(vec![file("out/\u{1b}[31mred", b"1", false)], vec![], vec![]);
    let none = result(vec![], vec![], vec![]);
    let said = first_difference(&a, &none).unwrap_or_default();
    assert!(!said.contains('\u{1b}'), "{said:?}");
    assert!(said.contains("is not made any more"), "{said}");
}
