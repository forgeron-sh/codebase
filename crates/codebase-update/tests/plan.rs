//! Milestone J3 acceptance check: the plan of `design/04` section 5.2, one test per action,
//! the `seeded` cases, and a snapshot of the whole plan from v1.0.0 to v2.0.0 with one local
//! edit. The expected actions and the snapshot were written by hand from the table of the
//! mission and from the fixture texts, not produced by the code under test.

mod common;

use std::collections::BTreeMap;

use codebase_template::Ownership;
use codebase_update::{Action, PlanInputs, classify, new_answers, plan, render_new, render_old};
use common::{Test, layers, made_from_v1, source_of};

const A: &[u8] = b"a\n";
const B: &[u8] = b"b\n";
const C: &[u8] = b"c\n";

fn managed(o: Option<&[u8]>, w: Option<&[u8]>, n: Option<&[u8]>) -> Action {
    classify(Ownership::Managed, o, w, n, true)
}

#[test]
fn unchanged() {
    assert_eq!(managed(Some(A), Some(A), Some(A)), Action::Unchanged);
}

#[test]
fn create() {
    assert_eq!(managed(None, None, Some(A)), Action::Create);
}

#[test]
fn update() {
    assert_eq!(managed(Some(A), Some(A), Some(B)), Action::Update);
}

#[test]
fn keep() {
    assert_eq!(managed(Some(A), Some(B), Some(A)), Action::Keep);
    // Deleted locally, unchanged upstream: stays deleted.
    assert_eq!(managed(Some(A), None, Some(A)), Action::Keep);
    // A file of the user's that no version produces.
    assert_eq!(managed(None, Some(A), None), Action::Keep);
}

#[test]
fn same() {
    assert_eq!(managed(Some(A), Some(B), Some(B)), Action::Same);
    // Deleted on both sides.
    assert_eq!(managed(Some(A), None, None), Action::Same);
}

#[test]
fn delete() {
    assert_eq!(managed(Some(A), Some(A), None), Action::Delete);
}

#[test]
fn merge() {
    assert_eq!(managed(Some(A), Some(B), Some(C)), Action::Merge);
}

#[test]
fn conflict_add() {
    assert_eq!(managed(None, Some(B), Some(C)), Action::ConflictAdd);
}

#[test]
fn conflict_delete() {
    assert_eq!(managed(Some(A), Some(B), None), Action::ConflictDelete);
}

#[test]
fn conflict_modify_deleted() {
    assert_eq!(
        managed(Some(A), None, Some(B)),
        Action::ConflictModifyDeleted
    );
}

#[test]
fn two_way_when_the_base_is_not_reproduced() {
    assert_eq!(
        classify(Ownership::Managed, Some(A), Some(A), Some(B), false),
        Action::TwoWay
    );
}

#[test]
fn regions_and_patch_files_that_differ_three_ways_are_merges() {
    for ownership in [Ownership::Regions, Ownership::Patch] {
        assert_eq!(
            classify(ownership, Some(A), Some(B), Some(C), true),
            Action::Merge
        );
        assert_eq!(
            classify(ownership, Some(A), Some(A), Some(B), true),
            Action::Update
        );
    }
}

#[test]
fn seeded_files_are_created_once_then_kept() {
    let seeded = |o, w, n| classify(Ownership::Seeded, o, w, n, true);
    assert_eq!(seeded(None, None, Some(A)), Action::Create);
    // Whatever the three versions are, a seeded file that exists is kept.
    assert_eq!(seeded(Some(A), Some(A), Some(B)), Action::Keep);
    assert_eq!(seeded(Some(A), Some(B), Some(C)), Action::Keep);
    assert_eq!(seeded(Some(A), Some(A), Some(A)), Action::Keep);
    // The user removed it: it does not come back.
    assert_eq!(seeded(Some(A), None, Some(B)), Action::Keep);
    // The user made one before the layer did: theirs.
    assert_eq!(seeded(None, Some(B), Some(C)), Action::Keep);
}

#[test]
fn a_seeded_file_with_a_base_that_is_not_reproduced_is_still_never_touched() {
    assert_eq!(
        classify(Ownership::Seeded, Some(A), Some(B), Some(C), false),
        Action::Keep
    );
}

#[test]
fn the_names_of_the_actions() {
    let names: Vec<&str> = [
        Action::Unchanged,
        Action::Create,
        Action::Update,
        Action::Keep,
        Action::Same,
        Action::Delete,
        Action::Merge,
        Action::ConflictAdd,
        Action::ConflictDelete,
        Action::ConflictModifyDeleted,
        Action::TwoWay,
    ]
    .iter()
    .map(|action| action.as_str())
    .collect();
    assert_eq!(
        names,
        [
            "unchanged",
            "create",
            "update",
            "keep",
            "same",
            "delete",
            "merge",
            "conflict-add",
            "conflict-delete",
            "conflict-modify-deleted",
            "two-way",
        ]
    );
}

fn flag(letter: char, present: bool) -> char {
    if present { letter } else { '-' }
}

/// The plan of v1.0.0 to v2.0.0, with one local edit of `POLICY.md`.
fn plan_text() -> Result<String, Box<dyn std::error::Error>> {
    let repo = made_from_v1()?;
    let mut working = repo.files.clone();
    let policy = working.get_mut("POLICY.md").ok_or("POLICY.md")?;
    policy.extend_from_slice(b"\nLocal rule.\n");

    let base = render_old(&repo.lock, &repo.record, &repo.layers)?;
    let target = layers("v2.0.0")?;
    let answers = new_answers(
        &repo.record.answers,
        &target,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )?;
    let sources: Vec<String> = target
        .iter()
        .map(|l| source_of(l.name(), "v2.0.0"))
        .collect();
    let new = render_new(&target, &sources, &answers.answers, &repo.record.projects)?;
    let read = |path: &str| -> Result<Option<Vec<u8>>, String> { Ok(working.get(path).cloned()) };
    let result = plan(&PlanInputs {
        old: &base,
        new: &new,
        lock: &repo.lock,
        tree: &read,
        dropped_answers: answers.dropped.clone(),
    })?;
    let mut text = String::new();
    for entry in &result.entries {
        text.push_str(&format!(
            "{}  {}  {}{}{}  {}\n",
            entry.path,
            entry.ownership.as_str(),
            flag('o', entry.o),
            flag('w', entry.w),
            flag('n', entry.n),
            entry.action.as_str()
        ));
    }
    text.push_str(&format!(
        "dropped answers: {}\n",
        result.dropped_answers.join(", ")
    ));
    text.push_str(&format!("diagnostics: {}\n", result.diagnostics.len()));
    Ok(text)
}

#[test]
fn the_whole_plan_from_v1_to_v2_with_one_local_edit() -> Test {
    insta::assert_snapshot!(plan_text()?);
    Ok(())
}

#[test]
fn the_plan_is_the_same_when_computed_twice() -> Test {
    assert_eq!(plan_text()?, plan_text()?);
    Ok(())
}

#[test]
fn a_hand_edited_hash_makes_that_path_two_way_in_the_plan() -> Test {
    let mut repo = made_from_v1()?;
    repo.record
        .files
        .insert("POLICY.md".to_owned(), format!("sha256:{}", "0".repeat(64)));
    let base = render_old(&repo.lock, &repo.record, &repo.layers)?;
    let target = layers("v1.1.0")?;
    let answers = new_answers(
        &repo.record.answers,
        &target,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )?;
    let sources: Vec<String> = target
        .iter()
        .map(|l| source_of(l.name(), "v1.1.0"))
        .collect();
    let new = render_new(&target, &sources, &answers.answers, &repo.record.projects)?;
    let working = repo.files.clone();
    let read = |path: &str| -> Result<Option<Vec<u8>>, String> { Ok(working.get(path).cloned()) };
    let result = plan(&PlanInputs {
        old: &base,
        new: &new,
        lock: &repo.lock,
        tree: &read,
        dropped_answers: Vec::new(),
    })?;
    let policy = result
        .entries
        .iter()
        .find(|e| e.path == "POLICY.md")
        .ok_or("POLICY.md")?;
    assert_eq!(policy.action, Action::TwoWay);
    assert_eq!(result.diagnostics.len(), 1);
    // Other paths are not affected.
    let others = result
        .entries
        .iter()
        .filter(|e| e.action == Action::TwoWay)
        .count();
    assert_eq!(others, 1);
    Ok(())
}

#[test]
fn a_working_tree_that_cannot_be_read_is_an_error() -> Test {
    let repo = made_from_v1()?;
    let base = render_old(&repo.lock, &repo.record, &repo.layers)?;
    let target = layers("v1.1.0")?;
    let answers = new_answers(
        &repo.record.answers,
        &target,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )?;
    let sources: Vec<String> = target
        .iter()
        .map(|l| source_of(l.name(), "v1.1.0"))
        .collect();
    let new = render_new(&target, &sources, &answers.answers, &repo.record.projects)?;
    let read =
        |path: &str| -> Result<Option<Vec<u8>>, String> { Err(format!("cannot read {path}")) };
    let result = plan(&PlanInputs {
        old: &base,
        new: &new,
        lock: &repo.lock,
        tree: &read,
        dropped_answers: Vec::new(),
    });
    assert!(result.is_err());
    Ok(())
}
