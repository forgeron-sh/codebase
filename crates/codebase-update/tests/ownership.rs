//! Milestone J1 acceptance check: each ownership mode behaves as `design/04` sections 5.2, 5.4
//! and 7 and the contract of MIS-0011 say. Every input and every expected text below was
//! written by hand, not produced by the code under test.

use codebase_model::contract::Diagnostic;
use codebase_template::{Ownership, PatchFormat, PatchRecord, codes, sha256_hex};
use codebase_update::{
    Conflict, ConflictKind, ConflictStyle, Content, Entry, FileInputs, KeyConflict, LineRange,
    Outcome, OutcomeKind, Reason, Side, TwoWay, UpdateOptions, merge_file,
};

fn options(style: ConflictStyle) -> UpdateOptions<'static> {
    UpdateOptions {
        style,
        yours_label: "yours",
        upstream_label: "upstream",
    }
}

fn entry(ownership: Ownership, content: &[u8]) -> Entry {
    Entry {
        content: content.to_vec(),
        ownership,
        layers: Vec::new(),
        patches: Vec::new(),
    }
}

fn patched(ownership: Ownership, content: &str, key: &str, format: PatchFormat) -> Entry {
    Entry {
        content: content.as_bytes().to_vec(),
        ownership,
        layers: vec!["kit".to_owned()],
        patches: vec![PatchRecord {
            layer: "kit".to_owned(),
            key: key.to_owned(),
            format,
        }],
    }
}

fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", sha256_hex(bytes))
}

fn run_bytes(
    ownership: Ownership,
    o: Option<&[u8]>,
    w: Option<&[u8]>,
    n: Option<&[u8]>,
    style: ConflictStyle,
) -> Outcome {
    let old = o.map(|bytes| entry(ownership, bytes));
    let new = n.map(|bytes| entry(ownership, bytes));
    merge_file(
        &FileInputs {
            path: "f.txt",
            ownership,
            old: old.as_ref(),
            new: new.as_ref(),
            working: w,
            two_way: None,
            kept: &[],
        },
        &options(style),
    )
}

fn run(
    ownership: Ownership,
    o: Option<&str>,
    w: Option<&str>,
    n: Option<&str>,
    style: ConflictStyle,
) -> Outcome {
    run_bytes(
        ownership,
        o.map(str::as_bytes),
        w.map(str::as_bytes),
        n.map(str::as_bytes),
        style,
    )
}

fn managed(o: Option<&str>, w: Option<&str>, n: Option<&str>) -> Outcome {
    run(Ownership::Managed, o, w, n, ConflictStyle::Markers)
}

fn written(text: &str) -> Content {
    Content::Write(text.as_bytes().to_vec())
}

#[expect(clippy::expect_used, reason = "a helper of the tests")]
fn conflict(outcome: &Outcome) -> &Conflict {
    outcome.conflict.as_ref().expect("a conflict")
}

fn ranges(pairs: &[(usize, usize)]) -> Vec<LineRange> {
    pairs
        .iter()
        .map(|(start, end)| LineRange {
            start: *start,
            end: *end,
        })
        .collect()
}

// ----- managed: the file-level cases of design/04 5.2 -----

#[test]
fn managed_unchanged() {
    let outcome = managed(Some("a\n"), Some("a\n"), Some("a\n"));
    assert_eq!(outcome.kind, OutcomeKind::Unchanged);
    assert_eq!(outcome.reason, Reason::UpToDate);
    assert_eq!(outcome.content, Content::Leave);
    assert!(outcome.conflict.is_none());
}

#[test]
fn managed_created() {
    let outcome = managed(None, None, Some("a\n"));
    assert_eq!(outcome.kind, OutcomeKind::Created);
    assert_eq!(outcome.reason, Reason::NewUpstream);
    assert_eq!(outcome.content, written("a\n"));
}

#[test]
fn managed_updated_when_untouched_locally() {
    let outcome = managed(Some("a\n"), Some("a\n"), Some("b\n"));
    assert_eq!(outcome.kind, OutcomeKind::Updated);
    assert_eq!(outcome.reason, Reason::NoLocalChanges);
    assert_eq!(outcome.content, written("b\n"));
}

#[test]
fn managed_kept_when_unchanged_upstream() {
    let outcome = managed(Some("a\n"), Some("b\n"), Some("a\n"));
    assert_eq!(outcome.kind, OutcomeKind::Kept);
    assert_eq!(outcome.reason, Reason::UpstreamUnchanged);
    assert_eq!(outcome.content, Content::Leave);
}

#[test]
fn managed_deleted_locally_and_unchanged_upstream_stays_deleted() {
    let outcome = managed(Some("a\n"), None, Some("a\n"));
    assert_eq!(outcome.kind, OutcomeKind::Kept);
    assert_eq!(outcome.reason, Reason::DeletedLocally);
    assert_eq!(outcome.content, Content::Leave);
}

#[test]
fn a_file_that_no_version_generates_is_the_users() {
    let outcome = managed(None, Some("a\n"), None);
    assert_eq!(outcome.kind, OutcomeKind::Kept);
    assert_eq!(outcome.reason, Reason::NotGenerated);
    assert_eq!(outcome.content, Content::Leave);
}

#[test]
fn managed_same_change_on_both_sides() {
    let outcome = managed(Some("a\n"), Some("b\n"), Some("b\n"));
    assert_eq!(outcome.kind, OutcomeKind::Unchanged);
    assert_eq!(outcome.reason, Reason::SameChange);
    assert_eq!(outcome.content, Content::Leave);
}

#[test]
fn managed_deleted_when_gone_upstream_and_untouched() {
    let outcome = managed(Some("a\n"), Some("a\n"), None);
    assert_eq!(outcome.kind, OutcomeKind::Deleted);
    assert_eq!(outcome.reason, Reason::NoLocalChanges);
    assert_eq!(outcome.content, Content::Remove);
}

#[test]
fn managed_clean_merge_of_independent_edits() {
    let o = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\n";
    let w = "ONE\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\n";
    let n = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nNINE\n";
    let outcome = managed(Some(o), Some(w), Some(n));
    assert_eq!(outcome.kind, OutcomeKind::Merged);
    assert_eq!(outcome.reason, Reason::LocalAndUpstream);
    assert_eq!(
        outcome.content,
        written("ONE\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nNINE\n")
    );
    assert!(outcome.conflict.is_none());
}

#[test]
fn managed_line_conflict_has_markers_and_ranges() {
    let o = "one\ntwo\nthree\nfour\nfive\nsix\nseven\n";
    let w = "one\ntwo\nthree\nfour\nfive (mine)\nsix\nseven\n";
    let n = "one\ntwo\nthree\nfour\nfive (theirs)\nsix\nseven\n";
    let outcome = managed(Some(o), Some(w), Some(n));
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(
        outcome.content,
        written(concat!(
            "one\ntwo\nthree\nfour\n",
            "<<<<<<< yours\nfive (mine)\n=======\nfive (theirs)\n>>>>>>> upstream\n",
            "six\nseven\n"
        ))
    );
    let found = conflict(&outcome);
    assert_eq!(found.kind, ConflictKind::Lines);
    assert_eq!(found.lines, ranges(&[(5, 9)]));
    assert_eq!(found.resolved, None);
}

#[test]
fn managed_conflict_add_when_both_created_different_files() {
    let outcome = managed(None, Some("mine\n"), Some("theirs\n"));
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(
        outcome.content,
        written("<<<<<<< yours\nmine\n=======\ntheirs\n>>>>>>> upstream\n")
    );
    let found = conflict(&outcome);
    assert_eq!(found.kind, ConflictKind::Add);
    assert_eq!(found.lines, ranges(&[(1, 5)]));
}

#[test]
fn managed_conflict_delete_when_edited_locally_and_gone_upstream() {
    let outcome = managed(Some("a\n"), Some("b\n"), None);
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(outcome.content, Content::Leave);
    let found = conflict(&outcome);
    assert_eq!(found.kind, ConflictKind::DeletedUpstream);
    let sides = found.sides.as_ref().expect("both sides");
    assert_eq!(sides.yours.as_deref(), Some(b"b\n".as_slice()));
    assert_eq!(sides.theirs, None);
}

#[test]
fn managed_conflict_modify_deleted_when_deleted_locally_and_changed_upstream() {
    let outcome = managed(Some("a\n"), None, Some("b\n"));
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(outcome.content, Content::Leave);
    let found = conflict(&outcome);
    assert_eq!(found.kind, ConflictKind::DeletedLocally);
    let sides = found.sides.as_ref().expect("both sides");
    assert_eq!(sides.yours, None);
    assert_eq!(sides.theirs.as_deref(), Some(b"b\n".as_slice()));
}

#[test]
fn managed_binary_conflict_writes_nothing() {
    let outcome = run_bytes(
        Ownership::Managed,
        Some(&[0, 1]),
        Some(&[0, 2]),
        Some(&[0, 3]),
        ConflictStyle::Markers,
    );
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(outcome.content, Content::Leave);
    let found = conflict(&outcome);
    assert_eq!(found.kind, ConflictKind::Binary);
    let sides = found.sides.as_ref().expect("both sides");
    assert_eq!(sides.yours.as_deref(), Some([0u8, 2].as_slice()));
    assert_eq!(sides.theirs.as_deref(), Some([0u8, 3].as_slice()));
}

#[test]
fn a_managed_file_with_patches_is_merged_as_text() {
    let o = patched(
        Ownership::Managed,
        "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\n",
        "a.b",
        PatchFormat::Toml,
    );
    let n = patched(
        Ownership::Managed,
        "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nNINE\n",
        "a.b",
        PatchFormat::Toml,
    );
    let w = "ONE\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\n";
    let outcome = merge_file(
        &FileInputs {
            path: "f.txt",
            ownership: Ownership::Managed,
            old: Some(&o),
            new: Some(&n),
            working: Some(w.as_bytes()),
            two_way: None,
            kept: &[],
        },
        &options(ConflictStyle::Markers),
    );
    assert_eq!(outcome.kind, OutcomeKind::Merged);
    assert_eq!(
        outcome.content,
        written("ONE\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nNINE\n")
    );
}

// ----- the conflict styles -----

#[test]
fn rej_keeps_yours_and_returns_the_rejected_hunk() {
    let outcome = run(
        Ownership::Managed,
        Some("base\n"),
        Some("mine\n"),
        Some("theirs\n"),
        ConflictStyle::Rej,
    );
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(outcome.content, Content::Leave);
    let found = conflict(&outcome);
    assert_eq!(found.kind, ConflictKind::Lines);
    assert_eq!(
        found.rejected.as_deref(),
        Some("--- a/f.txt\n+++ b/f.txt\n@@ -1 +1 @@\n-base\n+theirs\n")
    );
}

struct Resolution {
    name: &'static str,
    kind: ConflictKind,
    ours: Content,
    theirs: Content,
}

#[test]
fn ours_and_theirs_resolve_every_conflict_kind() {
    let cases: Vec<(Resolution, Outcome, Outcome)> = {
        let mut cases = Vec::new();
        let mut add = |name: &'static str,
                       kind: ConflictKind,
                       ours: Content,
                       theirs: Content,
                       make: &dyn Fn(ConflictStyle) -> Outcome| {
            cases.push((
                Resolution {
                    name,
                    kind,
                    ours,
                    theirs,
                },
                make(ConflictStyle::Ours),
                make(ConflictStyle::Theirs),
            ));
        };
        add(
            "add",
            ConflictKind::Add,
            Content::Leave,
            written("theirs\n"),
            &|style| {
                run(
                    Ownership::Managed,
                    None,
                    Some("mine\n"),
                    Some("theirs\n"),
                    style,
                )
            },
        );
        add(
            "lines",
            ConflictKind::Lines,
            Content::Leave,
            written("theirs\n"),
            &|style| {
                run(
                    Ownership::Managed,
                    Some("base\n"),
                    Some("mine\n"),
                    Some("theirs\n"),
                    style,
                )
            },
        );
        add(
            "deleted-upstream",
            ConflictKind::DeletedUpstream,
            Content::Leave,
            Content::Remove,
            &|style| run(Ownership::Managed, Some("a\n"), Some("b\n"), None, style),
        );
        add(
            "deleted-locally",
            ConflictKind::DeletedLocally,
            Content::Leave,
            written("b\n"),
            &|style| run(Ownership::Managed, Some("a\n"), None, Some("b\n"), style),
        );
        add(
            "binary",
            ConflictKind::Binary,
            Content::Leave,
            Content::Write(vec![0, 3]),
            &|style| {
                run_bytes(
                    Ownership::Managed,
                    Some(&[0, 1]),
                    Some(&[0, 2]),
                    Some(&[0, 3]),
                    style,
                )
            },
        );
        add(
            "no-base",
            ConflictKind::NoBase,
            Content::Leave,
            written("theirs\n"),
            &|style| {
                let old = entry(Ownership::Managed, b"stale\n");
                let new = entry(Ownership::Managed, b"theirs\n");
                merge_file(
                    &FileInputs {
                        path: "f.txt",
                        ownership: Ownership::Managed,
                        old: Some(&old),
                        new: Some(&new),
                        working: Some(b"mine\n"),
                        two_way: Some(TwoWay {
                            recorded: Some("sha256:0000"),
                            diagnostic: None,
                        }),
                        kept: &[],
                    },
                    &options(style),
                )
            },
        );
        add(
            "ownership-changed",
            ConflictKind::OwnershipChanged,
            Content::Leave,
            written("theirs\n"),
            &|style| {
                let old = entry(Ownership::Managed, b"a\n");
                let new = entry(Ownership::Seeded, b"theirs\n");
                merge_file(
                    &FileInputs {
                        path: "f.txt",
                        ownership: Ownership::Seeded,
                        old: Some(&old),
                        new: Some(&new),
                        working: Some(b"mine\n"),
                        two_way: None,
                        kept: &[],
                    },
                    &options(style),
                )
            },
        );
        cases
    };
    for (expected, ours, theirs) in cases {
        assert_eq!(ours.kind, OutcomeKind::Conflict, "{} ours", expected.name);
        assert_eq!(
            theirs.kind,
            OutcomeKind::Conflict,
            "{} theirs",
            expected.name
        );
        assert_eq!(
            conflict(&ours).kind,
            expected.kind,
            "{} ours",
            expected.name
        );
        assert_eq!(
            conflict(&theirs).kind,
            expected.kind,
            "{} theirs",
            expected.name
        );
        assert_eq!(ours.content, expected.ours, "{} ours", expected.name);
        assert_eq!(theirs.content, expected.theirs, "{} theirs", expected.name);
        assert_eq!(
            conflict(&ours).resolved,
            Some(Side::Ours),
            "{}",
            expected.name
        );
        assert_eq!(
            conflict(&theirs).resolved,
            Some(Side::Theirs),
            "{}",
            expected.name
        );
    }
}

// ----- the two-way fallback of design/04 5.4 -----

fn two_way(w: &str, recorded: &str, diagnostic: Option<&Diagnostic>) -> Outcome {
    let old = entry(Ownership::Managed, b"untrusted base\n");
    let new = entry(Ownership::Managed, b"b\n");
    merge_file(
        &FileInputs {
            path: "f.txt",
            ownership: Ownership::Managed,
            old: Some(&old),
            new: Some(&new),
            working: Some(w.as_bytes()),
            two_way: Some(TwoWay {
                recorded: Some(recorded),
                diagnostic,
            }),
            kept: &[],
        },
        &options(ConflictStyle::Markers),
    )
}

#[test]
fn two_way_takes_the_new_file_when_it_matches_the_recorded_hash() {
    let outcome = two_way("a\n", &sha(b"a\n"), None);
    assert_eq!(outcome.kind, OutcomeKind::Updated);
    assert_eq!(outcome.reason, Reason::TwoWay);
    assert_eq!(outcome.content, written("b\n"));
    assert!(outcome.conflict.is_none());
}

#[test]
fn two_way_conflicts_when_the_file_differs_from_the_recorded_hash() {
    let diagnostic = Diagnostic::new(
        codes::BASE_NOT_REPRODUCED,
        "the base of `f.txt` could not be reproduced",
        "why",
        "fix",
        None,
    );
    let outcome = two_way("edited\n", &sha(b"a\n"), Some(&diagnostic));
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(outcome.content, Content::Leave);
    let found = conflict(&outcome);
    assert_eq!(found.kind, ConflictKind::NoBase);
    let sides = found.sides.as_ref().expect("both sides");
    assert_eq!(sides.yours.as_deref(), Some(b"edited\n".as_slice()));
    assert_eq!(sides.theirs.as_deref(), Some(b"b\n".as_slice()));
    assert_eq!(outcome.diagnostics.len(), 1);
    assert_eq!(
        outcome.diagnostics.first().map(|d| d.code),
        Some("CBK-0412")
    );
}

#[test]
fn two_way_with_the_same_file_on_both_sides_is_nothing_to_do() {
    let outcome = two_way("b\n", &sha(b"a\n"), None);
    assert_eq!(outcome.kind, OutcomeKind::Unchanged);
    assert_eq!(outcome.reason, Reason::SameChange);
    assert_eq!(outcome.content, Content::Leave);
}

// ----- seeded -----

#[test]
fn seeded_is_created_when_o_and_w_are_absent() {
    let outcome = run(
        Ownership::Seeded,
        None,
        None,
        Some("seed\n"),
        ConflictStyle::Markers,
    );
    assert_eq!(outcome.kind, OutcomeKind::Created);
    assert_eq!(outcome.reason, Reason::Seeded);
    assert_eq!(outcome.content, written("seed\n"));
}

#[test]
fn seeded_is_kept_when_upstream_changed() {
    for w in ["a\n", "mine\n"] {
        let outcome = run(
            Ownership::Seeded,
            Some("a\n"),
            Some(w),
            Some("b\n"),
            ConflictStyle::Markers,
        );
        assert_eq!(outcome.kind, OutcomeKind::Kept, "w = {w:?}");
        assert_eq!(outcome.reason, Reason::Seeded);
        assert_eq!(outcome.content, Content::Leave);
        assert!(outcome.conflict.is_none());
    }
}

#[test]
fn seeded_is_kept_when_upstream_no_longer_produces_it() {
    let outcome = run(
        Ownership::Seeded,
        Some("a\n"),
        Some("a\n"),
        None,
        ConflictStyle::Markers,
    );
    assert_eq!(outcome.kind, OutcomeKind::Kept);
    assert_eq!(outcome.reason, Reason::Seeded);
    assert_eq!(outcome.content, Content::Leave);
}

#[test]
fn a_seeded_file_deleted_locally_does_not_come_back() {
    let outcome = run(
        Ownership::Seeded,
        Some("a\n"),
        None,
        Some("b\n"),
        ConflictStyle::Markers,
    );
    assert_eq!(outcome.kind, OutcomeKind::Kept);
    assert_eq!(outcome.reason, Reason::Seeded);
    assert_eq!(outcome.content, Content::Leave);
}

#[test]
fn a_seeded_file_the_user_made_first_is_theirs() {
    let outcome = run(
        Ownership::Seeded,
        None,
        Some("mine\n"),
        Some("seed\n"),
        ConflictStyle::Markers,
    );
    assert_eq!(outcome.kind, OutcomeKind::Kept);
    assert_eq!(outcome.reason, Reason::Seeded);
    assert_eq!(outcome.content, Content::Leave);
}

// ----- ownership changed -----

#[test]
fn a_change_of_ownership_is_a_conflict_and_the_file_is_kept() {
    let old = entry(Ownership::Managed, b"a\n");
    let new = entry(Ownership::Seeded, b"b\n");
    let outcome = merge_file(
        &FileInputs {
            path: "f.txt",
            ownership: Ownership::Seeded,
            old: Some(&old),
            new: Some(&new),
            working: Some(b"a\n"),
            two_way: None,
            kept: &[],
        },
        &options(ConflictStyle::Markers),
    );
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(outcome.content, Content::Leave);
    let found = conflict(&outcome);
    assert_eq!(found.kind, ConflictKind::OwnershipChanged);
    let sides = found.sides.as_ref().expect("both sides");
    assert_eq!(sides.yours.as_deref(), Some(b"a\n".as_slice()));
    assert_eq!(sides.theirs.as_deref(), Some(b"b\n".as_slice()));
}

// ----- regions -----

const BASE_A: &str = "# >>> codebase:base\ntarget/\n# <<< codebase:base\n";
const NODE_A: &str = "# >>> codebase:node\nnode_modules/\n# <<< codebase:node\n";
const NODE_B: &str = "# >>> codebase:node\nnode_modules/\ndist/\n# <<< codebase:node\n";
const EXTRA_A: &str = "# >>> codebase:extra\n.env\n# <<< codebase:extra\n";

fn regions(o: Option<&str>, w: Option<&str>, n: Option<&str>) -> Outcome {
    run(Ownership::Regions, o, w, n, ConflictStyle::Markers)
}

#[test]
fn regions_keep_text_outside_and_take_upstream_inside() {
    let o = [BASE_A, "\n", NODE_A].concat();
    let w = [
        "# mine\n",
        "# >>> codebase:base\ntarget/\n*.log\n# <<< codebase:base\n",
        "\n",
        NODE_A,
    ]
    .concat();
    let n = [BASE_A, "\n", NODE_B].concat();
    let outcome = regions(Some(&o), Some(&w), Some(&n));
    assert_eq!(outcome.kind, OutcomeKind::Merged);
    assert_eq!(
        outcome.content,
        written(
            &[
                "# mine\n",
                "# >>> codebase:base\ntarget/\n*.log\n# <<< codebase:base\n",
                "\n",
                NODE_B,
            ]
            .concat()
        )
    );
    assert!(outcome.conflict.is_none());
}

#[test]
fn a_change_of_the_same_region_on_both_sides_has_markers_in_that_region_only() {
    let o = [BASE_A, "\n", NODE_A].concat();
    let w = [
        "# mine\n",
        "# >>> codebase:base\nbuild/\n# <<< codebase:base\n",
        "\n",
        NODE_A,
    ]
    .concat();
    let n = [
        "# >>> codebase:base\nout/\n# <<< codebase:base\n",
        "\n",
        NODE_B,
    ]
    .concat();
    let outcome = regions(Some(&o), Some(&w), Some(&n));
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(
        outcome.content,
        written(
            &[
                "# mine\n",
                "# >>> codebase:base\n",
                "<<<<<<< yours\nbuild/\n=======\nout/\n>>>>>>> upstream\n",
                "# <<< codebase:base\n",
                "\n",
                NODE_B,
            ]
            .concat()
        )
    );
    let found = conflict(&outcome);
    assert_eq!(found.kind, ConflictKind::Lines);
    assert_eq!(found.lines, ranges(&[(3, 7)]));
    assert_eq!(found.regions, vec!["base".to_owned()]);
}

#[test]
fn a_region_new_upstream_is_inserted_at_the_end() {
    let w = ["# mine\n", BASE_A].concat();
    let n = [BASE_A, "\n", NODE_A].concat();
    let outcome = regions(Some(BASE_A), Some(&w), Some(&n));
    assert_eq!(outcome.kind, OutcomeKind::Merged);
    assert_eq!(outcome.content, written(&[&w, "\n", NODE_A].concat()));
}

#[test]
fn a_region_removed_upstream_and_untouched_is_removed() {
    let o = [BASE_A, "\n", NODE_A].concat();
    let w = ["# mine\n", &o].concat();
    let outcome = regions(Some(&o), Some(&w), Some(BASE_A));
    assert_eq!(outcome.kind, OutcomeKind::Merged);
    assert_eq!(outcome.content, written(&["# mine\n", BASE_A].concat()));
}

#[test]
fn a_region_removed_in_the_middle_takes_its_separator_with_it() {
    let o = [BASE_A, "\n", NODE_A, "\n", EXTRA_A].concat();
    let w = ["# mine\n", &o].concat();
    let n = [BASE_A, "\n", EXTRA_A].concat();
    let outcome = regions(Some(&o), Some(&w), Some(&n));
    assert_eq!(outcome.kind, OutcomeKind::Merged);
    assert_eq!(
        outcome.content,
        written(&["# mine\n", BASE_A, "\n", EXTRA_A].concat())
    );
}

#[test]
fn a_region_removed_upstream_and_edited_locally_is_a_conflict() {
    let o = [BASE_A, "\n", NODE_A].concat();
    let w = [
        "# mine\n",
        BASE_A,
        "\n",
        "# >>> codebase:node\nnode_modules/\nmine/\n# <<< codebase:node\n",
    ]
    .concat();
    let outcome = regions(Some(&o), Some(&w), Some(BASE_A));
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(outcome.content, Content::Leave);
    let found = conflict(&outcome);
    assert_eq!(found.kind, ConflictKind::RegionDeleted);
    assert_eq!(found.regions, vec!["node".to_owned()]);
}

#[test]
fn a_region_whose_markers_are_missing_locally_is_a_conflict_and_is_not_added_back() {
    let o = [BASE_A, "\n", NODE_A].concat();
    let w = ["# mine\n", BASE_A].concat();
    let n = [BASE_A, "\n", NODE_B].concat();
    let outcome = regions(Some(&o), Some(&w), Some(&n));
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(outcome.content, Content::Leave);
    let found = conflict(&outcome);
    assert_eq!(found.kind, ConflictKind::RegionMissing);
    assert_eq!(found.regions, vec!["node".to_owned()]);
}

#[test]
fn a_foreign_region_is_kept_byte_for_byte() {
    let base = "<!-- codebase:begin agents/base -->\nRun the checks.\n<!-- codebase:end -->\n";
    let kit_a = "<!-- codebase:begin agents/kit -->\nUse the kit.\n<!-- codebase:end -->\n";
    let kit_b =
        "<!-- codebase:begin agents/kit -->\nUse the kit carefully.\n<!-- codebase:end -->\n";
    let foreign =
        "<!-- othertool:begin notes -->\nkeep <b>me</b>\n\n  exactly\t \n<!-- othertool:end -->\n";
    let o = [base, "\n", kit_a].concat();
    let w = ["# My agents\n\n", base, "\n", foreign, "\n", kit_a].concat();
    let n = [base, "\n", kit_b].concat();
    let outcome = regions(Some(&o), Some(&w), Some(&n));
    assert_eq!(outcome.kind, OutcomeKind::Merged);
    assert_eq!(
        outcome.content,
        written(&["# My agents\n\n", base, "\n", foreign, "\n", kit_b].concat())
    );
}

// ----- patches: TOML and JSON, per key -----

fn patch_outcome(
    ownership: Ownership,
    format: PatchFormat,
    key: &str,
    o: &str,
    w: &str,
    n: &str,
    style: ConflictStyle,
) -> Outcome {
    let old = patched(ownership, o, key, format);
    let new = patched(ownership, n, key, format);
    merge_file(
        &FileInputs {
            path: "f.txt",
            ownership,
            old: Some(&old),
            new: Some(&new),
            working: Some(w.as_bytes()),
            two_way: None,
            kept: &[],
        },
        &options(style),
    )
}

const TOML_O: &str = "[tools.fmt]\nindent = 2\nkeep = 1\nold = \"x\"\nlegacy = 1\n";
const TOML_N: &str = "[tools.fmt]\nindent = 4\nkeep = 1\nadded = true\n";
const TOML_W: &str = concat!(
    "# my tools\n\n",
    "[tools.fmt]\nindent = 2 # fmt\nkeep = 2\nold = \"x\"\nlegacy = 5\nmine = true\n\n",
    "[other]\nx = 1 # untouched\n"
);

#[test]
fn toml_patch_set_keep_new_removed_and_reported_keys() {
    let outcome = patch_outcome(
        Ownership::Patch,
        PatchFormat::Toml,
        "tools.fmt",
        TOML_O,
        TOML_W,
        TOML_N,
        ConflictStyle::Markers,
    );
    assert_eq!(outcome.kind, OutcomeKind::Merged);
    assert!(outcome.conflict.is_none());
    // indent: w equals o, so n's value is set (the comment stays); keep: edited locally and
    // unchanged upstream, kept; added: new upstream, set; old: gone upstream and equal to
    // o's, removed; legacy: gone upstream but edited, kept and reported; everything else is
    // byte for byte.
    assert_eq!(
        outcome.content,
        written(concat!(
            "# my tools\n\n",
            "[tools.fmt]\nindent = 4 # fmt\nkeep = 2\nlegacy = 5\nmine = true\nadded = true\n\n",
            "[other]\nx = 1 # untouched\n"
        ))
    );
    assert_eq!(outcome.kept_keys, vec!["tools.fmt.legacy".to_owned()]);
}

#[test]
fn toml_patch_key_changed_on_both_sides_is_a_conflict_on_that_key() {
    let o = "[tools.fmt]\nindent = 2\nwidth = 80\n";
    let w = "[tools.fmt]\nindent = 2\nwidth = 120\n";
    let n = "[tools.fmt]\nindent = 4\nwidth = 100\n";
    let outcome = patch_outcome(
        Ownership::Patch,
        PatchFormat::Toml,
        "tools.fmt",
        o,
        w,
        n,
        ConflictStyle::Markers,
    );
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    // The other key is updated, the conflicting key keeps yours.
    assert_eq!(
        outcome.content,
        written("[tools.fmt]\nindent = 4\nwidth = 120\n")
    );
    let found = conflict(&outcome);
    assert_eq!(found.kind, ConflictKind::Keys);
    assert_eq!(
        found.keys,
        vec![KeyConflict {
            key: "tools.fmt.width".to_owned(),
            yours: Some("120".to_owned()),
            theirs: Some("100".to_owned()),
        }]
    );
    assert_eq!(found.resolved, None);

    let theirs = patch_outcome(
        Ownership::Patch,
        PatchFormat::Toml,
        "tools.fmt",
        o,
        w,
        n,
        ConflictStyle::Theirs,
    );
    assert_eq!(
        theirs.content,
        written("[tools.fmt]\nindent = 4\nwidth = 100\n")
    );
    assert_eq!(conflict(&theirs).resolved, Some(Side::Theirs));

    let ours = patch_outcome(
        Ownership::Patch,
        PatchFormat::Toml,
        "tools.fmt",
        o,
        w,
        n,
        ConflictStyle::Ours,
    );
    assert_eq!(
        ours.content,
        written("[tools.fmt]\nindent = 4\nwidth = 120\n")
    );
    assert_eq!(conflict(&ours).resolved, Some(Side::Ours));
}

#[test]
fn a_toml_patch_key_missing_from_the_file_is_created_in_its_table() {
    let o = "[tools.fmt]\nindent = 2\n";
    let n = "[tools.fmt]\nindent = 2\n\n[tools.lint]\nlevel = 1\n";
    let w = "# mine\n[tools.fmt]\nindent = 2\n";
    let outcome = patch_outcome(
        Ownership::Patch,
        PatchFormat::Toml,
        "tools",
        o,
        w,
        n,
        ConflictStyle::Markers,
    );
    assert_eq!(outcome.kind, OutcomeKind::Merged);
    assert_eq!(
        outcome.content,
        written("# mine\n[tools.fmt]\nindent = 2\n\n[tools.lint]\nlevel = 1\n")
    );
}

const JSON_O: &str = concat!(
    "{\n  \"name\": \"demo\",\n  \"scripts\": {\n",
    "    \"build\": \"tsc\",\n    \"lint\": \"eslint .\",\n    \"test\": \"jest\"\n  }\n}\n"
);
const JSON_N: &str = concat!(
    "{\n  \"name\": \"renamed\",\n  \"scripts\": {\n",
    "    \"build\": \"tsc -b\",\n    \"lint\": \"eslint .\",\n    \"test\": \"jest --ci\",\n",
    "    \"fmt\": \"prettier .\"\n  }\n}\n"
);

#[test]
fn json_patch_on_a_seeded_file_touches_only_the_patched_keys() {
    let w = concat!(
        "{\n  \"name\": \"mine\",\n  \"private\": true,\n  \"scripts\": {\n",
        "    \"build\": \"tsc\",\n    \"lint\": \"eslint --fix .\",\n    \"test\": \"jest\"\n  }\n}\n"
    );
    let outcome = patch_outcome(
        Ownership::Seeded,
        PatchFormat::Json,
        "scripts",
        JSON_O,
        w,
        JSON_N,
        ConflictStyle::Markers,
    );
    assert_eq!(outcome.kind, OutcomeKind::Merged);
    assert_eq!(
        outcome.content,
        written(concat!(
            "{\n  \"name\": \"mine\",\n  \"private\": true,\n  \"scripts\": {\n",
            "    \"build\": \"tsc -b\",\n    \"lint\": \"eslint --fix .\",\n",
            "    \"test\": \"jest --ci\",\n    \"fmt\": \"prettier .\"\n  }\n}\n"
        ))
    );
    assert!(outcome.conflict.is_none());
}

#[test]
fn json_patch_key_changed_on_both_sides_is_a_conflict_on_that_key() {
    let w = concat!(
        "{\n  \"name\": \"mine\",\n  \"scripts\": {\n",
        "    \"build\": \"tsc\",\n    \"lint\": \"eslint .\",\n    \"test\": \"vitest\"\n  }\n}\n"
    );
    let outcome = patch_outcome(
        Ownership::Seeded,
        PatchFormat::Json,
        "scripts",
        JSON_O,
        w,
        JSON_N,
        ConflictStyle::Markers,
    );
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(
        outcome.content,
        written(concat!(
            "{\n  \"name\": \"mine\",\n  \"scripts\": {\n",
            "    \"build\": \"tsc -b\",\n    \"lint\": \"eslint .\",\n",
            "    \"test\": \"vitest\",\n    \"fmt\": \"prettier .\"\n  }\n}\n"
        ))
    );
    let found = conflict(&outcome);
    assert_eq!(found.kind, ConflictKind::Keys);
    assert_eq!(
        found.keys,
        vec![KeyConflict {
            key: "scripts.test".to_owned(),
            yours: Some("\"vitest\"".to_owned()),
            theirs: Some("\"jest --ci\"".to_owned()),
        }]
    );
}

#[test]
fn a_patch_file_that_is_not_valid_toml_is_a_conflict_and_is_left_alone() {
    let outcome = patch_outcome(
        Ownership::Patch,
        PatchFormat::Toml,
        "tools.fmt",
        "[tools.fmt]\nindent = 2\n",
        "[tools.fmt\nindent = \n",
        "[tools.fmt]\nindent = 4\n",
        ConflictStyle::Markers,
    );
    assert_eq!(outcome.kind, OutcomeKind::Conflict);
    assert_eq!(outcome.content, Content::Leave);
    assert_eq!(conflict(&outcome).kind, ConflictKind::Unreadable);
}

#[test]
fn the_outcome_is_the_same_when_computed_twice() {
    let first = patch_outcome(
        Ownership::Patch,
        PatchFormat::Toml,
        "tools.fmt",
        TOML_O,
        TOML_W,
        TOML_N,
        ConflictStyle::Markers,
    );
    let second = patch_outcome(
        Ownership::Patch,
        PatchFormat::Toml,
        "tools.fmt",
        TOML_O,
        TOML_W,
        TOML_N,
        ConflictStyle::Markers,
    );
    assert_eq!(first, second);
}

#[test]
fn the_names_of_the_outcomes_and_the_conflicts() {
    let kinds: Vec<&str> = [
        OutcomeKind::Created,
        OutcomeKind::Updated,
        OutcomeKind::Merged,
        OutcomeKind::Conflict,
        OutcomeKind::Kept,
        OutcomeKind::Deleted,
        OutcomeKind::Unchanged,
    ]
    .iter()
    .map(|kind| kind.as_str())
    .collect();
    assert_eq!(
        kinds,
        [
            "created",
            "updated",
            "merged",
            "conflict",
            "kept",
            "deleted",
            "unchanged"
        ]
    );
    let conflicts: Vec<&str> = [
        ConflictKind::Lines,
        ConflictKind::Keys,
        ConflictKind::Binary,
        ConflictKind::Add,
        ConflictKind::DeletedUpstream,
        ConflictKind::DeletedLocally,
        ConflictKind::NoBase,
        ConflictKind::OwnershipChanged,
        ConflictKind::RegionDeleted,
        ConflictKind::RegionMissing,
        ConflictKind::Unreadable,
    ]
    .iter()
    .map(|kind| kind.as_str())
    .collect();
    assert_eq!(
        conflicts,
        [
            "lines",
            "keys",
            "binary",
            "add",
            "deleted-upstream",
            "deleted-locally",
            "no-base",
            "ownership-changed",
            "region-deleted",
            "region-missing",
            "unreadable"
        ]
    );
}
