//! Milestone J2 acceptance check: the outcomes of a whole update are stable. The fixture policy
//! goes from v1.0.0 to v2.0.0 with three local edits: a line before the regions of
//! `AGENTS.md`, a line of `POLICY.md` that upstream also changes, and the `indent` key of
//! `tools.toml` that upstream also sets. The expected listing (the insta snapshot) and the
//! texts below were written by hand from the fixture texts, not produced by the code under
//! test.

mod common;

use std::collections::BTreeMap;

use codebase_update::{
    ConflictStyle, Content, MergeInputs, Outcome, OutcomeKind, PlanInputs, UpdateOptions,
    merge_update, new_answers, plan, render_new, render_old,
};
use common::{Test, layers, made_from_v1, source_of, text};

fn outcomes() -> Result<Vec<Outcome>, Box<dyn std::error::Error>> {
    let repo = made_from_v1()?;
    let mut working = repo.files.clone();
    // 1. A local line before the regions of AGENTS.md; upstream changes the region of `kit`.
    let agents = format!("# Local notes\n\n{}", text(&working, "AGENTS.md")?);
    working.insert("AGENTS.md".to_owned(), agents.into_bytes());
    // 2. A local edit of the last line of POLICY.md, which upstream rewrites too.
    let policy =
        text(&working, "POLICY.md")?.replace("Review every change.", "Review all changes.");
    working.insert("POLICY.md".to_owned(), policy.into_bytes());
    // 3. A patched key that upstream sets to another value.
    let tools = text(&working, "tools.toml")?.replace("indent = 2", "indent = 8");
    working.insert("tools.toml".to_owned(), tools.into_bytes());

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
    Ok(merge_update(&MergeInputs {
        plan: &result,
        old: &base,
        new: &new,
        record: &repo.record,
        tree: &read,
        options: UpdateOptions {
            style: ConflictStyle::Markers,
            yours_label: "yours",
            upstream_label: "upstream v2.0.0",
        },
    })?)
}

fn listing(outcomes: &[Outcome]) -> String {
    let mut text = String::new();
    for outcome in outcomes {
        text.push_str(&format!(
            "{}  {}  {}  {}",
            outcome.path,
            outcome.ownership.as_str(),
            outcome.kind.as_str(),
            outcome.reason.as_str()
        ));
        if let Some(conflict) = &outcome.conflict {
            let mut places: Vec<String> = conflict
                .lines
                .iter()
                .map(|range| format!("{}-{}", range.start, range.end))
                .collect();
            places.extend(conflict.keys.iter().map(|key| key.key.clone()));
            text.push_str(&format!(
                "  [{} {}]",
                conflict.kind.as_str(),
                places.join(",")
            ));
        }
        text.push('\n');
    }
    let conflicts = outcomes
        .iter()
        .filter(|outcome| outcome.kind == OutcomeKind::Conflict)
        .count();
    text.push_str(&format!("conflicts: {conflicts}\n"));
    text
}

fn listing_text() -> Result<String, Box<dyn std::error::Error>> {
    Ok(listing(&outcomes()?))
}

#[test]
fn the_outcomes_of_v1_to_v2_with_three_local_edits() -> Test {
    insta::assert_snapshot!(listing_text()?);
    Ok(())
}

#[test]
fn the_outcomes_are_the_same_when_computed_twice() -> Test {
    assert_eq!(outcomes()?, outcomes()?);
    Ok(())
}

#[test]
fn exactly_two_paths_conflict() -> Test {
    let found: Vec<String> = outcomes()?
        .into_iter()
        .filter(|outcome| outcome.kind == OutcomeKind::Conflict)
        .map(|outcome| outcome.path)
        .collect();
    assert_eq!(found, ["POLICY.md", "tools.toml"]);
    Ok(())
}

fn outcome(name: &str) -> Result<Outcome, Box<dyn std::error::Error>> {
    outcomes()?
        .into_iter()
        .find(|outcome| outcome.path == name)
        .ok_or_else(|| format!("no outcome for {name}").into())
}

#[test]
fn the_local_line_is_kept_and_the_region_of_the_kit_is_updated() -> Test {
    let expected = concat!(
        "# Local notes\n\n",
        "<!-- codebase:begin agents/base -->\nRun the checks.\n<!-- codebase:end -->\n\n",
        "<!-- codebase:begin agents/kit -->\nUse the kit carefully.\n<!-- codebase:end -->\n"
    );
    assert_eq!(
        outcome("AGENTS.md")?.content,
        Content::Write(expected.as_bytes().to_vec())
    );
    Ok(())
}

#[test]
fn the_policy_conflict_has_markers_and_the_clean_change_is_applied() -> Test {
    let expected = concat!(
        "# Policy of demo\n\n",
        "Team: platform\n\n",
        "<<<<<<< yours\nReview all changes.\n=======\nReview every change twice.\n",
        ">>>>>>> upstream v2.0.0\n"
    );
    assert_eq!(
        outcome("POLICY.md")?.content,
        Content::Write(expected.as_bytes().to_vec())
    );
    Ok(())
}

#[test]
fn the_conflicting_patch_key_keeps_the_local_value() -> Test {
    let found = outcome("tools.toml")?;
    assert_eq!(found.content, Content::Leave);
    let conflict = found.conflict.ok_or("a conflict")?;
    assert_eq!(conflict.keys.len(), 1);
    let key = conflict.keys.first().ok_or("a key")?;
    assert_eq!(key.key, "tools.fmt.indent");
    assert_eq!(key.yours.as_deref(), Some("8"));
    assert_eq!(key.theirs.as_deref(), Some("4"));
    Ok(())
}
