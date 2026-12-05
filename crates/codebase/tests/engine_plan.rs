//! MIS-0098 K1: a capability a project requires, whose engine resolves and has a `check` table
//! over the project, is a task of the plan named after the capability (`packages/a#format`); an
//! explicit task of the contract replaces it; an engine whose tool the toolchain does not hold
//! (CBK-0660), whose pattern is not a regex (CBK-0662) or whose template asks for `{config}`
//! (CBK-0663) makes the plan say so. A plan without engine tasks is what it was.
//!
//! The layer is `tests/fixtures/engines/fx-engines`; nothing is run.

mod support;

use std::error::Error;

use serde_json::Value;
use support::engines::repository;
use support::{code, codebase, err, out};

type Test = Result<(), Box<dyn Error>>;

const KINDS: &str = "[kinds.req]\npaths = [\"packages/a\", \"packages/c\"]\nrequires_capabilities = [\"format\"]\n\n\
[kinds.req.capabilities.format]\nengine = \"fmt-ok\"\n\n\
[kinds.other]\npaths = [\"packages/b\"]\n\n\
[kinds.staged]\npaths = [\"packages/e\"]\nrequires_capabilities = [\"format\"]\n\n\
[kinds.staged.capabilities.format]\nengine = \"fmt-staged\"\n\n\
[project.\"packages/c\".tasks.format]\nrun = \"echo mine\"\n";

fn plan(dir: &std::path::Path, target: &str) -> Result<Value, Box<dyn Error>> {
    let output = codebase(dir, &["plan", target, "--format", "json"])?;
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    Ok(serde_json::from_str(&out(&output))?)
}

fn task<'v>(plan: &'v Value, id: &str) -> Result<&'v Value, Box<dyn Error>> {
    plan["tasks"]
        .as_array()
        .and_then(|tasks| tasks.iter().find(|t| t["id"] == id))
        .ok_or_else(|| format!("no task {id} in {plan}").into())
}

fn ids(plan: &Value) -> Vec<String> {
    plan["tasks"]
        .as_array()
        .map(|tasks| {
            tasks
                .iter()
                .filter_map(|t| t["id"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_required_resolved_capability_is_a_task() -> Test {
    let repo = repository(&["a", "b", "c", "e"], &[], KINDS)?;
    let plan = plan(&repo.0, "format")?;
    // a: required, resolved, `project` table. b: not required. c: an explicit task. e: the
    // table is for staged files (hooks, MIS-0094): no task here.
    assert_eq!(ids(&plan), ["packages/a#format", "packages/c#format"]);
    let a = task(&plan, "packages/a#format")?;
    assert_eq!(a["name"], "format");
    assert_eq!(a["project"], "packages/a");
    assert_eq!(a["cwd"], "packages/a");
    assert_eq!(a["command"]["run"], "sh -c 'echo checking packages/a .'");
    assert_eq!(a["inputs"], serde_json::json!(["**/*.txt"]));
    assert!(a["outputs"].as_array().is_some_and(Vec::is_empty));
    let engine = &a["engine"];
    assert_eq!(engine["capability"], "format");
    assert_eq!(engine["engine"], "fmt-ok");
    assert_eq!(engine["mode"], "check");
    assert_eq!(engine["tool"], "rust");
    assert_eq!(engine["parse"], "unified-diff");
    for digest in ["file_digest", "settings_digest"] {
        let text = engine[digest].as_str().unwrap_or_default();
        assert_eq!(text.len(), 64, "{digest}: {engine}");
    }
    // Where it was defined: the engine file of its layer.
    assert_eq!(a["defined"][0]["file"], "engines/fmt-ok.toml");
    assert_eq!(a["defined"][0]["layer"], "path:layers/fx-engines");
    assert_eq!(a["provenance"]["run"][0]["file"], "engines/fmt-ok.toml");
    Ok(())
}

#[test]
fn an_explicit_task_is_the_only_one() -> Test {
    let repo = repository(&["a", "b", "c", "e"], &[], KINDS)?;
    let plan = plan(&repo.0, "packages/c#format")?;
    let c = task(&plan, "packages/c#format")?;
    assert_eq!(c["command"]["run"], "echo mine");
    assert!(c.get("engine").is_none(), "{c}");
    assert_eq!(c["defined"][0]["file"], "codebase.toml");
    Ok(())
}

#[test]
fn an_explicit_task_hides_an_engine_that_could_not_be_made() -> Test {
    let contract = "[kinds.req]\npaths = [\"packages/a\"]\nrequires_capabilities = [\"format\"]\n\n\
        [kinds.req.capabilities.format]\nengine = \"fmt-ghost\"\n\n\
        [project.\"packages/a\".tasks.format]\nrun = \"echo mine\"\n";
    let repo = repository(&["a"], &[], contract)?;
    let plan = plan(&repo.0, "format")?;
    assert_eq!(ids(&plan), ["packages/a#format"]);
    Ok(())
}

#[test]
fn a_task_by_name_and_by_id_both_plan() -> Test {
    let repo = repository(&["a", "b", "c", "e"], &[], KINDS)?;
    let text = codebase(&repo.0, &["plan", "packages/a#format"])?;
    assert_eq!(code(&text), 0, "{}", err(&text));
    assert!(out(&text).contains("packages/a#format"), "{}", out(&text));
    Ok(())
}

#[test]
fn a_plan_without_engine_tasks_is_what_it_was() -> Test {
    // The same repository, once with the requirement (but a table for staged files only, so no
    // task) and once with no requirement at all: the same plan, byte for byte.
    // The tasks are written first, so that the lines of the contract are the same.
    let hello = "[tasks.hello]\nfor = \"kind:k\"\nrun = \"echo hello\"\n\n";
    let with = format!(
        "{hello}[kinds.k]\npaths = [\"packages/*\"]\nrequires_capabilities = [\"format\"]\n\n\
         [kinds.k.capabilities.format]\nengine = \"fmt-staged\"\n"
    );
    let without = format!("{hello}[kinds.k]\npaths = [\"packages/*\"]\n");
    let one = repository(&["a", "b"], &[], &with)?;
    let two = repository(&["a", "b"], &[], &without)?;
    let first = codebase(&one.0, &["plan", "hello", "--format", "json"])?;
    let second = codebase(&two.0, &["plan", "hello", "--format", "json"])?;
    assert_eq!(code(&first), 0, "{}", err(&first));
    assert_eq!(out(&first), out(&second));
    assert!(!out(&first).contains("\"engine\""), "{}", out(&first));
    Ok(())
}

fn failing(engine: &str) -> String {
    format!(
        "[kinds.req]\npaths = [\"packages/a\"]\nrequires_capabilities = [\"format\"]\n\n\
         [kinds.req.capabilities.format]\nengine = \"{engine}\"\n"
    )
}

#[test]
fn a_tool_the_toolchain_does_not_hold_is_cbk_0660() -> Test {
    let repo = repository(&["a"], &[], &failing("fmt-ghost"))?;
    let output = codebase(&repo.0, &["plan", "format"])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    let text = err(&output);
    assert!(text.contains("CBK-0660"), "{text}");
    for word in ["fmt-ghost", "ghost", "rust"] {
        assert!(text.contains(word), "{word} in {text}");
    }
    Ok(())
}

#[test]
fn a_pattern_that_is_not_a_regex_is_cbk_0662() -> Test {
    let repo = repository(&["a"], &[], &failing("fmt-regex"))?;
    let output = codebase(&repo.0, &["plan", "format"])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    let text = err(&output);
    assert!(text.contains("CBK-0662"), "{text}");
    assert!(text.contains("fmt-regex"), "{text}");
    assert!(text.contains("(?P<path>["), "{text}");
    Ok(())
}

#[test]
fn a_config_placeholder_is_refused_when_the_task_is_made() -> Test {
    let repo = repository(&["a"], &[], &failing("fmt-config"))?;
    let output = codebase(&repo.0, &["plan", "format"])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    let text = err(&output);
    assert!(text.contains("CBK-0663"), "{text}");
    assert!(text.contains("{config}"), "{text}");
    Ok(())
}
