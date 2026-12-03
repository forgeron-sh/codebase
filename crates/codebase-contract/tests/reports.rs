//! Milestone J3 acceptance check (MIS-0041): the optional task key `reports`.
//!
//! `reports = ["junit:<glob>", ...]` is accepted on a task of `[tasks]` and of a project's
//! tasks; an unknown kind, an empty glob, an absolute glob or one with a `..` segment is a
//! contract error, CBK-0560, located at the entry. The committed schema has the optional
//! property in each place a task is described, and a contract without `reports` means what it
//! meant.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_contract::{codes, parse};
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn reports_are_accepted_on_a_task_and_in_an_override() -> Test {
    let source = "schema = 1\n\n\
                  [tasks.test]\nfor = \"*\"\nrun = \"vitest run\"\nreports = [\"junit:reports/*.xml\", \"junit:target/nextest/ci/junit.xml\"]\n\n\
                  [project.\"packages/a\".tasks.test]\nreports = [\"junit:**/junit.xml\"]\n";
    let contract = parse(source).map_err(|d| format!("{d:?}"))?;
    assert_eq!(
        contract.tasks.get("test").map(|t| t.reports.clone()),
        Some(vec![
            "junit:reports/*.xml".to_owned(),
            "junit:target/nextest/ci/junit.xml".to_owned()
        ])
    );
    assert_eq!(
        contract
            .project
            .get("packages/a")
            .and_then(|p| p.tasks.get("test"))
            .map(|t| t.reports.clone()),
        Some(vec!["junit:**/junit.xml".to_owned()])
    );
    Ok(())
}

#[test]
fn a_contract_without_reports_is_unchanged() -> Test {
    let source = "schema = 1\n\n[tasks.test]\nfor = \"*\"\nrun = \"vitest run\"\n";
    let contract = parse(source).map_err(|d| format!("{d:?}"))?;
    let task = contract.tasks.get("test").ok_or("no task")?;
    assert!(task.reports.is_empty());
    // Serialised back, a task without reports has no `reports` key.
    let text = serde_json::to_string(task)?;
    assert!(!text.contains("reports"), "{text}");
    Ok(())
}

#[test]
fn a_refused_entry_is_a_contract_error_at_the_entry() -> Test {
    for (entry, said) in [
        ("xunit:x.xml", "kind"),
        ("junit", "kind"),
        ("junit:", "empty"),
        ("junit:/abs/junit.xml", "absolute"),
        ("junit:../x.xml", ".."),
        ("junit:reports/../../x.xml", ".."),
        ("junit:C:/reports/x.xml", "absolute"),
        ("junit:\\\\server\\x.xml", "absolute"),
    ] {
        let source = format!(
            "schema = 1\n\n[tasks.test]\nfor = \"*\"\nrun = \"vitest run\"\nreports = [\n  \"junit:ok/*.xml\",\n  '{entry}',\n]\n"
        );
        let diagnostics = match parse(&source) {
            Ok(_) => return Err(format!("{entry}: accepted").into()),
            Err(diagnostics) => diagnostics,
        };
        assert_eq!(diagnostics.len(), 1, "{entry}: {diagnostics:?}");
        let found = diagnostics.first().ok_or("no diagnostic")?;
        assert_eq!(found.code, codes::REPORTS, "{entry}");
        assert_eq!(found.code, "CBK-0560");
        assert!(found.what.contains(said), "{entry}: {}", found.what);
        assert!(found.what.contains("tasks.test.reports"), "{}", found.what);
        assert!(!found.why.is_empty() && !found.fix.is_empty());
        assert!(found.docs.ends_with("CBK-0560"));
        // The second entry of the list, on line 8.
        assert_eq!(found.location.map(|l| l.line), Some(8), "{entry}");
    }
    // In an override too.
    let source = "schema = 1\n\n[tasks.test]\nfor = \"*\"\nrun = \"t\"\n\n[project.\"packages/a\".tasks.test]\nreports = [\"tap:x\"]\n";
    let diagnostics = parse(source).err().ok_or("accepted")?;
    assert_eq!(
        diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["CBK-0560"]
    );
    Ok(())
}

#[test]
fn the_schema_has_the_optional_property_on_every_task() -> Test {
    let schema: Value =
        serde_json::from_str(&fs::read_to_string(root().join("schema/codebase-1.json"))?)?;
    let task = &schema["$defs"]["Task"];
    assert_eq!(task["properties"]["reports"]["type"], "array");
    let required = task["required"].as_array().cloned().unwrap_or_default();
    assert!(!required.iter().any(|r| r == "reports"));
    let validator = jsonschema::validator_for(&schema)?;
    let instance: Value = toml::from_str(
        "schema = 1\n\n[tasks.test]\nfor = \"*\"\nrun = \"t\"\nreports = [\"junit:r/*.xml\"]\n\n[project.\"p\".tasks.test]\nreports = [\"junit:x.xml\"]\n",
    )?;
    let errors: Vec<String> = validator
        .iter_errors(&instance)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    Ok(())
}
