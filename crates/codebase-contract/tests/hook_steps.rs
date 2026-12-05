//! Milestone J1 (MIS-0094, DEC-0067): `[hooks.<event>]` as a table of steps, `scope`, `fix`,
//! the `staged` variant of a task, each error with its code and line.

use std::error::Error;

use codebase_contract::{
    Contract, Diagnostic, HookEntry, HookEvent, HookStep, StepEntry, codes, hook_entries,
    hook_steps, parse,
};

type Test = Result<(), Box<dyn Error>>;

const TASKS: &str = "schema = 1\n\n[tasks.fmt]\nrun = \"rustfmt --check .\"\nstaged = { glob = \"**/*.rs\", run = \"rustfmt --check {files}\" }\n\n[tasks.lint]\nrun = \"clippy\"\n\n[workflows.verify]\nsteps = [\"fmt\", \"lint\"]\n\n";

fn contract(hooks: &str) -> Result<Contract, Box<dyn Error>> {
    parse(&format!("{TASKS}{hooks}")).map_err(|d| format!("{d:?}").into())
}

fn refused(hooks: &str) -> Result<Vec<Diagnostic>, Box<dyn Error>> {
    match parse(&format!("{TASKS}{hooks}")) {
        Ok(_) => Err(format!("accepted: {hooks}").into()),
        Err(diagnostics) => Ok(diagnostics),
    }
}

fn line_of(text: &str, needle: &str) -> Result<u32, Box<dyn Error>> {
    let full = format!("{TASKS}{text}");
    let at = full.find(needle).ok_or("needle")?;
    Ok(u32::try_from(full[..at].matches('\n').count() + 1)?)
}

#[test]
fn the_list_form_and_the_table_form_mean_the_same() -> Test {
    let list = contract("[hooks]\npre-commit = [\"codebase:check\", \"fmt\"]\n")?;
    let table = contract("[hooks.pre-commit]\nsteps = [\"codebase:check\", \"fmt\"]\n")?;
    let a = hook_entries(list.hooks.as_ref(), HookEvent::PreCommit);
    let b = hook_entries(table.hooks.as_ref(), HookEvent::PreCommit);
    assert_eq!(a, b);
    assert_eq!(
        a,
        [
            HookEntry::Builtin(HookStep::Check),
            HookEntry::Step(StepEntry::Text("fmt".to_owned()))
        ]
    );
    // The built-in steps of the entries are the same as MIS-0090 gave.
    assert_eq!(
        hook_steps(table.hooks.as_ref(), HookEvent::PreCommit),
        [HookStep::Check]
    );
    Ok(())
}

#[test]
fn a_table_step_has_scope_fix_needs_matrix_and_when() -> Test {
    let parsed = contract(
        "[hooks.pre-commit]\nstrict_index = true\nsteps = [\n  { id = \"fmt\", scope = \"staged\", fix = \"restage\" },\n  { id = \"lint\", needs = [\"fmt\"], when = \"hook == 'pre-commit' && staged.any('**/*.rs')\" },\n]\n",
    )?;
    let hooks = parsed.hooks.as_ref().ok_or("hooks")?;
    assert!(hooks.pre_commit.strict_index());
    let entries = hooks.pre_commit.steps();
    let StepEntry::Table(first) = &entries[0] else {
        return Err("not a table".into());
    };
    assert_eq!(first.scope.as_deref(), Some("staged"));
    assert_eq!(first.fix.as_deref(), Some("restage"));
    let task = parsed.tasks.get("fmt").ok_or("fmt")?;
    let variant = task.staged.as_ref().ok_or("staged")?;
    assert_eq!(variant.glob, "**/*.rs");
    assert_eq!(variant.run, "rustfmt --check {files}");
    Ok(())
}

#[test]
fn a_scope_or_fix_that_is_not_one_is_cbk_0117_at_its_line() -> Test {
    assert_eq!(codes::HOOK_SCOPE, "CBK-0117");
    let hooks = "[hooks.pre-commit]\nsteps = [\n  { id = \"fmt\", scope = \"changed\" },\n  { id = \"lint\", scope = \"staged\", fix = \"stage\" },\n]\n";
    let diagnostics = refused(hooks)?;
    let lines: Vec<(Option<u32>, &str)> = diagnostics
        .iter()
        .filter(|d| d.code == codes::HOOK_SCOPE)
        .map(|d| (d.location.as_ref().map(|l| l.line), d.what.as_str()))
        .collect();
    assert_eq!(lines.len(), 2, "{diagnostics:?}");
    assert_eq!(lines[0].0, Some(line_of(hooks, "scope = \"changed\"")?));
    assert!(lines[0].1.contains("changed"), "{lines:?}");
    assert_eq!(lines[1].0, Some(line_of(hooks, "fix = \"stage\"")?));
    Ok(())
}

#[test]
fn a_fix_needs_the_staged_scope() -> Test {
    let diagnostics =
        refused("[hooks.pre-commit]\nsteps = [{ id = \"fmt\", fix = \"restage\" }]\n")?;
    let found = diagnostics
        .iter()
        .find(|d| d.code == codes::HOOK_SCOPE)
        .ok_or("no code")?;
    assert!(found.what.contains("restage"), "{found:?}");
    assert!(found.fix.contains("scope = \"staged\""), "{found:?}");
    Ok(())
}

#[test]
fn scope_and_fix_are_refused_in_a_workflow() -> Test {
    let source =
        format!("{TASKS}[workflows.other]\nsteps = [{{ id = \"fmt\", scope = \"staged\" }}]\n");
    let diagnostics = parse(&source).err().ok_or("accepted")?;
    let found = diagnostics
        .iter()
        .find(|d| d.code == codes::HOOK_SCOPE)
        .ok_or("no code")?;
    assert!(found.fix.contains("hooks"), "{found:?}");
    Ok(())
}

#[test]
fn a_step_that_names_nothing_is_the_workflow_family_code() -> Test {
    let hooks = "[hooks.pre-commit]\nsteps = [\"fmt\", { id = \"nope\" }]\n";
    let diagnostics = refused(hooks)?;
    let found = diagnostics
        .iter()
        .find(|d| d.code == codes::WORKFLOW)
        .ok_or("no code")?;
    assert!(found.what.contains("nope"), "{found:?}");
    assert_eq!(
        found.location.as_ref().map(|l| l.line),
        Some(line_of(hooks, "{ id = \"nope\" }")?)
    );
    // A workflow is a valid step, a task too, and `project#task`.
    contract("[hooks.pre-commit]\nsteps = [\"verify\", \"app#fmt\", \"fmt\"]\n")?;
    Ok(())
}

#[test]
fn needs_ids_and_cycles_use_the_workflow_codes() -> Test {
    let diagnostics = refused(
        "[hooks.pre-commit]\nsteps = [{ id = \"a\", targets = [\"fmt\"], needs = [\"b\"] }, { id = \"b\", targets = [\"lint\"], needs = [\"a\"] }]\n",
    )?;
    assert!(
        diagnostics.iter().any(|d| d.code == codes::STEP_CYCLE),
        "{diagnostics:?}"
    );
    let diagnostics = refused(
        "[hooks.pre-commit]\nsteps = [{ id = \"a\", targets = [\"fmt\"], needs = [\"zzz\"] }]\n",
    )?;
    assert!(
        diagnostics
            .iter()
            .any(|d| d.code == codes::STEP_UNKNOWN_NEED),
        "{diagnostics:?}"
    );
    let diagnostics =
        refused("[hooks.pre-commit]\nsteps = [{ id = \"a b\", targets = [\"fmt\"] }]\n")?;
    assert!(
        diagnostics.iter().any(|d| d.code == codes::STEP_ID),
        "{diagnostics:?}"
    );
    Ok(())
}

#[test]
fn an_unknown_key_of_the_table_or_a_step_is_an_error() -> Test {
    for hooks in [
        "[hooks.pre-commit]\nstep = [\"fmt\"]\n",
        "[hooks.pre-commit]\nsteps = [{ id = \"fmt\", scoped = \"staged\" }]\n",
    ] {
        let diagnostics = refused(hooks)?;
        assert!(
            diagnostics.iter().any(|d| d.code == codes::UNKNOWN_KEY),
            "{hooks}: {diagnostics:?}"
        );
    }
    Ok(())
}

#[test]
fn a_staged_variant_needs_a_glob_in_the_project_and_files() -> Test {
    assert_eq!(codes::STAGED_VARIANT, "CBK-0118");
    for variant in [
        "{ glob = \"\", run = \"x {files}\" }",
        "{ glob = \"/abs/*.rs\", run = \"x {files}\" }",
        "{ glob = \"../*.rs\", run = \"x {files}\" }",
        "{ glob = \"*.rs\", run = \"x\" }",
        "{ glob = \"*.rs\", run = \"\" }",
    ] {
        let source = format!("schema = 1\n\n[tasks.fmt]\nrun = \"x\"\nstaged = {variant}\n");
        let diagnostics = parse(&source)
            .err()
            .ok_or_else(|| format!("accepted {variant}"))?;
        let found = diagnostics
            .iter()
            .find(|d| d.code == codes::STAGED_VARIANT)
            .ok_or_else(|| format!("{variant}: {diagnostics:?}"))?;
        assert_eq!(
            found.location.as_ref().map(|l| l.line),
            Some(5),
            "{found:?}"
        );
    }
    let source = "schema = 1\n\n[tasks.fmt]\nrun = \"x\"\nstaged = { glob = \"*.rs\", run = \"x\", extra = 1 }\n";
    let diagnostics = parse(source).err().ok_or("accepted")?;
    assert!(diagnostics.iter().any(|d| d.code == codes::UNKNOWN_KEY));
    Ok(())
}

#[test]
fn an_event_with_no_step_keeps_its_default() -> Test {
    let parsed = contract("[hooks.pre-commit]\nstrict_index = true\n")?;
    assert_eq!(
        hook_entries(parsed.hooks.as_ref(), HookEvent::PreCommit),
        [HookEntry::Builtin(HookStep::Check)]
    );
    Ok(())
}
