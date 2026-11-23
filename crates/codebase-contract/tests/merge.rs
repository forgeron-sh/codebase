//! Inheritance and merge semantics of design/02 section 6, as pure functions over parsed
//! contracts (DEC-0016). `extends` is not resolved here.

use std::error::Error;

use codebase_contract::{Contract, Diagnostic, merge, parse};

type Test = Result<(), Box<dyn Error>>;

fn contract(src: &str) -> Result<Contract, Box<dyn Error>> {
    parse(src).map_err(|d| format!("{d:?}").into())
}

fn merged(base: &str, overlay: &str) -> Result<Contract, Box<dyn Error>> {
    merge(&contract(base)?, &contract(overlay)?).map_err(|d| format!("{d:?}").into())
}

fn refused(base: &str, overlay: &str) -> Result<Vec<Diagnostic>, Box<dyn Error>> {
    match merge(&contract(base)?, &contract(overlay)?) {
        Ok(_) => Err("merge accepted a locked change".into()),
        Err(diagnostics) => Ok(diagnostics),
    }
}

#[test]
fn a_later_scalar_wins() -> Test {
    let result = merged(
        "schema = 1\nname = \"org\"\nshape = \"a\"\n",
        "schema = 1\nname = \"repo\"\n",
    )?;
    assert_eq!(result.name.as_deref(), Some("repo"));
    assert_eq!(result.shape.as_deref(), Some("a"));
    Ok(())
}

#[test]
fn tables_merge_deeply_by_key() -> Test {
    let result = merged(
        "schema = 1\n[kinds.app]\npaths = [\"apps/*\"]\nlicence = \"MIT\"\n[kinds.lib]\npaths = [\"libs/*\"]\n",
        "schema = 1\n[kinds.app]\nlicence = \"Apache-2.0\"\ntags = [\"x\"]\n[kinds.doc]\npaths = [\"docs\"]\n",
    )?;
    assert_eq!(result.kinds.len(), 3);
    let app = result.kinds.get("app").ok_or("app")?;
    assert_eq!(app.paths, ["apps/*"]);
    assert_eq!(app.licence.as_deref(), Some("Apache-2.0"));
    assert_eq!(app.tags, ["x"]);
    Ok(())
}

#[test]
fn rules_merge_by_id_and_the_same_id_overrides() -> Test {
    let result = merged(
        "schema = 1\n[[rule]]\nid = \"a\"\nexpr = \"1\"\nseverity = \"warning\"\n[[rule]]\nid = \"b\"\nexpr = \"2\"\n",
        "schema = 1\n[[rule]]\nid = \"a\"\nexpr = \"3\"\nseverity = \"error\"\n[[rule]]\nid = \"c\"\nexpr = \"4\"\n",
    )?;
    let ids: Vec<&str> = result.rule.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c"]);
    let a = result.rule.first().ok_or("a")?;
    assert_eq!(a.expr.as_deref(), Some("3"));
    Ok(())
}

#[test]
fn dependency_rules_merge_by_id_too() -> Test {
    let result = merged(
        "schema = 1\n[[deps.rule]]\nid = \"x\"\ndeny = { from = \"kind:a\", to = \"kind:b\" }\n",
        "schema = 1\n[[deps.rule]]\nid = \"x\"\ndeny = { from = \"kind:c\", to = \"kind:d\" }\n[[deps.rule]]\nid = \"y\"\ndeny = { from = \"kind:a\", to = \"kind:c\" }\n",
    )?;
    let rules = result.deps.ok_or("deps")?.rule;
    assert_eq!(rules.len(), 2);
    Ok(())
}

#[test]
fn plain_arrays_concatenate_without_duplicates() -> Test {
    let result = merged(
        "schema = 1\n[env]\npass = [\"HOME\", \"PATH\"]\n",
        "schema = 1\n[env]\npass = [\"PATH\", \"TERM\"]\n",
    )?;
    assert_eq!(result.env.ok_or("env")?.pass, ["HOME", "PATH", "TERM"]);
    Ok(())
}

#[test]
fn a_bang_entry_removes_the_named_one() -> Test {
    let result = merged(
        "schema = 1\n[kinds.app]\nrequires = [\"README.md\", \"LICENSE\", \"moon.yml?\"]\n",
        "schema = 1\n[kinds.app]\nrequires = [\"!LICENSE\", \"CHANGELOG.md\"]\n",
    )?;
    let app = result.kinds.get("app").ok_or("app")?;
    assert_eq!(app.requires, ["README.md", "moon.yml?", "CHANGELOG.md"]);
    Ok(())
}

#[test]
fn removing_something_absent_is_harmless() -> Test {
    let result = merged(
        "schema = 1\n[env]\npass = [\"HOME\"]\n",
        "schema = 1\n[env]\npass = [\"!NOPE\"]\n",
    )?;
    assert_eq!(result.env.ok_or("env")?.pass, ["HOME"]);
    Ok(())
}

#[test]
fn the_result_is_a_valid_contract_and_merging_is_idempotent() -> Test {
    let base =
        "schema = 1\nname = \"o\"\n[env]\npass = [\"A\"]\n[[rule]]\nid = \"a\"\nexpr = \"1\"\n";
    let once = merged(base, base)?;
    assert_eq!(once, contract(base)?);
    Ok(())
}

#[test]
fn a_locked_rule_cannot_be_overridden() -> Test {
    let diagnostics = refused(
        "schema = 1\n[[rule]]\nid = \"no-secrets\"\ndelegate = { task = \"secrets\" }\nlocked = true\n",
        "schema = 1\n[[rule]]\nid = \"no-secrets\"\nexpr = \"true\"\nseverity = \"info\"\n",
    )?;
    let first = diagnostics.first().ok_or("none")?;
    assert_eq!(first.code, "CBK-0120");
    assert!(first.what.contains("`no-secrets`"), "{}", first.what);
    Ok(())
}

#[test]
fn a_locked_dependency_rule_cannot_be_overridden() -> Test {
    let diagnostics = refused(
        "schema = 1\n[[deps.rule]]\nid = \"x\"\ndeny = { from = \"kind:a\", to = \"kind:b\" }\nlocked = true\n",
        "schema = 1\n[[deps.rule]]\nid = \"x\"\ndeny = { from = \"kind:a\", to = \"kind:c\" }\n",
    )?;
    assert_eq!(diagnostics.first().map(|d| d.code), Some("CBK-0120"));
    Ok(())
}

#[test]
fn a_locked_rule_cannot_be_waived() -> Test {
    let diagnostics = refused(
        "schema = 1\n[[rule]]\nid = \"no-secrets\"\ndelegate = { task = \"secrets\" }\nlocked = true\n",
        "schema = 1\n[[waiver]]\nrule = \"no-secrets\"\nreason = \"x\"\nexpires = \"2027-01-01\"\nowner = \"@o\"\n",
    )?;
    let first = diagnostics.first().ok_or("none")?;
    assert_eq!(first.code, "CBK-0121");
    assert!(first.what.contains("`no-secrets`"), "{}", first.what);
    Ok(())
}

#[test]
fn an_unlocked_rule_can_be_waived() -> Test {
    let result = merged(
        "schema = 1\n[[rule]]\nid = \"r\"\nexpr = \"1\"\n",
        "schema = 1\n[[waiver]]\nrule = \"r\"\nreason = \"x\"\nexpires = \"2027-01-01\"\nowner = \"@o\"\n",
    )?;
    assert_eq!(result.waiver.len(), 1);
    Ok(())
}

#[test]
fn a_locked_scalar_cannot_change() -> Test {
    let diagnostics = refused(
        "schema = 1\nlocked = [\"env.mode\"]\n[env]\nmode = \"strict\"\n",
        "schema = 1\n[env]\nmode = \"loose\"\n",
    )?;
    let first = diagnostics.first().ok_or("none")?;
    assert_eq!(first.code, "CBK-0120");
    assert!(first.what.contains("`env.mode`"), "{}", first.what);
    Ok(())
}

#[test]
fn a_locked_scalar_may_be_restated_unchanged() -> Test {
    let result = merged(
        "schema = 1\nlocked = [\"env.mode\"]\n[env]\nmode = \"strict\"\n",
        "schema = 1\n[env]\nmode = \"strict\"\n",
    )?;
    assert_eq!(result.locked, ["env.mode"]);
    Ok(())
}

#[test]
fn a_locked_array_refuses_removal() -> Test {
    let diagnostics = refused(
        "schema = 1\nlocked = [\"kinds.app.requires\"]\n[kinds.app]\nrequires = [\"README.md\"]\n",
        "schema = 1\n[kinds.app]\nrequires = [\"!README.md\"]\n",
    )?;
    assert_eq!(diagnostics.first().map(|d| d.code), Some("CBK-0120"));
    Ok(())
}

#[test]
fn unrelated_keys_may_change_when_others_are_locked() -> Test {
    let result = merged(
        "schema = 1\nlocked = [\"env.mode\"]\n[env]\nmode = \"strict\"\npass = [\"A\"]\n",
        "schema = 1\n[env]\npass = [\"B\"]\n",
    )?;
    assert_eq!(result.env.ok_or("env")?.pass, ["A", "B"]);
    Ok(())
}
