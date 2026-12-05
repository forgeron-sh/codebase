//! MIS-0099 K3: `codebase check` reports a project whose kind requires a capability that no
//! engine provides (DEC-0071, `docs/capabilities.md`). The fixture layer is
//! `tests/fixtures/capabilities/fixture-caps`: `format` recommends `fmt-a`, `lint` recommends
//! nothing, and `lint-a` provides `lint`.

mod support;

use std::error::Error;
use std::fs;
use std::path::Path;

use serde_json::Value;
use support::{Scratch, Test, code, codebase, copy_dir, err, git, out, repo_root};

const BEFORE: &str = "2027-01-10";

fn write(dir: &Path, path: &str, text: &str) -> Test {
    let file = dir.join(path);
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(file, text)?;
    Ok(())
}

/// Three npm projects of the kind `lib`, which requires `lint` (and `format` when `format`).
fn repository(contract: &str) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("capmiss")?;
    let dir = &scratch.0;
    write(
        dir,
        "package.json",
        "{ \"name\": \"caps\", \"private\": true, \"workspaces\": [\"packages/*\"] }\n",
    )?;
    for name in ["a", "b", "c"] {
        write(
            dir,
            &format!("packages/{name}/package.json"),
            &format!("{{ \"name\": \"@caps/{name}\", \"version\": \"1.0.0\" }}\n"),
        )?;
    }
    copy_dir(
        &repo_root().join("tests/fixtures/capabilities/fixture-caps"),
        &dir.join("layers/fixture-caps"),
    )?;
    write(
        dir,
        "codebase.toml",
        &format!(
            "schema = 1\nextends = [\"path:layers/fixture-caps\"]\n\n\
             [kinds.lib]\npaths = [\"packages/*\"]\nrequires_capabilities = [\"lint\"]\n\n{contract}"
        ),
    )?;
    git(dir, &["init", "-q"])?;
    let locked = codebase(dir, &["lock"])?;
    assert_eq!(code(&locked), 0, "{}", err(&locked));
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", "fixture"])?;
    Ok(scratch)
}

fn check(dir: &Path, today: &str, args: &[&str]) -> Result<std::process::Output, Box<dyn Error>> {
    let mut all = vec!["check", "--today", today, "--format", "json"];
    all.extend_from_slice(args);
    codebase(dir, &all)
}

fn findings(output: &std::process::Output) -> Result<Vec<Value>, Box<dyn Error>> {
    let value: Value = serde_json::from_str(&out(output))?;
    Ok(value
        .get("findings")
        .and_then(Value::as_array)
        .map(|all| {
            all.iter()
                .filter(|f| f["rule"] == "capability-missing")
                .cloned()
                .collect()
        })
        .unwrap_or_default())
}

#[test]
fn a_required_capability_with_no_engine_warns_then_fails() -> Test {
    let repo = repository("")?;
    let output = check(&repo.0, BEFORE, &[])?;
    assert_eq!(
        code(&output),
        0,
        "a warning: {}\n{}",
        out(&output),
        err(&output)
    );
    let found = findings(&output)?;
    let mut projects: Vec<&str> = found.iter().filter_map(|f| f["project"].as_str()).collect();
    projects.sort_unstable();
    assert_eq!(projects, ["packages/a", "packages/b", "packages/c"]);
    assert!(
        found
            .iter()
            .all(|f| f["code"] == "CBK-0326" && f["severity"] == "warning")
    );
    let strict = check(&repo.0, BEFORE, &["--strict"])?;
    assert_eq!(code(&strict), 1, "{}", out(&strict));
    let from = check(&repo.0, "2027-03-01", &[])?;
    assert_eq!(code(&from), 1, "an error from 2027-03-01: {}", out(&from));
    assert!(findings(&from)?.iter().all(|f| f["severity"] == "error"));
    Ok(())
}

#[test]
fn an_engine_at_any_level_a_recommendation_or_a_waiver_satisfies_it() -> Test {
    for (name, contract) in [
        (
            "the repository",
            "[capabilities.lint]\nengine = \"lint-a\"\n",
        ),
        (
            "the kind",
            "[kinds.lib.capabilities.lint]\nengine = \"lint-a\"\n",
        ),
        (
            "waivers",
            "[project.\"packages/a\".capabilities]\nlint = { waive = \"generated\", expires = \"2027-02-01\", owner = \"@bob\" }\n\
             [project.\"packages/b\".capabilities]\nlint = { waive = \"generated\", expires = \"2027-02-01\", owner = \"@bob\" }\n\
             [project.\"packages/c\".capabilities]\nlint = { waive = \"generated\", expires = \"2027-02-01\", owner = \"@bob\" }\n",
        ),
    ] {
        let repo = repository(contract)?;
        let output = check(&repo.0, BEFORE, &["--strict"])?;
        assert_eq!(
            code(&output),
            0,
            "{name}: {}\n{}",
            out(&output),
            err(&output)
        );
        assert!(findings(&output)?.is_empty(), "{name}");
    }
    // `format` recommends `fmt-a`, so `engine = "recommended"` is enough for it.
    let repo = repository("[capabilities.lint]\nengine = \"lint-a\"\n")?;
    write(
        &repo.0,
        "codebase.toml",
        &fs::read_to_string(repo.0.join("codebase.toml"))?
            .replace("[\"lint\"]", "[\"lint\", \"format\"]"),
    )?;
    let output = check(&repo.0, BEFORE, &["--strict"])?;
    assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
    Ok(())
}

#[test]
fn an_engine_that_does_not_provide_it_is_a_finding_naming_it() -> Test {
    let repo = repository("[capabilities.lint]\nengine = \"fmt-a\"\n")?;
    let output = check(&repo.0, BEFORE, &[])?;
    let found = findings(&output)?;
    assert_eq!(found.len(), 3, "{}", out(&output));
    let message = found[0]["message"].as_str().ok_or("message")?;
    assert!(message.contains("`fmt-a` does not provide it"), "{message}");
    Ok(())
}

#[test]
fn an_expired_waiver_excuses_nothing() -> Test {
    let repo = repository(
        "[project.\"packages/a\".capabilities]\nlint = { waive = \"generated\", expires = \"2027-02-01\", owner = \"@bob\" }\n",
    )?;
    let output = check(&repo.0, "2027-02-02", &[])?;
    let found: Vec<_> = findings(&output)?
        .into_iter()
        .filter(|f| f["project"] == "packages/a")
        .collect();
    assert_eq!(found.len(), 1, "{}", out(&output));
    assert!(
        found[0]["message"]
            .as_str()
            .is_some_and(|m| m.contains("its waiver ended on 2027-02-01")),
        "{}",
        found[0]
    );
    Ok(())
}

#[test]
fn the_finding_is_in_sarif_and_the_text_output() -> Test {
    let repo = repository("")?;
    let output = codebase(&repo.0, &["check", "--today", BEFORE, "--format", "sarif"])?;
    assert!(out(&output).contains("CBK-0326"), "{}", out(&output));
    assert!(
        out(&output).contains("capability-missing"),
        "{}",
        out(&output)
    );
    let output = codebase(&repo.0, &["check", "--today", BEFORE])?;
    assert!(out(&output).contains("CBK-0326"), "{}", out(&output));
    Ok(())
}

#[test]
fn staged_checks_only_the_projects_of_the_staged_files() -> Test {
    let repo = repository("")?;
    write(&repo.0, "packages/a/index.js", "x\n")?;
    git(&repo.0, &["add", "packages/a/index.js"])?;
    let output = check(&repo.0, BEFORE, &["--staged"])?;
    let found = findings(&output)?;
    assert_eq!(found.len(), 1, "{}", out(&output));
    assert_eq!(found[0]["project"], "packages/a");
    Ok(())
}

#[test]
fn an_invalid_contract_is_still_exit_2_and_a_repository_with_no_requirement_is_clean() -> Test {
    let repo = repository("")?;
    let mut text = fs::read_to_string(repo.0.join("codebase.toml"))?;
    text.push_str("\n[capabilities.lint]\nengin = \"lint-a\"\n");
    write(&repo.0, "codebase.toml", &text)?;
    let output = check(&repo.0, BEFORE, &[])?;
    assert_eq!(code(&output), 2, "{}", err(&output));
    let clean = repository("")?;
    write(
        &clean.0,
        "codebase.toml",
        &fs::read_to_string(clean.0.join("codebase.toml"))?
            .replace("requires_capabilities = [\"lint\"]\n", ""),
    )?;
    let output = check(&clean.0, BEFORE, &["--strict"])?;
    assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
    assert!(findings(&output)?.is_empty());
    Ok(())
}

#[test]
fn status_counts_the_finding() -> Test {
    let repo = repository("")?;
    let output = codebase(&repo.0, &["status", "--json", "--today", BEFORE])?;
    assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
    assert!(
        out(&output).contains("capability-missing"),
        "{}",
        out(&output)
    );
    Ok(())
}
