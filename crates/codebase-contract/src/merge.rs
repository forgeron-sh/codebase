//! Inheritance and merge semantics of design/02 section 6 (DEC-0016), as pure functions over
//! contracts that are already parsed. `extends` is not resolved here: that needs I/O.
//!
//! | Value type | Merge |
//! | --- | --- |
//! | scalar | later wins, unless the earlier layer locked it |
//! | table | deep merge by key |
//! | `[[rule]]`, `[[deps.rule]]` | merged by `id`; the same id overrides (forbidden if locked) |
//! | `[workflows.<name>] steps` | merged by id (a string's id is its text): a table replaces the entry of its id whole, in place; a string already listed is a no-op; `"!x"` removes the string `x` (MIS-0050) |
//! | plain array | concatenated, deduplicated; `"!x"` removes `x` (forbidden if locked) |

use toml::{Table, Value};

use crate::diagnostic::{Diagnostic, codes};
use crate::schema::{Contract, Policy, PolicyTools};

/// The tables whose entries are merged by `id`.
const BY_ID: &[&[&str]] = &[&["rule"], &["deps", "rule"]];

fn to_table(contract: &Contract) -> Result<Table, Vec<Diagnostic>> {
    match Value::try_from(contract) {
        Ok(Value::Table(table)) => Ok(table),
        Ok(_) | Err(_) => Err(vec![internal(
            "the contract cannot be represented as a table",
        )]),
    }
}

fn internal(what: &str) -> Diagnostic {
    Diagnostic::new(
        codes::INVALID_TYPE,
        format!("cannot merge: {what}"),
        "this is a bug in codebase, not in the contract",
        "report it with the two contracts",
        None,
    )
}

/// Applies `overlay` (a later layer, or the repository) on top of `base`.
///
/// # Errors
///
/// A diagnostic for every locked key that `overlay` changes (`CBK-0120`) and every locked
/// rule that is waived (`CBK-0121`).
pub fn merge(base: &Contract, overlay: &Contract) -> Result<Contract, Vec<Diagnostic>> {
    let base_table = to_table(base)?;
    let overlay_table = to_table(overlay)?;
    let mut errors = locked_keys(base, &base_table, &overlay_table);
    errors.extend(locked_rules(base, overlay));
    errors.extend(locked_capabilities(base, &base_table, &overlay_table));
    let merged = merge_tables(&base_table, &overlay_table, &mut Vec::new());
    let mut result: Contract = Value::Table(merged)
        .try_into()
        .map_err(|_| vec![internal("the merged contract is not a contract")])?;
    // `allow_tofu` is a policy that only gets stricter: a later layer, or the repository,
    // cannot allow what an earlier one forbids, whether or not the key was locked.
    if base.explicit_allow_tofu() == Some(false) || overlay.explicit_allow_tofu() == Some(false) {
        result
            .policy
            .get_or_insert_with(Policy::default)
            .tools
            .get_or_insert_with(PolicyTools::default)
            .allow_tofu = Some(false);
    }
    errors.extend(locked_waivers(&result));
    if errors.is_empty() {
        Ok(result)
    } else {
        Err(errors)
    }
}

fn lookup<'t>(table: &'t Table, path: &str) -> Option<&'t Value> {
    let mut parts = path.split('.');
    let mut current = table.get(parts.next()?)?;
    for part in parts {
        current = current.as_table()?.get(part)?;
    }
    Some(current)
}

fn locked_error(what: String) -> Diagnostic {
    Diagnostic::new(
        codes::LOCKED,
        what,
        "a locked key is fixed by the layer that locks it (DEC-0016)",
        "remove it from this layer, or ask the owner of the earlier layer to unlock it",
        None,
    )
}

/// Keys listed in `locked` that the overlay states differently.
fn locked_keys(base: &Contract, base_table: &Table, overlay_table: &Table) -> Vec<Diagnostic> {
    base.locked
        .iter()
        .filter_map(|path| {
            let changed = lookup(overlay_table, path)
                .is_some_and(|value| lookup(base_table, path) != Some(value));
            changed.then(|| {
                locked_error(format!(
                    "`{path}` is locked by an earlier layer and cannot be changed"
                ))
            })
        })
        .collect()
}

/// Rules marked `locked` that the overlay redefines.
fn locked_rules(base: &Contract, overlay: &Contract) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    for rule in base.rule.iter().filter(|r| r.locked == Some(true)) {
        if overlay.rule.iter().any(|o| o.id == rule.id && o != rule) {
            errors.push(locked_error(format!(
                "rule `{}` is locked by an earlier layer and cannot be overridden",
                rule.id
            )));
        }
    }
    let base_deps = base
        .deps
        .as_ref()
        .map(|d| d.rule.as_slice())
        .unwrap_or_default();
    let overlay_deps = overlay
        .deps
        .as_ref()
        .map(|d| d.rule.as_slice())
        .unwrap_or_default();
    for rule in base_deps.iter().filter(|r| r.locked == Some(true)) {
        if overlay_deps.iter().any(|o| o.id == rule.id && o != rule) {
            errors.push(locked_error(format!(
                "dependency rule `{}` is locked by an earlier layer and cannot be overridden",
                rule.id
            )));
        }
    }
    errors
}

/// Capabilities marked `locked` that the overlay changes: a key it states that differs.
fn locked_capabilities(
    base: &Contract,
    base_table: &Table,
    overlay_table: &Table,
) -> Vec<Diagnostic> {
    base.capabilities
        .iter()
        .filter(|(_, choice)| choice.locked == Some(true))
        .filter_map(|(name, _)| {
            let path = format!("capabilities.{name}");
            let theirs = lookup(overlay_table, &path)?.as_table()?;
            let ours = lookup(base_table, &path)?.as_table()?;
            let changed = theirs
                .iter()
                .any(|(key, value)| ours.get(key) != Some(value));
            changed.then(|| {
                locked_error(format!(
                    "capability `{name}` is locked by an earlier layer and cannot be overridden"
                ))
            })
        })
        .collect()
}

/// A locked rule cannot be waived.
fn locked_waivers(merged: &Contract) -> Vec<Diagnostic> {
    let mut locked: Vec<&str> = merged
        .rule
        .iter()
        .filter(|r| r.locked == Some(true))
        .map(|r| r.id.as_str())
        .collect();
    if let Some(deps) = &merged.deps {
        locked.extend(
            deps.rule
                .iter()
                .filter(|r| r.locked == Some(true))
                .map(|r| r.id.as_str()),
        );
    }
    let waived_capabilities = merged
        .project
        .iter()
        .flat_map(|(project, over)| {
            over.capabilities
                .iter()
                .filter(|(name, choice)| {
                    choice.waive.is_some()
                        && merged
                            .capabilities
                            .get(*name)
                            .is_some_and(|c| c.locked == Some(true))
                })
                .map(move |(name, _)| (project, name))
        })
        .map(|(project, name)| {
            Diagnostic::new(
                codes::LOCKED_WAIVER,
                format!("capability `{name}` is locked and cannot be waived (project `{project}`)"),
                "a locked capability cannot be removed, waived or downgraded by a repository (DEC-0016, DEC-0017)",
                "remove the waiver, or ask the owner of the layer that locks the capability",
                None,
            )
        });
    merged
        .waiver
        .iter()
        .filter_map(|w| w.rule.as_deref())
        .filter(|rule| locked.contains(rule))
        .map(|rule| {
            Diagnostic::new(
                codes::LOCKED_WAIVER,
                format!("rule `{rule}` is locked and cannot be waived"),
                "a locked rule cannot be removed, waived or downgraded by a repository (DEC-0016, DEC-0017)",
                "remove the waiver, or ask the owner of the layer that locks the rule",
                None,
            )
        })
        .chain(waived_capabilities)
        .collect()
}

fn merge_tables(base: &Table, overlay: &Table, path: &mut Vec<String>) -> Table {
    let mut merged = base.clone();
    for (name, over) in overlay {
        path.push(name.clone());
        let value = match (merged.get(name), over) {
            (Some(Value::Table(b)), Value::Table(o)) => Value::Table(merge_tables(b, o, path)),
            (Some(Value::Array(b)), Value::Array(o)) => Value::Array(merge_arrays(b, o, path)),
            (Some(_) | None, _) => over.clone(),
        };
        path.pop();
        merged.insert(name.clone(), value);
    }
    merged
}

fn is_path(path: &[String], candidates: &[&[&str]]) -> bool {
    candidates
        .iter()
        .any(|c| c.len() == path.len() && c.iter().zip(path).all(|(a, b)| a == b))
}

fn id_of(value: &Value) -> Option<&str> {
    value.as_table()?.get("id")?.as_str()
}

/// The id of a step of a workflow: a string's text, a table's `id`.
fn step_id(value: &Value) -> Option<&str> {
    value.as_str().or_else(|| id_of(value))
}

fn is_steps(path: &[String]) -> bool {
    matches!(path, [workflows, _, steps] if workflows == "workflows" && steps == "steps")
}

fn merge_arrays(base: &[Value], overlay: &[Value], path: &[String]) -> Vec<Value> {
    if is_steps(path) {
        return merge_steps(base, overlay);
    }
    if is_path(path, BY_ID) {
        let mut merged = base.to_vec();
        for item in overlay {
            let existing =
                id_of(item).and_then(|id| merged.iter().position(|m| id_of(m) == Some(id)));
            match existing.and_then(|i| merged.get_mut(i)) {
                Some(slot) => *slot = item.clone(),
                None => merged.push(item.clone()),
            }
        }
        return merged;
    }
    let removals: Vec<&str> = overlay
        .iter()
        .filter_map(|v| v.as_str())
        .filter_map(|s| s.strip_prefix('!'))
        .collect();
    let mut merged: Vec<Value> = base
        .iter()
        .filter(|v| {
            v.as_str()
                .is_none_or(|s| !s.starts_with('!') && !removals.contains(&s))
        })
        .cloned()
        .collect();
    for item in overlay {
        if item.as_str().is_some_and(|s| s.starts_with('!')) {
            continue;
        }
        if !merged.contains(item) {
            merged.push(item.clone());
        }
    }
    merged
}

/// The steps of a workflow: `"!x"` entries of the overlay drop the strings `x` of the base (and
/// every `!` entry of the base); then each other entry of the overlay is placed by its id: a
/// table replaces the entry of the same id where it stands, a string whose id is listed is a
/// no-op, anything else is appended (MIS-0050, DEC-0057 9).
fn merge_steps(base: &[Value], overlay: &[Value]) -> Vec<Value> {
    let removals: Vec<&str> = overlay
        .iter()
        .filter_map(|v| v.as_str())
        .filter_map(|s| s.strip_prefix('!'))
        .collect();
    let mut merged: Vec<Value> = base
        .iter()
        .filter(|v| {
            v.as_str()
                .is_none_or(|s| !s.starts_with('!') && !removals.contains(&s))
        })
        .cloned()
        .collect();
    for item in overlay {
        if item.as_str().is_some_and(|s| s.starts_with('!')) {
            continue;
        }
        let existing =
            step_id(item).and_then(|id| merged.iter().position(|m| step_id(m) == Some(id)));
        match (existing.and_then(|i| merged.get_mut(i)), item.is_table()) {
            (Some(slot), true) => *slot = item.clone(),
            (Some(_), false) => {}
            (None, _) => merged.push(item.clone()),
        }
    }
    merged
}
