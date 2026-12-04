//! MIS-0051 J1: a table step reads `matrix` and `when` (DEC-0058). The problems that need no
//! workspace and no CEL have codes from CBK-0573, each at the line of its axis. A matrix is a
//! value of the step's own table, which a later text replaces whole, so each rule is checked
//! per text. Whether a `when` parses and which names of `env` it reads are found in the
//! merged contract (`crates/codebase/tests/matrix_cli.rs`, `crates/codebase-plan/tests`).

use std::collections::BTreeMap;
use std::error::Error;

use codebase_contract::{Contract, Diagnostic, StepEntry, codes, merge, parse};

type Test = Result<(), Box<dyn Error>>;

const HEAD: &str = "schema = 1\n\n[tasks.fmt]\nfor = \"*\"\nrun = \"fmt\"\n\n[tasks.test]\nfor = \"*\"\nrun = \"test\"\n\n";

/// `HEAD` is 10 lines: the workflow table is on line 11, its `steps` on line 12 and the first step on line 13.
fn problems(more: &str) -> Vec<Diagnostic> {
    match parse(&format!("{HEAD}{more}")) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics,
    }
}

fn contract(more: &str) -> Result<Contract, Box<dyn Error>> {
    parse(&format!("{HEAD}{more}")).map_err(|d| format!("{d:#?}").into())
}

fn step(more: &str) -> String {
    format!("[workflows.check]\nsteps = [\n  {more},\n]\n")
}

#[test]
fn the_codes_follow_the_steps_up_to_0579() {
    assert_eq!(
        codes::MATRIX,
        [
            "CBK-0573", "CBK-0574", "CBK-0575", "CBK-0576", "CBK-0577", "CBK-0578", "CBK-0579"
        ]
    );
}

#[test]
fn a_matrix_and_a_when_are_read() -> Test {
    let c = contract(&step(
        "{ id = \"t\", targets = [\"test\"], matrix = { project = \"kind:crate\", platform = [\"linux-x64-gnu\", \"darwin-arm64\"], target = [\"a\", \"b/c\", \"1.2\"] }, when = \"ci && affected\" }",
    ))?;
    let steps = &contract_steps(&c)?;
    let StepEntry::Table(table) = steps.first().ok_or("no step")? else {
        return Err("not a table".into());
    };
    assert_eq!(table.when.as_deref(), Some("ci && affected"));
    let matrix: &BTreeMap<String, serde_json::Value> = table.matrix.as_ref().ok_or("no matrix")?;
    assert_eq!(matrix.len(), 3);
    assert_eq!(
        matrix.get("project"),
        Some(&serde_json::json!("kind:crate"))
    );
    Ok(())
}

fn contract_steps(c: &Contract) -> Result<Vec<StepEntry>, Box<dyn Error>> {
    Ok(c.workflows.get("check").ok_or("no workflow")?.steps.clone())
}

/// One problem: its code, its line and the start of its message.
fn only(more: &str, code: &str, line: u32, starts: &str) -> Test {
    let found = problems(more);
    assert_eq!(found.len(), 1, "{more}: {found:#?}");
    let d = found.first().ok_or("no problem")?;
    assert_eq!(d.code, code, "{d:?}");
    assert_eq!(d.location.map(|l| l.line), Some(line), "{more}: {d:?}");
    assert!(d.what.contains(starts), "{:?} lacks {starts}", d.what);
    assert!(!d.why.is_empty() && !d.fix.is_empty(), "{d:?}");
    Ok(())
}

#[test]
fn an_axis_name_that_is_not_valid_is_refused() -> Test {
    for name in ["Target", "1x", "a-b", "_x", "a b", "x".repeat(33).as_str()] {
        let more = step(&format!(
            "{{ id = \"t\", targets = [\"test\"], matrix = {{ \"{name}\" = [\"a\"] }} }}"
        ));
        let found = problems(&more);
        assert_eq!(found.len(), 1, "{name}: {found:#?}");
        assert_eq!(
            found.first().map(|d| d.code),
            Some(codes::MATRIX_AXIS),
            "{name}"
        );
    }
    only(
        &step("{ id = \"t\", targets = [\"test\"], matrix = { Target = [\"a\"] } }"),
        "CBK-0573",
        13,
        "axis named `Target`",
    )
}

#[test]
fn more_than_four_axes_or_none_are_refused() -> Test {
    only(
        &step(
            "{ id = \"t\", targets = [\"test\"], matrix = { a = [\"1\"], b = [\"1\"], c = [\"1\"], d = [\"1\"], e = [\"1\"] } }",
        ),
        "CBK-0573",
        13,
        "5 axes",
    )?;
    only(
        &step("{ id = \"t\", targets = [\"test\"], matrix = {} }"),
        "CBK-0573",
        13,
        "no axis",
    )?;
    // Four are fine.
    contract(&step(
        "{ id = \"t\", targets = [\"test\"], matrix = { a = [\"1\"], b = [\"1\"], c = [\"1\"], d = [\"1\"] } }",
    ))?;
    Ok(())
}

#[test]
fn the_values_of_an_axis_are_checked() -> Test {
    let table = |axis: &str| {
        step(&format!(
            "{{ id = \"t\", targets = [\"test\"], matrix = {{ {axis} }} }}"
        ))
    };
    only(&table("target = []"), "CBK-0574", 13, "has no value")?;
    only(
        &table("target = [\"a\", \"b\", \"a\"]"),
        "CBK-0574",
        13,
        "lists `a` twice",
    )?;
    only(
        &table("target = [\"a b\"]"),
        "CBK-0574",
        13,
        "`a b` in the axis `target`",
    )?;
    only(
        &table("target = [\"\"]"),
        "CBK-0574",
        13,
        "not a valid value",
    )?;
    only(
        &table(&format!("target = [\"{}\"]", "x".repeat(65))),
        "CBK-0574",
        13,
        "not a valid value",
    )?;
    only(
        &table("target = \"a\""),
        "CBK-0574",
        13,
        "not a list of strings",
    )?;
    only(
        &table("target = [1]"),
        "CBK-0574",
        13,
        "not a list of strings",
    )?;
    let many: Vec<String> = (0..65).map(|n| format!("\"v{n}\"")).collect();
    only(
        &table(&format!("target = [{}]", many.join(", "))),
        "CBK-0574",
        13,
        "65 values",
    )?;
    let sixty_four: Vec<String> = (0..64).map(|n| format!("\"v{n}\"")).collect();
    contract(&table(&format!("target = [{}]", sixty_four.join(", "))))?;
    Ok(())
}

#[test]
fn the_project_axis_is_a_selector_string() -> Test {
    for value in ["[\"kind:crate\"]", "1", "\"\"", "\"  \"", "true"] {
        let more = step(&format!(
            "{{ id = \"t\", targets = [\"test\"], matrix = {{ project = {value} }} }}"
        ));
        let found = problems(&more);
        assert_eq!(found.len(), 1, "{value}: {found:#?}");
        assert_eq!(
            found.first().map(|d| d.code),
            Some(codes::MATRIX_PROJECT),
            "{value}"
        );
        assert_eq!(
            found.first().and_then(|d| d.location).map(|l| l.line),
            Some(13),
            "{value}"
        );
    }
    Ok(())
}

#[test]
fn a_platform_that_is_unknown_is_refused() -> Test {
    only(
        &step(
            "{ id = \"t\", targets = [\"test\"], matrix = { platform = [\"linux-x64-gnu\", \"plan9-x64\"] } }",
        ),
        "CBK-0576",
        13,
        "`plan9-x64`",
    )?;
    contract(&step(
        "{ id = \"t\", targets = [\"test\"], matrix = { platform = [\"linux-x64-gnu\", \"linux-arm64-musl\", \"darwin-x64\", \"darwin-arm64\", \"windows-x64\", \"windows-arm64\", \"linux-arm64-gnu\", \"linux-x64-musl\"] } }",
    ))?;
    Ok(())
}

#[test]
fn a_matrix_on_a_gate_is_refused() -> Test {
    only(
        &step("{ id = \"g\", targets = [], needs = [\"t\"], matrix = { target = [\"a\"] } }")
            .replace(
                "steps = [\n",
                "steps = [\n  { id = \"t\", targets = [\"test\"] },\n",
            ),
        "CBK-0577",
        14,
        "is a gate",
    )
}

#[test]
fn the_problems_are_all_reported_each_with_its_own_line() -> Test {
    let more = "[workflows.check]\nsteps = [\n  { id = \"a\", targets = [\"test\"], matrix = { Bad = [\"1\"] } },\n  { id = \"b\", targets = [\"test\"], matrix = { platform = [\"nope\"] } },\n  { id = \"c\", targets = [\"test\"], matrix = { target = [] } },\n]\n";
    let found = problems(more);
    let seen: Vec<(&str, Option<u32>)> = found
        .iter()
        .map(|d| (d.code, d.location.map(|l| l.line)))
        .collect();
    assert_eq!(
        seen,
        [
            ("CBK-0573", Some(13)),
            ("CBK-0576", Some(14)),
            ("CBK-0574", Some(15))
        ]
    );
    Ok(())
}

/// A text with `extends` holds only a part of its workflows, but a step table is replaced
/// whole by a later text, so its own `matrix` rules are per text and are kept for it; the
/// merged step is the later one.
#[test]
fn a_later_text_replaces_the_step_with_its_matrix() -> Test {
    let layer = contract(&step(
        "{ id = \"t\", targets = [\"test\"], matrix = { target = [\"a\", \"b\"] }, when = \"ci\" }",
    ))?;
    let own = contract(&step("{ id = \"t\", targets = [\"test\"] }"))?;
    let merged = merge(&layer, &own).map_err(|d| format!("{d:#?}"))?;
    let steps = contract_steps(&merged)?;
    let StepEntry::Table(table) = steps.first().ok_or("none")? else {
        return Err("not a table".into());
    };
    assert!(table.matrix.is_none() && table.when.is_none(), "{table:?}");
    // The other way round, the later text's matrix is the merged one.
    let merged = merge(&own, &layer).map_err(|d| format!("{d:#?}"))?;
    let steps = contract_steps(&merged)?;
    let StepEntry::Table(table) = steps.first().ok_or("none")? else {
        return Err("not a table".into());
    };
    assert_eq!(table.matrix.as_ref().map(BTreeMap::len), Some(1));
    Ok(())
}

#[test]
fn a_string_matrix_or_a_number_when_is_a_type_error() {
    for (key, value) in [("matrix", "\"x\""), ("matrix", "[\"a\"]"), ("when", "1")] {
        let found = problems(&step(&format!(
            "{{ id = \"t\", targets = [\"test\"], {key} = {value} }}"
        )));
        assert_eq!(found.len(), 1, "{key}: {found:#?}");
        assert_eq!(
            found.first().map(|d| d.code),
            Some(codes::INVALID_TYPE),
            "{key}"
        );
    }
}
