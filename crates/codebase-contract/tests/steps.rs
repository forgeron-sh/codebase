//! MIS-0050 J1: a step of a workflow is a string or a table with `id`, `targets` and `needs`
//! (DEC-0057). The problems a contract alone shows each have a code from CBK-0566, the line of
//! the step, and `matrix` and `when` are unknown keys until MIS-0051. Across `extends`, steps
//! are merged by id.

use std::error::Error;

use codebase_contract::{Contract, Diagnostic, StepEntry, StepTable, codes, merge, parse};

type Test = Result<(), Box<dyn Error>>;

const TASKS: &str = "schema = 1\n\n[tasks.fmt]\nfor = \"*\"\nrun = \"fmt\"\n\n[tasks.test]\nfor = \"*\"\nrun = \"test\"\n\n";

fn contract(more: &str) -> Result<Contract, Box<dyn Error>> {
    parse(&format!("{TASKS}{more}")).map_err(|d| format!("{d:#?}").into())
}

fn problems(more: &str) -> Vec<Diagnostic> {
    match parse(&format!("{TASKS}{more}")) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics,
    }
}

fn steps(contract: &Contract, workflow: &str) -> Result<Vec<StepEntry>, Box<dyn Error>> {
    Ok(contract
        .workflows
        .get(workflow)
        .ok_or("no such workflow")?
        .steps
        .clone())
}

fn table(id: &str, targets: Option<&[&str]>, needs: &[&str]) -> StepEntry {
    StepEntry::Table(StepTable {
        id: id.to_owned(),
        targets: targets.map(|t| t.iter().map(|s| (*s).to_owned()).collect()),
        needs: needs.iter().map(|s| (*s).to_owned()).collect(),
    })
}

fn text(value: &str) -> StepEntry {
    StepEntry::Text(value.to_owned())
}

#[test]
fn strings_and_tables_mix_in_one_array() -> Test {
    let c = contract(
        "[workflows.check]\nsteps = [\"codebase:check\", { id = \"fmt\" }, { id = \"done\", targets = [], needs = [\"fmt\", \"test\"] }, \"test\"]\n",
    )?;
    assert_eq!(
        steps(&c, "check")?,
        [
            text("codebase:check"),
            table("fmt", None, &[]),
            table("done", Some(&[]), &["fmt", "test"]),
            text("test"),
        ]
    );
    Ok(())
}

/// The array of tables and the inline form read to the same model.
#[test]
fn an_array_of_tables_reads_as_the_inline_form() -> Test {
    let inline = contract(
        "[workflows.check]\nsteps = [{ id = \"fmt\" }, { id = \"gate\", targets = [], needs = [\"fmt\"] }]\n",
    )?;
    let long = contract(
        "[[workflows.check.steps]]\nid = \"fmt\"\n\n[[workflows.check.steps]]\nid = \"gate\"\ntargets = []\nneeds = [\"fmt\"]\n",
    )?;
    assert_eq!(inline, long);
    Ok(())
}

/// Question 1 of the mission: the pinned `toml` reads an inline table over several lines
/// (TOML 1.1).
#[test]
fn an_inline_table_may_span_lines() -> Test {
    let wide = contract(
        "[workflows.check]\nsteps = [\n  { id = \"fmt\",\n    targets = [\"fmt\"],\n  },\n  \"test\",\n]\n",
    )?;
    assert_eq!(
        steps(&wide, "check")?,
        [table("fmt", Some(&["fmt"]), &[]), text("test")]
    );
    Ok(())
}

#[test]
fn matrix_and_when_are_unknown_keys_until_mis_0051() {
    for key in ["matrix", "when"] {
        let found = problems(&format!(
            "[workflows.check]\nsteps = [{{ id = \"fmt\", {key} = 1 }}]\n"
        ));
        assert_eq!(found.len(), 1, "{found:#?}");
        let what = &found[0].what;
        assert_eq!(found[0].code, codes::UNKNOWN_KEY);
        assert!(what.starts_with(&format!("unknown key `{key}`")), "{what}");
        assert!(what.contains("steps"), "{what}");
    }
    let found = problems("[workflows.check]\nsteps = [{ id = \"fmt\", need = [\"x\"] }]\n");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].what.contains("did you mean `needs`?"),
        "{:?}",
        found[0]
    );
    assert_eq!(found[0].location.map(|l| l.line), Some(12));
}

#[test]
fn a_table_without_an_id_is_refused() {
    let found = problems("[workflows.check]\nsteps = [{ targets = [\"fmt\"] }]\n");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].what.contains("`id`"), "{:?}", found[0]);
}

fn only(more: &str, code: &str, line: u32) -> Result<Diagnostic, Box<dyn Error>> {
    let mut found = problems(more);
    assert_eq!(found.len(), 1, "{found:#?}");
    let d = found.pop().ok_or("none")?;
    assert_eq!(d.code, code, "{d:?}");
    assert_eq!(d.location.map(|l| l.line), Some(line), "{d:?}");
    Ok(d)
}

#[test]
fn the_codes_of_the_steps_are_in_order_from_0566() {
    assert_eq!(
        codes::STEPS,
        [
            "CBK-0566", "CBK-0567", "CBK-0568", "CBK-0569", "CBK-0570", "CBK-0571", "CBK-0572"
        ]
    );
}

#[test]
fn an_id_that_is_not_valid_is_refused() -> Test {
    for id in [
        "",
        "-a",
        ".a",
        "_a",
        "a b",
        "a#b",
        "a:b",
        "é",
        &"x".repeat(65),
    ] {
        let d = only(
            &format!("[workflows.check]\nsteps = [{{ id = \"{id}\", targets = [\"fmt\"] }}]\n"),
            codes::STEP_ID,
            12,
        )?;
        assert!(
            d.what.contains("an id that is not valid"),
            "{id}: {}",
            d.what
        );
    }
    let long = "x".repeat(64);
    for id in ["a", "A1", "0", "a-b_c.d", &long] {
        let found = problems(&format!(
            "[workflows.check]\nsteps = [{{ id = \"{id}\", targets = [\"fmt\"] }}]\n"
        ));
        assert!(found.is_empty(), "{id}: {found:#?}");
    }
    Ok(())
}

#[test]
fn two_tables_with_one_id_or_a_table_with_the_text_of_a_string_are_refused() -> Test {
    let d = only(
        "[workflows.check]\nsteps = [\n  { id = \"a\", targets = [\"fmt\"] },\n  { id = \"a\", targets = [\"test\"] },\n]\n",
        codes::STEP_DUPLICATE,
        14,
    )?;
    assert!(d.what.contains("step 1"), "{}", d.what);
    only(
        "[workflows.check]\nsteps = [\"fmt\", { id = \"fmt\", targets = [\"test\"] }]\n",
        codes::STEP_DUPLICATE,
        12,
    )?;
    only(
        "[workflows.check]\nsteps = [{ id = \"fmt\" }, \"fmt\"]\n",
        codes::STEP_DUPLICATE,
        12,
    )?;
    // A string written twice is one step, as before.
    assert!(problems("[workflows.check]\nsteps = [\"fmt\", \"fmt\", \"test\"]\n").is_empty());
    Ok(())
}

#[test]
fn needs_must_name_a_step_of_the_workflow() -> Test {
    let d = only(
        "[workflows.check]\nsteps = [\"fmt\", { id = \"g\", targets = [], needs = [\"lint\"] }]\n",
        codes::STEP_UNKNOWN_NEED,
        12,
    )?;
    assert!(d.what.contains("needs `lint`"), "{}", d.what);
    assert!(d.fix.contains("`fmt`"), "{}", d.fix);
    // `codebase:check` is an id like another.
    assert!(
        problems(
            "[workflows.check]\nsteps = [\"codebase:check\", { id = \"g\", targets = [], needs = [\"codebase:check\"] }]\n"
        )
        .is_empty()
    );
    Ok(())
}

#[test]
fn a_step_cannot_need_itself() -> Test {
    only(
        "[workflows.check]\nsteps = [{ id = \"fmt\", needs = [\"fmt\"] }]\n",
        codes::STEP_SELF_NEED,
        12,
    )?;
    Ok(())
}

#[test]
fn a_cycle_has_one_diagnostic_per_step_each_at_its_line() {
    let found = problems(
        "[workflows.check]\nsteps = [\n  { id = \"a\", targets = [\"fmt\"], needs = [\"c\"] },\n  { id = \"b\", targets = [\"fmt\"], needs = [\"a\"] },\n  { id = \"c\", targets = [\"test\"], needs = [\"b\"] },\n  { id = \"d\", targets = [\"test\"], needs = [\"c\"] },\n]\n",
    );
    assert_eq!(found.len(), 3, "{found:#?}");
    assert!(found.iter().all(|d| d.code == codes::STEP_CYCLE));
    let lines: Vec<Option<u32>> = found.iter().map(|d| d.location.map(|l| l.line)).collect();
    assert_eq!(lines, [Some(13), Some(14), Some(15)]);
    for d in &found {
        assert!(d.what.ends_with("a -> c -> b -> a"), "{}", d.what);
    }
    assert!(
        found[0].what.contains("step 1 (`a`) needs `c`"),
        "{}",
        found[0].what
    );
    assert!(
        found[1].what.contains("step 2 (`b`) needs `a`"),
        "{}",
        found[1].what
    );
    assert!(
        found[2].what.contains("step 3 (`c`) needs `b`"),
        "{}",
        found[2].what
    );
}

#[test]
fn a_gate_needs_something() -> Test {
    only(
        "[workflows.check]\nsteps = [\"fmt\", { id = \"g\", targets = [] }]\n",
        codes::STEP_GATE,
        12,
    )?;
    // A step with targets needs nothing.
    assert!(
        problems("[workflows.check]\nsteps = [{ id = \"g\", targets = [\"fmt\"] }]\n").is_empty()
    );
    Ok(())
}

#[test]
fn an_empty_target_is_refused() -> Test {
    only(
        "[workflows.check]\nsteps = [{ id = \"g\", targets = [\"fmt\", \"\"] }]\n",
        codes::STEP_EMPTY_TARGET,
        12,
    )?;
    Ok(())
}

/// The existing problems of CBK-0539 keep their code, for the targets of a table too.
#[test]
fn a_target_of_a_table_follows_the_rules_of_a_string_step() -> Test {
    let d = only(
        "[workflows.a]\nsteps = [\"fmt\"]\n\n[workflows.check]\nsteps = [{ id = \"x\", targets = [\"a\"] }]\n",
        codes::WORKFLOW,
        15,
    )?;
    assert!(d.what.contains("names a workflow"), "{}", d.what);
    let d = only(
        "[workflows.check]\nsteps = [{ id = \"x\", targets = [\"codebase:nope\"] }]\n",
        codes::WORKFLOW,
        12,
    )?;
    assert!(d.what.contains("no built-in step"), "{}", d.what);
    Ok(())
}

// ---------------------------------------------------------------- the merge by id

fn merged(base: &str, overlay: &str) -> Result<Vec<StepEntry>, Box<dyn Error>> {
    let a = contract(base)?;
    let b = contract(overlay)?;
    let m = merge(&a, &b).map_err(|d| format!("{d:?}"))?;
    steps(&m, "check")
}

#[test]
fn a_later_table_replaces_the_step_of_its_id_whole_and_in_place() -> Test {
    let result = merged(
        "[workflows.check]\nsteps = [{ id = \"fmt\", targets = [\"fmt\"], needs = [\"a\"] }, \"a\", \"test\"]\n",
        "[workflows.check]\nsteps = [{ id = \"fmt\", targets = [\"test\"] }, \"b\"]\n",
    )?;
    assert_eq!(
        result,
        [
            table("fmt", Some(&["test"]), &[]),
            text("a"),
            text("test"),
            text("b")
        ]
    );
    Ok(())
}

#[test]
fn a_string_listed_again_is_a_no_op_and_a_table_replaces_a_string() -> Test {
    let result = merged(
        "[workflows.check]\nsteps = [\"fmt\", { id = \"test\", targets = [\"test\"] }]\n",
        "[workflows.check]\nsteps = [\"test\", { id = \"fmt\", needs = [\"test\"] }]\n",
    )?;
    assert_eq!(
        result,
        [
            table("fmt", None, &["test"]),
            table("test", Some(&["test"]), &[])
        ]
    );
    Ok(())
}

#[test]
fn a_removal_drops_the_string_it_names_and_strings_merge_as_before() -> Test {
    let result = merged(
        "[workflows.check]\nsteps = [\"fmt\", \"test\"]\n",
        "[workflows.check]\nsteps = [\"!fmt\", \"x\", \"test\"]\n",
    )?;
    assert_eq!(result, [text("test"), text("x")]);
    Ok(())
}

// ------------------------------------------------------------------ the JSON Schema

#[test]
fn the_schema_accepts_the_step_tables_of_a_fixture_and_refuses_unknown_keys() -> Test {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text =
        std::fs::read_to_string(root.join("tests/fixtures/contract/valid/workflow-steps.toml"))?;
    // The fixture is a contract of the parser too.
    parse(&text).map_err(|d| format!("{d:#?}"))?;
    let schema: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(
        root.join("schema/codebase-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    let instance: serde_json::Value = toml::from_str(&text)?;
    let errors: Vec<String> = validator
        .iter_errors(&instance)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    for bad in [
        "schema = 1\n[workflows.w]\nsteps = [{ id = \"a\", matrix = 1 }]\n",
        "schema = 1\n[workflows.w]\nsteps = [{ targets = [\"a\"] }]\n",
        "schema = 1\n[workflows.w]\nsteps = [1]\n",
    ] {
        let instance: serde_json::Value = toml::from_str(bad)?;
        assert!(!validator.is_valid(&instance), "{bad}");
    }
    Ok(())
}
