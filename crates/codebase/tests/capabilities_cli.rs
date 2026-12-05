//! MIS-0093 J3 and J4: layers carry capability and engine files, the contract chooses engines,
//! and `codebase capabilities [--project <id>] [--json]` prints, for each project, the
//! capabilities its kind requires and the engine each one resolves to (DEC-0071, DEC-0072).
//! Nothing is installed or run. The fixture layer is `tests/fixtures/capabilities/fixture-caps`
//! (two capabilities, `format` and `lint`; `fmt-a` and `fmt-b` provide `format`, `lint-a` provides
//! `lint`); the other layers of a test are written in its repository.

mod support;

use std::error::Error;
use std::fs;
use std::path::Path;

use serde_json::Value;
use support::{Scratch, Test, code, codebase, copy_dir, err, git, out, repo_root};

const TODAY: &str = "2027-01-10";

fn write(dir: &Path, path: &str, text: &str) -> Test {
    let file = dir.join(path);
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(file, text)?;
    Ok(())
}

/// A layer whose one fragment carries `fragment`, a piece of contract.
fn fragment_layer(name: &str, fragment: &str) -> Vec<(String, String)> {
    vec![
        (
            "layer.toml".to_owned(),
            format!("name = \"{name}\"\nversion = \"1.0.0\"\nschema = 1\n"),
        ),
        (
            "rules/choose/rule.toml".to_owned(),
            format!("schema = 1\n\n{fragment}"),
        ),
    ]
}

/// A git repository with three npm projects (`packages/a`, `b`, `c`), the layer `fixture-caps`
/// and the layers `extra` (by name), extending `extends` in that order; `codebase.lock` is made
/// by `codebase lock`. `contract` is the repository's own contract after `schema` and `extends`.
fn repository(
    extends: &[&str],
    extra: &[(&str, Vec<(String, String)>)],
    contract: &str,
) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("caps")?;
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
    for (name, files) in extra {
        for (path, text) in files {
            write(dir, &format!("layers/{name}/{path}"), text)?;
        }
    }
    let list: Vec<String> = extends
        .iter()
        .map(|n| format!("\"path:layers/{n}\""))
        .collect();
    write(
        dir,
        "codebase.toml",
        &format!("schema = 1\nextends = [{}]\n\n{contract}", list.join(", ")),
    )?;
    git(dir, &["init", "-q"])?;
    let locked = codebase(dir, &["lock"])?;
    assert_eq!(code(&locked), 0, "{}", err(&locked));
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", "fixture"])?;
    Ok(scratch)
}

fn capabilities(dir: &Path, args: &[&str]) -> Result<std::process::Output, Box<dyn Error>> {
    let mut all = vec!["capabilities", "--today", TODAY];
    all.extend_from_slice(args);
    codebase(dir, &all)
}

fn json_report(dir: &Path) -> Result<Value, Box<dyn Error>> {
    let output = capabilities(dir, &["--json"])?;
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    Ok(serde_json::from_str(&out(&output))?)
}

/// The line of `capability` of the project `id` in a JSON report.
fn line<'v>(report: &'v Value, id: &str, capability: &str) -> Result<&'v Value, Box<dyn Error>> {
    report["projects"]
        .as_array()
        .and_then(|projects| projects.iter().find(|p| p["project"] == id))
        .and_then(|p| p["capabilities"].as_array())
        .and_then(|lines| lines.iter().find(|l| l["capability"] == capability))
        .ok_or_else(|| format!("no line for {id} {capability} in {report}").into())
}

fn engine_of(line: &Value) -> (Option<&str>, Option<&str>) {
    (line["engine"].as_str(), line["decided_by"].as_str())
}

const KIND: &str =
    "[kinds.lib]\npaths = [\"packages/*\"]\nrequires_capabilities = [\"format\"]\n\n";

// ------------------------------------------------------------------ J3: layers and resolution

#[test]
fn the_project_decides_first() -> Test {
    let repo = repository(
        &["fixture-caps"],
        &[],
        &format!(
            "{KIND}[kinds.lib.capabilities.format]\nengine = \"fmt-a\"\n\n[capabilities.format]\nengine = \"fmt-a\"\n\n\
             [project.\"packages/a\".capabilities.format]\nengine = \"fmt-b\"\n"
        ),
    )?;
    let report = json_report(&repo.0)?;
    assert_eq!(
        engine_of(line(&report, "packages/a", "format")?),
        (Some("fmt-b"), Some("project"))
    );
    assert_eq!(
        engine_of(line(&report, "packages/b", "format")?),
        (Some("fmt-a"), Some("kind"))
    );
    Ok(())
}

#[test]
fn the_kind_decides_before_the_repository() -> Test {
    let repo = repository(
        &["fixture-caps"],
        &[],
        &format!(
            "{KIND}[kinds.lib.capabilities.format]\nengine = \"fmt-b\"\n\n[capabilities.format]\nengine = \"fmt-a\"\n"
        ),
    )?;
    let report = json_report(&repo.0)?;
    assert_eq!(
        engine_of(line(&report, "packages/a", "format")?),
        (Some("fmt-b"), Some("kind"))
    );
    Ok(())
}

#[test]
fn the_repository_decides_before_the_layers() -> Test {
    let pick = fragment_layer("pick-a", "[capabilities.format]\nengine = \"fmt-a\"\n");
    let repo = repository(
        &["fixture-caps", "pick-a"],
        &[("pick-a", pick)],
        &format!("{KIND}[capabilities.format]\nengine = \"fmt-b\"\n"),
    )?;
    let report = json_report(&repo.0)?;
    assert_eq!(
        engine_of(line(&report, "packages/a", "format")?),
        (Some("fmt-b"), Some("repository"))
    );
    Ok(())
}

#[test]
fn the_last_layer_of_extends_decides_among_the_layers() -> Test {
    let a = fragment_layer("pick-a", "[capabilities.format]\nengine = \"fmt-a\"\n");
    let b = fragment_layer("pick-b", "[capabilities.format]\nengine = \"fmt-b\"\n");
    let both = [("pick-a", a), ("pick-b", b)];
    let repo = repository(&["fixture-caps", "pick-a", "pick-b"], &both, KIND)?;
    let report = json_report(&repo.0)?;
    let found = line(&report, "packages/a", "format")?;
    assert_eq!(engine_of(found), (Some("fmt-b"), Some("layer")));
    assert_eq!(found["layer"], "path:layers/pick-b");
    // Swapped, the other one decides: the order of `extends` is the order of precedence.
    let a = fragment_layer("pick-a", "[capabilities.format]\nengine = \"fmt-a\"\n");
    let b = fragment_layer("pick-b", "[capabilities.format]\nengine = \"fmt-b\"\n");
    let swapped = [("pick-a", a), ("pick-b", b)];
    let repo = repository(&["fixture-caps", "pick-b", "pick-a"], &swapped, KIND)?;
    let report = json_report(&repo.0)?;
    let found = line(&report, "packages/a", "format")?;
    assert_eq!(engine_of(found), (Some("fmt-a"), Some("layer")));
    assert_eq!(found["layer"], "path:layers/pick-a");
    Ok(())
}

#[test]
fn the_recommended_engine_decides_last() -> Test {
    let repo = repository(&["fixture-caps"], &[], KIND)?;
    let report = json_report(&repo.0)?;
    assert_eq!(
        engine_of(line(&report, "packages/a", "format")?),
        (Some("fmt-a"), Some("recommended"))
    );
    Ok(())
}

#[test]
fn engine_recommended_resolves_to_the_recommended_engine() -> Test {
    let repo = repository(
        &["fixture-caps"],
        &[],
        &format!("{KIND}[capabilities.format]\nengine = \"recommended\"\n"),
    )?;
    let report = json_report(&repo.0)?;
    let found = line(&report, "packages/a", "format")?;
    assert_eq!(engine_of(found), (Some("fmt-a"), Some("repository")));
    assert_eq!(found["status"], "ok");
    // `lint` recommends nothing: `recommended` gives no engine.
    let repo = repository(
        &["fixture-caps"],
        &[],
        "[kinds.lib]\npaths = [\"packages/*\"]\nrequires_capabilities = [\"lint\"]\n\n[capabilities.lint]\nengine = \"recommended\"\n",
    )?;
    let report = json_report(&repo.0)?;
    assert_eq!(line(&report, "packages/a", "lint")?["status"], "no-engine");
    Ok(())
}

#[test]
fn a_locked_capability_of_a_layer_cannot_be_overridden() -> Test {
    let locked = fragment_layer(
        "lock-a",
        "[capabilities.format]\nengine = \"fmt-a\"\nlocked = true\n",
    );
    let repo = repository(
        &["fixture-caps", "lock-a"],
        &[("lock-a", locked)],
        &format!("{KIND}[capabilities.format]\nengine = \"fmt-b\"\n"),
    )?;
    // The lock is written by `codebase lock`, which does not merge; the merge fails on first use.
    let output = capabilities(&repo.0, &[])?;
    assert_eq!(code(&output), 2, "{}", err(&output));
    assert!(err(&output).contains("CBK-0120"), "{}", err(&output));
    assert!(
        err(&output).contains("capability `format` is locked"),
        "{}",
        err(&output)
    );
    // The same repository without the override is fine, and the locked engine decides.
    let locked = fragment_layer(
        "lock-a",
        "[capabilities.format]\nengine = \"fmt-a\"\nlocked = true\n",
    );
    let repo = repository(&["fixture-caps", "lock-a"], &[("lock-a", locked)], KIND)?;
    assert_eq!(
        engine_of(line(&json_report(&repo.0)?, "packages/a", "format")?),
        (Some("fmt-a"), Some("layer"))
    );
    Ok(())
}

#[test]
fn a_capability_that_no_layer_defines_is_a_contract_error_for_every_command() -> Test {
    let repo = repository(
        &["fixture-caps"],
        &[],
        "[kinds.lib]\npaths = [\"packages/*\"]\nrequires_capabilities = [\"formt\"]\n",
    )?;
    for args in [vec!["capabilities"], vec!["check"], vec!["plan", "check"]] {
        let output = codebase(&repo.0, &args)?;
        assert_eq!(code(&output), 2, "{args:?}: {}", err(&output));
        let text = err(&output);
        assert!(text.contains("CBK-0650"), "{args:?}: {text}");
        assert!(text.contains("did you mean `format`"), "{args:?}: {text}");
        assert!(
            text.contains("codebase.toml:6"),
            "the line of the name: {text}"
        );
    }
    Ok(())
}

#[test]
fn a_capability_named_with_no_layer_at_all_is_an_error_too() -> Test {
    let repo = repository(&[], &[], "[capabilities.lint]\nengine = \"lint-a\"\n")?;
    let output = codebase(&repo.0, &["check"])?;
    assert_eq!(code(&output), 2, "{}", err(&output));
    assert!(err(&output).contains("CBK-0650"), "{}", err(&output));
    Ok(())
}

#[test]
fn a_bad_capability_or_engine_file_in_a_layer_is_a_contract_error() -> Test {
    let mut broken = fragment_layer("broken", "");
    broken.push((
        "engines/fmt-c.toml".to_owned(),
        "schema = 1\nengine = \"fmt-c\"\nprovides = [\"format\"]\ntool = \"fmt-c\"\n\n[format.check]\nrun = \"fmt-c {file}\"\n".to_owned(),
    ));
    let repo = repository(&["fixture-caps", "broken"], &[("broken", broken)], KIND)?;
    let output = capabilities(&repo.0, &[])?;
    assert_eq!(code(&output), 2, "{}", err(&output));
    let text = err(&output);
    assert!(text.contains("CBK-0651"), "{text}");
    assert!(
        text.contains("engines/fmt-c.toml"),
        "names the file: {text}"
    );
    // An engine that provides a capability no layer defines.
    let mut stray = fragment_layer("stray", "");
    stray.push((
        "engines/spell-a.toml".to_owned(),
        "schema = 1\nengine = \"spell-a\"\nprovides = [\"spelling\"]\ntool = \"spell-a\"\n\n[spelling.check]\nrun = \"spell-a {files}\"\n".to_owned(),
    ));
    let repo = repository(&["fixture-caps", "stray"], &[("stray", stray)], KIND)?;
    let output = capabilities(&repo.0, &[])?;
    assert_eq!(code(&output), 2);
    assert!(err(&output).contains("CBK-0650"), "{}", err(&output));
    // A file whose name is not the name of the capability.
    let mut renamed = fragment_layer("renamed", "");
    renamed.push((
        "capabilities/style.toml".to_owned(),
        "schema = 1\nname = \"format2\"\nscope = \"files\"\nmodes = [\"check\"]\nresult = \"verdict\"\n".to_owned(),
    ));
    let repo = repository(&["fixture-caps", "renamed"], &[("renamed", renamed)], KIND)?;
    let output = capabilities(&repo.0, &[])?;
    assert_eq!(code(&output), 2);
    assert!(err(&output).contains("CBK-0655"), "{}", err(&output));
    Ok(())
}

#[test]
fn a_later_layer_replaces_a_capability_or_an_engine_of_the_same_name() -> Test {
    let mut over = fragment_layer("over", "");
    over.push((
        "capabilities/format.toml".to_owned(),
        "schema = 1\nname = \"format\"\nscope = \"files\"\nmodes = [\"check\", \"fix\"]\nresult = \"verdict\"\nrecommended_engine = \"fmt-b\"\n".to_owned(),
    ));
    over.push((
        "engines/fmt-b.toml".to_owned(),
        "schema = 1\nengine = \"fmt-b\"\nprovides = [\"format\"]\ntool = \"fmt-b\"\n\n[format.check]\nrun = \"fmt-b {files}\"\n".to_owned(),
    ));
    let repo = repository(&["fixture-caps", "over"], &[("over", over)], KIND)?;
    let report = json_report(&repo.0)?;
    assert_eq!(
        engine_of(line(&report, "packages/a", "format")?),
        (Some("fmt-b"), Some("recommended"))
    );
    Ok(())
}

#[test]
fn the_contract_is_read_only_here() -> Test {
    let repo = repository(&["fixture-caps"], &[], KIND)?;
    let before = support::tree(&repo.0)?;
    let output = capabilities(&repo.0, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(support::tree(&repo.0)?, before, "nothing is written");
    assert!(!repo.0.join(".codebase").exists());
    Ok(())
}

// ------------------------------------------------------------------ J4: `codebase capabilities`

/// Three projects with the four states: ok, no engine, waived and an engine that does not
/// provide the capability.
const THREE: &str = "[kinds.fmt]\npaths = [\"packages/a\"]\nrequires_capabilities = [\"format\"]\n\n\
    [kinds.lintonly]\npaths = [\"packages/b\"]\nrequires_capabilities = [\"lint\"]\n\n\
    [kinds.both]\npaths = [\"packages/c\"]\nrequires_capabilities = [\"format\", \"lint\"]\n\n\
    [project.\"packages/c\".capabilities]\n\
    format = { waive = \"generated tree\", expires = \"2027-02-01\", owner = \"@elydelva\" }\n\
    lint = { engine = \"fmt-b\" }\n";

fn expected(file: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        repo_root().join("tests/expect/capabilities").join(file),
    )?)
}

fn schema() -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        repo_root().join("schema/codebase-capabilities-1.json"),
    )?)?)
}

#[test]
fn the_table_has_one_line_per_required_capability_per_project() -> Test {
    let repo = repository(&["fixture-caps"], &[], THREE)?;
    let output = capabilities(&repo.0, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(out(&output), expected("table.txt")?);
    Ok(())
}

#[test]
fn the_json_is_the_golden_one_and_validates_against_its_schema() -> Test {
    let repo = repository(&["fixture-caps"], &[], THREE)?;
    let output = capabilities(&repo.0, &["--json"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(out(&output), expected("report.json")?);
    let validator = jsonschema::validator_for(&schema()?)?;
    let value: Value = serde_json::from_str(&out(&output))?;
    assert!(validator.is_valid(&value), "{value}");
    // The validator is not vacuous.
    let mut wrong = value.clone();
    wrong["projects"][0]["capabilities"][0]["status"] = Value::from("fine");
    assert!(!validator.is_valid(&wrong));
    Ok(())
}

#[test]
fn the_committed_report_schema_is_the_generated_one() -> Test {
    let committed = fs::read_to_string(repo_root().join("schema/codebase-capabilities-1.json"))?
        .replace("\r\n", "\n");
    assert_eq!(committed, codebase_contract::capabilities_json_schema());
    Ok(())
}

#[test]
fn project_keeps_one_project() -> Test {
    let repo = repository(&["fixture-caps"], &[], THREE)?;
    let output = capabilities(&repo.0, &["--project", "packages/c"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let table = expected("table.txt")?;
    let wanted: String = table
        .lines()
        .filter(|l| l.starts_with("packages/c"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(out(&output), wanted);
    let output = capabilities(&repo.0, &["--project", "packages/c", "--json"])?;
    let value: Value = serde_json::from_str(&out(&output))?;
    assert_eq!(value["projects"].as_array().map(Vec::len), Some(1));
    let output = capabilities(&repo.0, &["--project", "packages/zzz"])?;
    assert_eq!(code(&output), 1);
    assert!(
        err(&output).contains("no project `packages/zzz`"),
        "{}",
        err(&output)
    );
    assert!(err(&output).contains("packages/a"), "{}", err(&output));
    Ok(())
}

#[test]
fn an_expired_waiver_excuses_nothing_and_is_shown() -> Test {
    let repo = repository(&["fixture-caps"], &[], THREE)?;
    let output = codebase(&repo.0, &["capabilities", "--today", "2027-03-01"])?;
    // An expired waiver is a finding of `check`, not a problem of the contract.
    assert_eq!(code(&output), 0, "{}", err(&output));
    let text = out(&output);
    assert!(
        text.contains("fmt-a  recommended  ok (waiver expired 2027-02-01)"),
        "{text}"
    );
    assert!(!text.contains("waived until"), "{text}");
    Ok(())
}

#[test]
fn an_invalid_contract_exits_2() -> Test {
    let repo = repository(&["fixture-caps"], &[], "")?;
    for (more, code_text) in [
        ("[capabilities.format]\nengin = \"fmt-a\"\n", "CBK-0102"),
        (
            "[capabilities.format]\nengine = [\"fmt-a\", \"fmt-b\"]\n",
            "CBK-0654",
        ),
    ] {
        write(
            &repo.0,
            "codebase.toml",
            &format!("schema = 1\nextends = [\"path:layers/fixture-caps\"]\n\n{more}"),
        )?;
        let output = capabilities(&repo.0, &["--json"])?;
        assert_eq!(code(&output), 2, "{}", err(&output));
        assert!(err(&output).contains(code_text), "{}", err(&output));
        assert_eq!(out(&output), "", "nothing on standard output");
    }
    Ok(())
}

#[test]
fn no_requirement_is_said_in_a_line_and_an_empty_list_in_json() -> Test {
    let repo = repository(&["fixture-caps"], &[], "")?;
    let output = capabilities(&repo.0, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert!(
        out(&output).contains("no project requires a capability"),
        "{}",
        out(&output)
    );
    let output = capabilities(&repo.0, &["--json"])?;
    let value: Value = serde_json::from_str(&out(&output))?;
    assert_eq!(value["schema"], "codebase-capabilities/1");
    Ok(())
}

#[test]
fn this_repository_is_strict_clean_and_requires_format_of_libraries_and_binaries() -> Test {
    // MIS-0098 changes this check: until then the repository required nothing; now `format`
    // is required of `kind:library` and `kind:binary`, and the rust layer says `rustfmt`.
    let output = codebase(&repo_root(), &["check", "--strict"])?;
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    let output = codebase(&repo_root(), &["capabilities", "--json"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let value: Value = serde_json::from_str(&out(&output))?;
    let projects = value["projects"].as_array().ok_or("projects")?;
    let mut seen = 0;
    for project in projects {
        let kind = project["kind"].as_str().unwrap_or_default();
        let lines = project["capabilities"].as_array().ok_or("capabilities")?;
        if kind == "library" || kind == "binary" {
            let line = lines
                .iter()
                .find(|l| l["capability"] == "format")
                .ok_or_else(|| format!("{} has no format line", project["project"]))?;
            assert_eq!(line["engine"], "rustfmt", "{line}");
            assert_eq!(line["status"], "ok", "{line}");
            seen += 1;
        } else {
            assert!(lines.is_empty(), "{project}");
        }
    }
    assert!(seen > 10, "the libraries and the binaries: {seen}");
    Ok(())
}

// ------------------------------------------------------------------ MIS-0099 K1: selectors

/// A layer that redefines `format` for the projects its `selectors` select (a later layer's file
/// replaces the earlier one of the same name).
fn selecting_layer(selectors: &str) -> Vec<(String, String)> {
    vec![
        (
            "layer.toml".to_owned(),
            "name = \"sel\"\nversion = \"1.0.0\"\nschema = 1\n".to_owned(),
        ),
        (
            "capabilities/format.toml".to_owned(),
            format!(
                "schema = 1\nname = \"format\"\nscope = \"files\"\nmodes = [\"check\", \"fix\"]\n{selectors}result = \"diagnostics+edits\"\nrecommended_engine = \"fmt-a\"\n"
            ),
        ),
    ]
}

const TWO_KINDS: &str = "[kinds.app]\npaths = [\"packages/a\"]\nrequires_capabilities = [\"format\"]\n\n\
                         [kinds.lib]\npaths = [\"packages/b\", \"packages/c\"]\nrequires_capabilities = [\"format\"]\n";

fn projects_with_format(report: &Value) -> Vec<String> {
    report["projects"]
        .as_array()
        .map(|projects| {
            projects
                .iter()
                .filter(|p| {
                    p["capabilities"]
                        .as_array()
                        .is_some_and(|lines| lines.iter().any(|l| l["capability"] == "format"))
                })
                .filter_map(|p| p["project"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_capability_is_required_only_of_the_projects_its_selectors_select() -> Test {
    let repo = repository(
        &["fixture-caps", "sel"],
        &[("sel", selecting_layer("selectors = [\"kind:app\"]\n"))],
        TWO_KINDS,
    )?;
    let report = json_report(&repo.0)?;
    assert_eq!(projects_with_format(&report), ["packages/a"]);
    let text = out(&capabilities(&repo.0, &[])?);
    assert!(text.contains("packages/a"), "{text}");
    assert!(!text.contains("packages/b"), "{text}");
    Ok(())
}

#[test]
fn a_star_or_no_selector_selects_every_project() -> Test {
    for selectors in ["selectors = [\"*\"]\n", ""] {
        let repo = repository(
            &["fixture-caps", "sel"],
            &[("sel", selecting_layer(selectors))],
            TWO_KINDS,
        )?;
        let report = json_report(&repo.0)?;
        assert_eq!(
            projects_with_format(&report),
            ["packages/a", "packages/b", "packages/c"],
            "selectors: {selectors:?}"
        );
    }
    Ok(())
}

#[test]
fn several_selectors_are_alternatives() -> Test {
    let repo = repository(
        &["fixture-caps", "sel"],
        &[(
            "sel",
            selecting_layer("selectors = [\"kind:app\", \"path:packages/c\"]\n"),
        )],
        TWO_KINDS,
    )?;
    let report = json_report(&repo.0)?;
    assert_eq!(projects_with_format(&report), ["packages/a", "packages/c"]);
    Ok(())
}
