//! Milestone J1 (MIS-0090, DEC-0067, DEC-0068): the contract reads `[hooks]` as built-in steps.
//!
//! `pre-commit` and `commit-msg` hold lists of built-in steps (`codebase:check`,
//! `codebase:commit-msg`); any other entry is CBK-0116, located at the entry. `pre-push` is
//! not read in this mission (MIS-0095). `on_missing` is `warn` (the default) or `fail`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_contract::{
    Contract, Diagnostic, HookEvent, HookStep, OnMissing, codes, hook_on_missing, hook_steps, parse,
};
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn contract(hooks: &str) -> Result<Contract, Box<dyn Error>> {
    parse(&format!("schema = 1\n\n{hooks}")).map_err(|d| format!("{d:?}").into())
}

fn refused(source: &str) -> Result<Vec<Diagnostic>, Box<dyn Error>> {
    match parse(source) {
        Ok(_) => Err(format!("accepted: {source}").into()),
        Err(diagnostics) => Ok(diagnostics),
    }
}

#[test]
fn a_list_of_built_in_steps_passes() -> Test {
    let parsed = contract(
        "[hooks]\npre-commit = [\"codebase:check\"]\ncommit-msg = [\"codebase:commit-msg\"]\n",
    )?;
    let hooks = parsed.hooks.as_ref();
    assert_eq!(
        hook_steps(hooks, HookEvent::PreCommit),
        [HookStep::Check],
        "pre-commit"
    );
    assert_eq!(
        hook_steps(hooks, HookEvent::CommitMsg),
        [HookStep::CommitMsg],
        "commit-msg"
    );
    // The check is also a step of commit-msg, twice in a row is allowed and kept.
    let both = contract("[hooks]\ncommit-msg = [\"codebase:commit-msg\", \"codebase:check\"]\n")?;
    assert_eq!(
        hook_steps(both.hooks.as_ref(), HookEvent::CommitMsg),
        [HookStep::CommitMsg, HookStep::Check]
    );
    Ok(())
}

#[test]
fn an_absent_event_has_the_one_step_that_fits_it() -> Test {
    for source in [
        "schema = 1\n",
        "schema = 1\n\n[hooks]\non_missing = \"fail\"\n",
    ] {
        let parsed = parse(source).map_err(|d| format!("{d:?}"))?;
        assert_eq!(
            hook_steps(parsed.hooks.as_ref(), HookEvent::PreCommit),
            [HookStep::Check],
            "{source}"
        );
        assert_eq!(
            hook_steps(parsed.hooks.as_ref(), HookEvent::CommitMsg),
            [HookStep::CommitMsg],
            "{source}"
        );
    }
    // An event that is present replaces its default, the other keeps its own.
    let parsed = contract("[hooks]\ncommit-msg = [\"codebase:check\"]\n")?;
    assert_eq!(
        hook_steps(parsed.hooks.as_ref(), HookEvent::CommitMsg),
        [HookStep::Check]
    );
    assert_eq!(
        hook_steps(parsed.hooks.as_ref(), HookEvent::PreCommit),
        [HookStep::Check]
    );
    Ok(())
}

#[test]
fn the_events_have_names() {
    assert_eq!(HookEvent::of("pre-commit"), Some(HookEvent::PreCommit));
    assert_eq!(HookEvent::of("commit-msg"), Some(HookEvent::CommitMsg));
    assert_eq!(HookEvent::of("pre-push"), None, "MIS-0095");
    assert_eq!(HookEvent::of("post-merge"), None);
    assert_eq!(HookEvent::PreCommit.name(), "pre-commit");
    assert_eq!(HookEvent::CommitMsg.name(), "commit-msg");
}

#[test]
fn an_entry_that_names_nothing_is_an_error_naming_it() -> Test {
    // MIS-0094: an entry of the list form is a task or a workflow; one that names neither is
    // the workflow family's CBK-0539, at the entry.
    let source =
        "schema = 1\n\n[hooks]\npre-commit = [\"codebase:check\", \"codebase check --staged\"]\n";
    let diagnostics = refused(source)?;
    let found = diagnostics
        .iter()
        .find(|d| d.code == codes::WORKFLOW)
        .ok_or_else(|| format!("no {}: {diagnostics:?}", codes::WORKFLOW))?;
    assert_eq!(codes::WORKFLOW, "CBK-0539");
    assert!(found.what.contains("codebase check --staged"), "{found:?}");
    assert!(found.what.contains("pre-commit"), "{found:?}");
    assert!(
        found.why.contains("never a new command"),
        "says a step is a reference: {found:?}"
    );
    assert_eq!(
        found.location.as_ref().map(|l| l.line),
        Some(4),
        "{found:?}"
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    Ok(())
}

#[test]
fn a_codebase_entry_that_is_no_built_in_step_is_cbk_0116() -> Test {
    assert_eq!(codes::HOOK_STEP, "CBK-0116");
    for entry in ["codebase:fmt", "", "codebase:"] {
        let source = format!("schema = 1\n\n[hooks]\ncommit-msg = [\"{entry}\"]\n");
        let diagnostics = refused(&source)?;
        let found = diagnostics
            .iter()
            .find(|d| d.code == codes::HOOK_STEP)
            .ok_or_else(|| format!("{entry:?}: {diagnostics:?}"))?;
        assert_eq!(
            found.location.as_ref().map(|l| l.line),
            Some(4),
            "{found:?}"
        );
        assert!(found.fix.contains("codebase:check"), "{found:?}");
    }
    Ok(())
}

#[test]
fn the_commit_message_step_belongs_to_the_commit_msg_event() -> Test {
    let diagnostics = refused("schema = 1\n\n[hooks]\npre-commit = [\"codebase:commit-msg\"]\n")?;
    let found = diagnostics
        .iter()
        .find(|d| d.code == codes::HOOK_STEP)
        .ok_or_else(|| format!("{diagnostics:?}"))?;
    assert!(found.what.contains("codebase:commit-msg"), "{found:?}");
    assert!(found.fix.contains("commit-msg"), "{found:?}");
    Ok(())
}

#[test]
fn pre_push_is_not_validated_here() -> Test {
    let parsed =
        contract("[hooks]\npre-push = [\"codebase run check --affected\", \"anything at all\"]\n")?;
    let hooks = parsed.hooks.ok_or("no hooks")?;
    assert_eq!(hooks.pre_push.len(), 2);
    Ok(())
}

#[test]
fn on_missing_is_warn_or_fail() -> Test {
    let parsed = contract("[hooks]\non_missing = \"fail\"\n")?;
    assert_eq!(hook_on_missing(parsed.hooks.as_ref()), OnMissing::Fail);
    let parsed = contract("[hooks]\non_missing = \"warn\"\n")?;
    assert_eq!(hook_on_missing(parsed.hooks.as_ref()), OnMissing::Warn);
    assert_eq!(OnMissing::Warn.word(), "warn");
    assert_eq!(OnMissing::Fail.word(), "fail");
    // The default, with or without a `[hooks]` table.
    let parsed = contract("[hooks]\npre-commit = [\"codebase:check\"]\n")?;
    assert_eq!(hook_on_missing(parsed.hooks.as_ref()), OnMissing::Warn);
    assert_eq!(hook_on_missing(None), OnMissing::Warn);
    // Nothing in the serialised contract when it is not set.
    assert!(!serde_json::to_string(&parsed)?.contains("on_missing"));

    for value in ["\"ignore\"", "\"WARN\"", "true", "1"] {
        let diagnostics = refused(&format!("schema = 1\n\n[hooks]\non_missing = {value}\n"))?;
        assert!(
            diagnostics
                .iter()
                .any(|d| d.code == codes::INVALID_VALUE || d.code == codes::INVALID_TYPE),
            "{value}: {diagnostics:?}"
        );
    }
    Ok(())
}

#[test]
fn another_key_of_hooks_is_unknown() -> Test {
    for source in [
        "schema = 1\n\n[hooks]\npost-merge = [\"codebase:check\"]\n",
        "schema = 1\n\n[hooks]\nonmissing = \"warn\"\n",
    ] {
        let diagnostics = refused(source)?;
        assert!(
            diagnostics.iter().any(|d| d.code == codes::UNKNOWN_KEY),
            "{source}: {diagnostics:?}"
        );
    }
    Ok(())
}

#[test]
fn the_fixtures_use_the_built_in_form() -> Test {
    for name in ["forgeron", "all-sections"] {
        let path = root()
            .join("tests/fixtures/contract/valid")
            .join(format!("{name}.toml"));
        let text = fs::read_to_string(&path)?;
        let parsed = parse(&text).map_err(|d| format!("{name}: {d:?}"))?;
        let hooks = parsed.hooks.as_ref().ok_or("no hooks")?;
        for entry in hooks
            .pre_commit
            .steps()
            .iter()
            .chain(&hooks.commit_msg.steps())
        {
            assert!(
                entry.id().starts_with("codebase:"),
                "{name}: {}",
                entry.id()
            );
        }
        assert!(!hooks.commit_msg.is_empty(), "{name}");
    }
    Ok(())
}

#[test]
fn the_committed_schema_has_on_missing_and_the_events() -> Test {
    let text = fs::read_to_string(root().join("schema/codebase-1.json"))?;
    let schema: Value = serde_json::from_str(&text)?;
    let hooks = schema
        .pointer("/$defs/Hooks/properties")
        .ok_or("no Hooks in the schema")?;
    for key in ["pre-commit", "commit-msg", "pre-push", "on_missing"] {
        assert!(hooks.get(key).is_some(), "{key}");
    }
    let schema_text = serde_json::to_string(hooks.get("on_missing").ok_or("on_missing")?)?;
    assert!(
        schema_text.contains("warn") && schema_text.contains("fail"),
        "{schema_text}"
    );
    Ok(())
}
