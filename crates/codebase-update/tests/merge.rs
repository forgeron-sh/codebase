//! Milestone J2 acceptance check: the three-way text merge is right on hand-written cases.
//! Each case under `tests/fixtures/merge/<case>/` holds `base`, `yours` and `upstream` (a file
//! that is missing is a file that does not exist) and the expected results, all written by
//! hand: `outcome`, then `merged` (clean results) or `markers`, `ours`, `theirs`, `rej`,
//! `rej.diff` and `ranges.markers`, `ranges.ours`, `ranges.theirs` (conflicts).

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_update::{ConflictStyle, FileMerge, LineRange, MergeOptions, diff3_merge, three_way};

type Test = Result<(), Box<dyn Error>>;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/merge")
}

fn read(dir: &Path, name: &str) -> Result<Option<Vec<u8>>, Box<dyn Error>> {
    match fs::read(dir.join(name)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn expected_text(dir: &Path, name: &str) -> Result<String, Box<dyn Error>> {
    let bytes = read(dir, name)?.ok_or_else(|| format!("{} has no `{name}`", dir.display()))?;
    Ok(String::from_utf8(bytes)?)
}

fn expected_ranges(dir: &Path, name: &str) -> Result<Vec<LineRange>, Box<dyn Error>> {
    let mut ranges = Vec::new();
    for line in expected_text(dir, name)?.lines() {
        let (start, end) = line
            .split_once('-')
            .ok_or_else(|| format!("bad range `{line}` in {name}"))?;
        ranges.push(LineRange {
            start: start.parse()?,
            end: end.parse()?,
        });
    }
    Ok(ranges)
}

fn options(style: ConflictStyle) -> MergeOptions<'static> {
    MergeOptions {
        style,
        yours_label: "yours",
        upstream_label: "upstream base@3.3.0",
        path: "dir/file.txt",
    }
}

const STYLES: [(&str, ConflictStyle); 4] = [
    ("markers", ConflictStyle::Markers),
    ("rej", ConflictStyle::Rej),
    ("ours", ConflictStyle::Ours),
    ("theirs", ConflictStyle::Theirs),
];

/// Runs one case directory against every conflict style.
fn check_case(name: &str) -> Test {
    let dir = fixtures().join(name);
    let base = read(&dir, "base")?;
    let yours = read(&dir, "yours")?;
    let upstream = read(&dir, "upstream")?;
    let outcome = expected_text(&dir, "outcome")?;
    for (style_name, style) in STYLES {
        let result = three_way(
            base.as_deref(),
            yours.as_deref(),
            upstream.as_deref(),
            &options(style),
        );
        let context = format!("{name} with style {style_name}");
        match (outcome.trim(), result) {
            ("clean", FileMerge::Clean(Some(bytes))) => {
                let merged = fs::read(dir.join("merged"))?;
                assert_eq!(
                    String::from_utf8_lossy(&bytes),
                    String::from_utf8_lossy(&merged),
                    "{context}"
                );
            }
            ("clean-absent", FileMerge::Clean(None))
            | ("binary", FileMerge::Binary)
            | ("deleted-upstream", FileMerge::DeletedUpstream)
            | ("deleted-locally", FileMerge::DeletedLocally) => {}
            ("conflicted", FileMerge::Conflicted(merged)) => {
                // The expected text of each style is the file that has the name of the style.
                assert_eq!(
                    merged.text,
                    expected_text(&dir, style_name)?,
                    "{context}: text"
                );
                let ranges_file = match style_name {
                    "markers" => "ranges.markers",
                    "theirs" => "ranges.theirs",
                    _ => "ranges.ours",
                };
                assert_eq!(
                    merged.conflicts,
                    expected_ranges(&dir, ranges_file)?,
                    "{context}: ranges"
                );
                let rejected = if style_name == "rej" {
                    Some(expected_text(&dir, "rej.diff")?)
                } else {
                    None
                };
                assert_eq!(merged.rejected, rejected, "{context}: rejected hunks");
            }
            (expected, other) => {
                return Err(format!("{context}: expected `{expected}`, got {other:?}").into());
            }
        }
    }
    Ok(())
}

macro_rules! cases {
    ($($test:ident => $dir:literal,)*) => {
        $(
            #[test]
            fn $test() -> Test {
                check_case($dir)
            }
        )*

        /// Every case the checks name exists, and no directory is left unchecked.
        #[test]
        fn every_case_directory_is_checked() -> Test {
            let named: &[&str] = &[$($dir),*];
            let mut found = Vec::new();
            for entry in fs::read_dir(fixtures())? {
                let entry = entry?;
                if entry.path().join("outcome").exists() {
                    found.push(entry.file_name().to_string_lossy().into_owned());
                }
            }
            found.sort();
            let mut expected: Vec<String> = named.iter().map(|n| (*n).to_owned()).collect();
            expected.sort();
            assert_eq!(found, expected);
            Ok(())
        }
    };
}

cases! {
    file_untouched_locally_takes_upstream => "file-untouched-locally",
    file_unchanged_upstream_keeps_yours => "file-unchanged-upstream",
    file_same_change_on_both_sides => "file-same-change",
    file_created_on_both_sides => "file-both-created",
    file_deleted_upstream_and_untouched => "file-deleted-upstream-untouched",
    file_deleted_upstream_and_edited => "file-deleted-upstream-edited",
    file_deleted_locally_and_unchanged_upstream => "file-deleted-locally-unchanged",
    file_deleted_locally_and_edited_upstream => "file-deleted-locally-edited",
    file_deleted_on_both_sides => "file-deleted-both",
    edits_far_apart_merge_cleanly => "far-apart",
    adjacent_edits_conflict => "adjacent",
    overlapping_edits_conflict => "overlapping",
    the_refinement_trims_the_common_prefix => "common-prefix-trimmed",
    conflicts_more_than_three_lines_apart_stay_apart => "conflicts-separate",
    conflicts_three_lines_apart_or_less_are_joined => "conflicts-joined",
    the_same_edit_on_both_sides_is_taken_once => "same-edit-both-sides",
    a_deletion_against_an_edit_conflicts => "deleted-vs-edited",
    a_missing_final_newline_in_a_conflict => "final-newline-conflict",
    a_final_newline_added_upstream => "final-newline-added-upstream",
    an_empty_base => "empty-base",
    yours_in_crlf_merges_cleanly => "crlf-yours-clean",
    yours_in_crlf_with_a_conflict => "crlf-yours-conflict",
    a_nul_byte_is_a_binary_conflict => "binary-nul",
    bytes_that_are_not_utf8_are_a_binary_conflict => "binary-not-utf8",
}

/// The positions of the marker lines in a text, as the ranges they delimit.
fn marker_ranges(text: &str) -> Vec<LineRange> {
    let mut ranges = Vec::new();
    let mut start = None;
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        if line.starts_with("<<<<<<< ") {
            start = Some(number);
        } else if line.starts_with(">>>>>>> ")
            && let Some(first) = start.take()
        {
            ranges.push(LineRange {
                start: first,
                end: number,
            });
        }
    }
    ranges
}

#[test]
fn the_ranges_of_the_markers_style_are_the_marker_lines() -> Test {
    for name in [
        "adjacent",
        "overlapping",
        "conflicts-separate",
        "conflicts-joined",
        "deleted-vs-edited",
    ] {
        let dir = fixtures().join(name);
        let merged = diff3_merge(
            &expected_text(&dir, "base")?,
            &expected_text(&dir, "yours")?,
            &expected_text(&dir, "upstream")?,
            &options(ConflictStyle::Markers),
        );
        assert_eq!(merged.conflicts, marker_ranges(&merged.text), "{name}");
    }
    Ok(())
}

#[test]
fn a_clean_merge_has_no_conflict_and_no_rejected_hunk() -> Test {
    let dir = fixtures().join("far-apart");
    for (_, style) in STYLES {
        let merged = diff3_merge(
            &expected_text(&dir, "base")?,
            &expected_text(&dir, "yours")?,
            &expected_text(&dir, "upstream")?,
            &options(style),
        );
        assert!(merged.conflicts.is_empty());
        assert_eq!(merged.rejected, None);
        assert_eq!(merged.text, expected_text(&dir, "merged")?);
    }
    Ok(())
}

fn numbered(count: usize, edits: &[(usize, &str)]) -> String {
    let mut text = String::new();
    for number in 1..=count {
        match edits.iter().find(|(line, _)| *line == number) {
            Some((_, replacement)) => text.push_str(replacement),
            None => text.push_str(&format!("line {number}")),
        }
        text.push('\n');
    }
    text
}

/// A text of 10,000 lines: yours edits lines 100 and 5000, upstream edits lines 5000 and
/// 9900. The expected text is built line by line, not by a merge.
#[test]
fn a_text_of_ten_thousand_lines() {
    let base = numbered(10_000, &[]);
    let yours = numbered(
        10_000,
        &[(100, "line 100 yours"), (5000, "line 5000 yours")],
    );
    let upstream = numbered(
        10_000,
        &[(5000, "line 5000 upstream"), (9900, "line 9900 upstream")],
    );
    let merged = diff3_merge(&base, &yours, &upstream, &options(ConflictStyle::Markers));

    let mut expected = String::new();
    for number in 1..=10_000 {
        match number {
            100 => expected.push_str("line 100 yours\n"),
            5000 => expected.push_str(
                "<<<<<<< yours\nline 5000 yours\n=======\nline 5000 upstream\n>>>>>>> upstream base@3.3.0\n",
            ),
            9900 => expected.push_str("line 9900 upstream\n"),
            other => expected.push_str(&format!("line {other}\n")),
        }
    }
    assert_eq!(merged.text, expected);
    // Line 5000 of the merged text is the opening marker, the closing one is line 5004.
    assert_eq!(
        merged.conflicts,
        vec![LineRange {
            start: 5000,
            end: 5004
        }]
    );
}

#[test]
fn the_labels_are_the_ones_the_caller_gives() {
    let options = MergeOptions {
        style: ConflictStyle::Markers,
        yours_label: "my copy",
        upstream_label: "upstream base@3.3.0",
        path: "x",
    };
    let merged = diff3_merge("a\n", "b\n", "c\n", &options);
    assert_eq!(
        merged.text,
        "<<<<<<< my copy\nb\n=======\nc\n>>>>>>> upstream base@3.3.0\n"
    );
}
