//! Milestone J2 acceptance check: the old render is verified against the recorded hashes
//! (design/04 section 5.4), the answers of the target are worked out, and a path layer whose
//! tree changed cannot give a base. The expected texts and the SHA-256 of `kit.txt` were
//! written by hand (`printf 'kit\n' | sha256sum`), not produced by the code under test.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use codebase_template::{Answer, codes};
use codebase_update::{new_answers, render_new, render_old};
use common::{Test, layers, made_from_v1, sha, source_of, text};

const KIT_TXT_HASH: &str =
    "sha256:5a1f0dc9b09da1daee5b65c990c6a23d1570cda815f4647c92b3d2021f903df8";
const POLICY_V1_HASH: &str =
    "sha256:57fafdc14e55224f80c36c48648fb1dd03d3e3c479f06f6d1f2c25b05865b5dc";

/// The files of v1.0.0, the last one being the only file of the project made by `add`.
const O_PATHS: [&str; 7] = [
    "AGENTS.md",
    "NOTES.md",
    "OLD.md",
    "POLICY.md",
    "kit.txt",
    "tools.toml",
    "tools/lint/README.md",
];

fn expected_paths() -> BTreeSet<String> {
    O_PATHS.iter().map(|p| (*p).to_owned()).collect()
}

#[test]
fn the_old_render_matches_every_recorded_hash() -> Test {
    let repo = made_from_v1()?;
    let base = render_old(&repo.lock, &repo.record, &repo.layers)?;
    assert!(base.two_way.is_empty(), "{:?}", base.two_way);
    assert!(base.diagnostics.is_empty(), "{:?}", base.diagnostics);
    let paths: BTreeSet<String> = base.rendering.files.keys().cloned().collect();
    assert_eq!(paths, expected_paths());
    let kit_txt = base.rendering.files.get("kit.txt").ok_or("kit.txt")?;
    assert_eq!(sha(&kit_txt.content), KIT_TXT_HASH);
    let policy = base.rendering.files.get("POLICY.md").ok_or("POLICY.md")?;
    assert_eq!(
        String::from_utf8(policy.content.clone())?,
        "# Policy of demo\n\nStrict mode: true\n\nReview every change.\n"
    );
    assert_eq!(sha(&policy.content), POLICY_V1_HASH);
    // The files of the project made by `add` are part of the old render.
    let readme = base
        .rendering
        .files
        .get("tools/lint/README.md")
        .ok_or("README")?;
    assert_eq!(
        String::from_utf8(readme.content.clone())?,
        "# lint\n\nA tool.\n"
    );
    // And what the old render says is what the repository holds.
    for (path, entry) in &base.rendering.files {
        assert_eq!(repo.files.get(path), Some(&entry.content), "{path}");
    }
    Ok(())
}

#[test]
fn the_old_render_is_the_same_twice() -> Test {
    let repo = made_from_v1()?;
    let first = render_old(&repo.lock, &repo.record, &repo.layers)?;
    let second = render_old(&repo.lock, &repo.record, &repo.layers)?;
    assert_eq!(first, second);
    Ok(())
}

#[test]
fn a_hand_edited_hash_marks_exactly_that_path_two_way() -> Test {
    let mut repo = made_from_v1()?;
    let recorded = format!("sha256:{}", "0".repeat(64));
    repo.record
        .files
        .insert("POLICY.md".to_owned(), recorded.clone());
    let base = render_old(&repo.lock, &repo.record, &repo.layers)?;
    assert_eq!(
        base.two_way,
        BTreeSet::from(["POLICY.md".to_owned()]),
        "only the edited path"
    );
    assert_eq!(base.diagnostics.len(), 1);
    let diagnostic = base.diagnostics.first().ok_or("diagnostic")?;
    assert_eq!(diagnostic.code, "CBK-0412");
    assert_eq!(codes::BASE_NOT_REPRODUCED, "CBK-0412");
    assert!(
        diagnostic.what.contains("`POLICY.md`"),
        "{}",
        diagnostic.what
    );
    assert!(
        diagnostic.what.contains(&format!("recorded {recorded}")),
        "{}",
        diagnostic.what
    );
    assert!(
        diagnostic
            .what
            .contains(&format!("rendered {POLICY_V1_HASH}")),
        "{}",
        diagnostic.what
    );
    assert!(!diagnostic.why.is_empty() && !diagnostic.fix.is_empty());
    Ok(())
}

#[test]
fn a_hand_edited_hash_of_a_project_file_is_found_too() -> Test {
    let mut repo = made_from_v1()?;
    let project = repo
        .record
        .projects
        .get_mut("tools/lint")
        .ok_or("project")?;
    project.files.insert(
        "tools/lint/README.md".to_owned(),
        format!("sha256:{}", "1".repeat(64)),
    );
    let base = render_old(&repo.lock, &repo.record, &repo.layers)?;
    assert_eq!(
        base.two_way,
        BTreeSet::from(["tools/lint/README.md".to_owned()])
    );
    assert_eq!(base.diagnostics.len(), 1);
    Ok(())
}

#[test]
fn a_path_layer_whose_tree_changed_marks_every_path_it_contributes_to() -> Test {
    let mut repo = made_from_v1()?;
    // kit is now a local directory whose tree is not the one that was locked.
    let kit = repo
        .lock
        .layers
        .iter_mut()
        .find(|l| l.name == "kit")
        .ok_or("kit")?;
    kit.source = "path:../policy/layers/kit".to_owned();
    kit.tag = None;
    kit.commit = None;
    kit.tree = "sha256:00".to_owned();
    let base = render_old(&repo.lock, &repo.record, &repo.layers)?;
    // kit produces the AGENTS.md region, kit.txt, tools.toml and the files of the tool kind.
    let expected: BTreeSet<String> = ["AGENTS.md", "kit.txt", "tools.toml", "tools/lint/README.md"]
        .iter()
        .map(|p| (*p).to_owned())
        .collect();
    assert_eq!(base.two_way, expected);
    assert_eq!(base.diagnostics.len(), 4, "one CBK-0412 per path");
    assert!(base.diagnostics.iter().all(|d| d.code == "CBK-0412"));
    for path in &expected {
        assert!(
            base.diagnostics
                .iter()
                .any(|d| d.what.contains(path.as_str())),
            "{path}"
        );
    }
    Ok(())
}

#[test]
fn a_path_layer_whose_tree_is_the_locked_one_gives_a_base() -> Test {
    let mut repo = made_from_v1()?;
    let kit_layer = repo.layers.get(1).ok_or("kit")?.clone();
    let kit = repo
        .lock
        .layers
        .iter_mut()
        .find(|l| l.name == "kit")
        .ok_or("kit")?;
    kit.source = "path:../policy/layers/kit".to_owned();
    kit.tag = None;
    kit.commit = None;
    kit.tree = kit_layer.tree_hash();
    let base = render_old(&repo.lock, &repo.record, &repo.layers)?;
    assert!(base.two_way.is_empty());
    assert!(base.diagnostics.is_empty());
    Ok(())
}

fn answered(repo: &common::Repo) -> BTreeMap<String, Answer> {
    repo.record.answers.clone()
}

#[test]
fn a_new_question_gets_its_default() -> Test {
    let repo = made_from_v1()?;
    let target = layers("v1.1.0")?;
    let result = new_answers(
        &answered(&repo),
        &target,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )?;
    assert_eq!(result.added, vec!["team".to_owned()]);
    assert!(result.dropped.is_empty());
    assert_eq!(
        result.answers.get("team"),
        Some(&Answer::Str("platform".to_owned()))
    );
    assert_eq!(
        result.answers.get("project_name"),
        Some(&Answer::Str("demo".to_owned()))
    );
    assert_eq!(result.answers.get("strict"), Some(&Answer::Bool(true)));
    Ok(())
}

#[test]
fn a_new_question_takes_the_answer_the_caller_gives() -> Test {
    let repo = made_from_v1()?;
    let target = layers("v1.1.0")?;
    let given = BTreeMap::from([("team".to_owned(), "core".to_owned())]);
    let result = new_answers(&answered(&repo), &target, &given, &BTreeMap::new())?;
    assert_eq!(
        result.answers.get("team"),
        Some(&Answer::Str("core".to_owned()))
    );
    Ok(())
}

#[test]
fn answering_an_answered_question_is_an_error() -> Test {
    let repo = made_from_v1()?;
    let target = layers("v1.1.0")?;
    let given = BTreeMap::from([("project_name".to_owned(), "other".to_owned())]);
    let Err(error) = new_answers(&answered(&repo), &target, &given, &BTreeMap::new()) else {
        return Err("an answered question must not be answered again".into());
    };
    assert_eq!(error.diagnostic.code, codes::QUESTION);
    assert!(error.diagnostic.what.contains("project_name"));
    assert!(error.diagnostic.fix.contains("codebase.toml"));
    Ok(())
}

#[test]
fn answering_a_question_nobody_asks_is_an_error() -> Test {
    let repo = made_from_v1()?;
    let target = layers("v1.1.0")?;
    let given = BTreeMap::from([("nothing".to_owned(), "x".to_owned())]);
    assert!(new_answers(&answered(&repo), &target, &given, &BTreeMap::new()).is_err());
    Ok(())
}

#[test]
fn an_unacceptable_answer_is_an_error() -> Test {
    let repo = made_from_v1()?;
    let target = layers("v1.1.0")?;
    let mut recorded = answered(&repo);
    recorded.remove("project_name");
    // `strict` is a boolean with no recorded answer here, so the caller's answer is checked.
    recorded.remove("strict");
    let given = BTreeMap::from([("strict".to_owned(), "maybe".to_owned())]);
    let Err(error) = new_answers(&recorded, &target, &given, &BTreeMap::new()) else {
        return Err("`maybe` is not a boolean".into());
    };
    assert_eq!(error.diagnostic.code, codes::QUESTION);
    Ok(())
}

#[test]
fn a_removed_question_is_dropped_and_listed() -> Test {
    let repo = made_from_v1()?;
    let target = layers("v2.0.0")?;
    let result = new_answers(
        &answered(&repo),
        &target,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )?;
    assert_eq!(result.dropped, vec!["strict".to_owned()]);
    assert_eq!(result.added, vec!["team".to_owned()]);
    assert_eq!(result.answers.get("strict"), None);
    assert_eq!(
        result.answers.get("team"),
        Some(&Answer::Str("platform".to_owned()))
    );
    Ok(())
}

#[test]
fn the_new_render_has_the_files_of_the_target_and_of_its_kind_templates() -> Test {
    let repo = made_from_v1()?;
    let target = layers("v2.0.0")?;
    let result = new_answers(
        &answered(&repo),
        &target,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )?;
    let sources: Vec<String> = target
        .iter()
        .map(|l| source_of(l.name(), "v2.0.0"))
        .collect();
    let new = render_new(&target, &sources, &result.answers, &repo.record.projects)?;
    let paths: Vec<&str> = new.files.keys().map(String::as_str).collect();
    assert_eq!(
        paths,
        [
            "AGENTS.md",
            "NOTES.md",
            "POLICY.md",
            "SUPPORT.md",
            "kit.txt",
            "tools.toml",
            "tools/lint/CHANGELOG.md",
            "tools/lint/README.md",
        ]
    );
    let policy = new.files.get("POLICY.md").ok_or("POLICY.md")?;
    assert_eq!(
        String::from_utf8(policy.content.clone())?,
        "# Policy of demo\n\nTeam: platform\n\nReview every change twice.\n"
    );
    let notes = text(
        &new.files
            .iter()
            .map(|(p, e)| (p.clone(), e.content.clone()))
            .collect(),
        "tools/lint/CHANGELOG.md",
    )?;
    assert_eq!(notes, "# Changelog of lint\n");
    Ok(())
}
