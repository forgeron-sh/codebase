//! MIS-0093 J1 and J2: capability files and engine files of a layer, the `[capabilities.*]`
//! tables of the contract, `requires_capabilities` and the waivers of a capability (DEC-0071,
//! DEC-0072, DEC-0017). Nothing is run: the command templates are text.

use std::collections::BTreeMap;
use std::error::Error;

use codebase_contract::{
    CapabilityFile, Diagnostic, EngineFile, FilesMode, Mode, ResultKind, Scope, Speed,
    check_engine, codes, parse_capability, parse_engine,
};

type Test = Result<(), Box<dyn Error>>;

const FORMAT: &str = r#"schema = 1
name = "format"
description = "Source files are formatted in one style."
scope = "files"
modes = ["check", "fix"]
selectors = ["lang:*"]
speed = "fast"
result = "diagnostics+edits"
recommended_engine = "fmt-a"
"#;

const ENGINE: &str = r#"schema = 1
engine = "fmt-a"
provides = ["format"]
tool = "fmt-a"
selects = ["**/*.rs"]
speed = "fast"
certified = { min = "1.0.0", max = "1.9.9" }

[format.check]
run = "fmt-a --check {files}"
files = "staged-or-project"
parse = "unified-diff"

[format.fix]
run = "fmt-a --config {config} {files}"

[config]
render = "fmt-a-toml"
"#;

fn capability(text: &str) -> Result<CapabilityFile, Box<dyn Error>> {
    parse_capability(text).map_err(|d| format!("{d:#?}").into())
}

fn engine(text: &str) -> Result<EngineFile, Box<dyn Error>> {
    parse_engine(text).map_err(|d| format!("{d:#?}").into())
}

fn capability_problems(text: &str) -> Vec<Diagnostic> {
    parse_capability(text).err().unwrap_or_default()
}

fn engine_problems(text: &str) -> Vec<Diagnostic> {
    parse_engine(text).err().unwrap_or_default()
}

fn one(problems: &[Diagnostic]) -> Result<&Diagnostic, Box<dyn Error>> {
    match problems {
        [only] => Ok(only),
        other => Err(format!("expected one problem, found {other:#?}").into()),
    }
}

fn known() -> Result<BTreeMap<String, CapabilityFile>, Box<dyn Error>> {
    let mut known = BTreeMap::new();
    known.insert("format".to_owned(), capability(FORMAT)?);
    let check_only = FORMAT
        .replace("name = \"format\"", "name = \"lint\"")
        .replace("modes = [\"check\", \"fix\"]", "modes = [\"check\"]");
    known.insert("lint".to_owned(), capability(&check_only)?);
    Ok(known)
}

#[test]
fn a_capability_file_parses() -> Test {
    let file = capability(FORMAT)?;
    assert_eq!(file.name, "format");
    assert_eq!(file.scope, Scope::Files);
    assert_eq!(file.modes, vec![Mode::Check, Mode::Fix]);
    assert_eq!(file.speed, Some(Speed::Fast));
    assert_eq!(file.result, ResultKind::DiagnosticsEdits);
    assert_eq!(file.selectors, vec!["lang:*".to_owned()]);
    assert_eq!(file.recommended_engine.as_deref(), Some("fmt-a"));
    Ok(())
}

#[test]
fn a_capability_file_states_only_what_it_needs() -> Test {
    let file = capability(
        "schema = 1\nname = \"audit\"\nscope = \"project\"\nmodes = [\"check\"]\nresult = \"verdict\"\n",
    )?;
    assert_eq!(file.speed, None);
    assert!(file.selectors.is_empty());
    Ok(())
}

#[test]
fn an_unknown_key_of_a_capability_file_is_an_error_with_a_suggestion() -> Test {
    let problems = capability_problems(&FORMAT.replace("speed =", "speeed ="));
    let problem = one(&problems)?;
    assert_eq!(problem.code, codes::UNKNOWN_KEY);
    assert!(problem.what.contains("`speeed`"), "{}", problem.what);
    assert!(
        problem.what.contains("did you mean `speed`"),
        "{}",
        problem.what
    );
    assert_eq!(problem.location.map(|l| l.line), Some(7));
    Ok(())
}

#[test]
fn a_capability_value_outside_its_set_is_an_error() -> Test {
    for (from, to) in [
        ("scope = \"files\"", "scope = \"file\""),
        ("speed = \"fast\"", "speed = \"quick\""),
        ("result = \"diagnostics+edits\"", "result = \"edits\""),
        (
            "modes = [\"check\", \"fix\"]",
            "modes = [\"check\", \"run\"]",
        ),
    ] {
        let problems = capability_problems(&FORMAT.replace(from, to));
        let problem = one(&problems)?;
        assert_eq!(problem.code, codes::INVALID_VALUE, "{to}: {problem:?}");
    }
    Ok(())
}

#[test]
fn a_capability_without_modes_or_scope_is_refused() -> Test {
    let problems = capability_problems(&FORMAT.replace("scope = \"files\"\n", ""));
    assert_eq!(one(&problems)?.code, codes::INVALID_TYPE);
    let problems =
        capability_problems(&FORMAT.replace("modes = [\"check\", \"fix\"]", "modes = []"));
    let problem = one(&problems)?;
    assert_eq!(problem.code, codes::INVALID_VALUE);
    assert!(problem.what.contains("modes"), "{}", problem.what);
    Ok(())
}

#[test]
fn a_capability_name_and_selectors_have_a_shape() -> Test {
    let problems = capability_problems(&FORMAT.replace("name = \"format\"", "name = \"Format\""));
    assert_eq!(one(&problems)?.code, codes::INVALID_VALUE);
    let problems = capability_problems(&FORMAT.replace(
        "selectors = [\"lang:*\"]",
        "selectors = [\"language:rust\"]",
    ));
    let problem = one(&problems)?;
    assert_eq!(problem.code, codes::INVALID_VALUE);
    assert!(problem.what.contains("language:rust"), "{}", problem.what);
    Ok(())
}

#[test]
fn only_schema_one_is_read() {
    let problems = capability_problems(&FORMAT.replace("schema = 1", "schema = 2"));
    assert_eq!(
        problems.first().map(|d| d.code),
        Some(codes::UNSUPPORTED_SCHEMA)
    );
    let problems = capability_problems(&FORMAT.replace("schema = 1\n", ""));
    assert_eq!(
        problems.first().map(|d| d.code),
        Some(codes::MISSING_SCHEMA)
    );
}

#[test]
fn an_engine_file_parses() -> Test {
    let file = engine(ENGINE)?;
    assert_eq!(file.engine, "fmt-a");
    assert_eq!(file.provides, vec!["format".to_owned()]);
    assert_eq!(file.tool, "fmt-a");
    assert_eq!(file.speed, Some(Speed::Fast));
    let tables = file.tables.get("format").ok_or("no format tables")?;
    let check = tables.get(&Mode::Check).ok_or("no check table")?;
    assert_eq!(check.run, "fmt-a --check {files}");
    assert_eq!(check.files, Some(FilesMode::StagedOrProject));
    assert_eq!(check.parse.as_deref(), Some("unified-diff"));
    assert!(tables.contains_key(&Mode::Fix));
    assert_eq!(file.config.map(|c| c.render), Some("fmt-a-toml".to_owned()));
    let certified = file.certified.ok_or("no certified range")?;
    assert_eq!(
        (certified.min.as_str(), certified.max.as_str()),
        ("1.0.0", "1.9.9")
    );
    Ok(())
}

#[test]
fn an_unknown_key_of_an_engine_file_is_an_error_with_a_suggestion() -> Test {
    for (from, to, suggestion) in [
        ("tool = \"fmt-a\"", "tol = \"fmt-a\"", "tool"),
        (
            "provides = [\"format\"]",
            "provide = [\"format\"]",
            "provides",
        ),
    ] {
        let problems = engine_problems(&ENGINE.replace(from, to));
        let problem = problems
            .iter()
            .find(|d| d.code == codes::UNKNOWN_KEY)
            .ok_or_else(|| format!("no unknown key in {problems:#?}"))?;
        assert!(problem.what.contains(suggestion), "{}", problem.what);
        assert!(problem.location.is_some());
    }
    let problems =
        engine_problems(&ENGINE.replace("run = \"fmt-a --check {files}\"", "runn = \"fmt-a\""));
    assert!(
        problems.iter().any(|d| d.code == codes::UNKNOWN_KEY),
        "{problems:#?}"
    );
    Ok(())
}

#[test]
fn an_unknown_placeholder_is_an_error_at_its_line() -> Test {
    let problems = engine_problems(&ENGINE.replace("{files}\"\nfiles", "{file}\"\nfiles"));
    let problem = one(&problems)?;
    assert_eq!(problem.code, codes::ENGINE_PLACEHOLDER);
    assert!(problem.what.contains("{file}"), "{}", problem.what);
    assert!(
        problem.what.contains("{files}"),
        "suggests the closest: {}",
        problem.what
    );
    assert_eq!(problem.location.map(|l| l.line), Some(11));
    let problems =
        engine_problems(&ENGINE.replace("fmt-a --check {files}", "fmt-a --check {files"));
    assert_eq!(one(&problems)?.code, codes::ENGINE_PLACEHOLDER);
    Ok(())
}

#[test]
fn a_doubled_brace_is_a_literal_brace() -> Test {
    let text = ENGINE.replace(
        "fmt-a --check {files}",
        "fmt-a --template '{{x}}' {project}",
    );
    assert!(parse_engine(&text).is_ok());
    Ok(())
}

#[test]
fn an_unknown_parser_is_an_error_with_a_suggestion() -> Test {
    let problems = engine_problems(&ENGINE.replace("unified-diff", "unified-dif"));
    let problem = one(&problems)?;
    assert_eq!(problem.code, codes::ENGINE_PARSER);
    assert!(
        problem.what.contains("did you mean `unified-diff`"),
        "{}",
        problem.what
    );
    Ok(())
}

#[test]
fn a_parser_needs_its_options_and_refuses_the_others() -> Test {
    let regex = ENGINE.replace("unified-diff\"", "regex\"");
    let problems = engine_problems(&regex);
    let problem = one(&problems)?;
    assert_eq!(problem.code, codes::ENGINE_PARSER);
    assert!(problem.what.contains("pattern"), "{}", problem.what);
    let with = regex.replace(
        "parse = \"regex\"",
        "parse = \"regex\"\nparse_options = { pattern = \"^(.*):(\\\\d+): (.*)$\" }",
    );
    assert!(parse_engine(&with).is_ok(), "{:?}", parse_engine(&with));
    let extra = with.replace("{ pattern", "{ colour = \"red\", pattern");
    let problems = engine_problems(&extra);
    let problem = one(&problems)?;
    assert_eq!(problem.code, codes::ENGINE_PARSER);
    assert!(problem.what.contains("colour"), "{}", problem.what);
    Ok(())
}

#[test]
fn the_certified_range_is_exact_and_ordered() -> Test {
    let problems = engine_problems(&ENGINE.replace("min = \"1.0.0\"", "min = \"^1.0\""));
    assert_eq!(one(&problems)?.code, codes::NOT_EXACT_VERSION);
    let problems = engine_problems(&ENGINE.replace("min = \"1.0.0\"", "min = \"2.0.0\""));
    let problem = one(&problems)?;
    assert_eq!(problem.code, codes::INVALID_VALUE);
    assert!(problem.what.contains("min"), "{}", problem.what);
    Ok(())
}

#[test]
fn a_mode_table_needs_a_capability_the_engine_provides() -> Test {
    let stray = format!("{ENGINE}\n[lint.check]\nrun = \"fmt-a lint {{files}}\"\n");
    let problems = engine_problems(&stray);
    let problem = one(&problems)?;
    assert_eq!(problem.code, codes::ENGINE_MODE);
    assert!(problem.what.contains("lint"), "{}", problem.what);
    let typo = ENGINE.replace("[format.fix]", "[formt.fix]");
    let problems = engine_problems(&typo);
    assert!(
        problems
            .iter()
            .any(|d| d.code == codes::ENGINE_MODE && d.what.contains("did you mean `format`")),
        "{problems:#?}"
    );
    Ok(())
}

#[test]
fn a_provided_capability_has_a_command() -> Test {
    let bare = "schema = 1\nengine = \"fmt-a\"\nprovides = [\"format\"]\ntool = \"fmt-a\"\n";
    let problems = engine_problems(bare);
    let problem = one(&problems)?;
    assert_eq!(problem.code, codes::ENGINE_MODE);
    assert!(problem.what.contains("format"), "{}", problem.what);
    Ok(())
}

#[test]
fn a_provided_capability_that_no_layer_defines_is_an_error_with_a_suggestion() -> Test {
    let file = engine(
        &ENGINE
            .replace("provides = [\"format\"]", "provides = [\"formatt\"]")
            .replace("[format.", "[formatt."),
    )?;
    let problems = check_engine(ENGINE, &file, &known()?);
    let problem = one(&problems)?;
    assert_eq!(problem.code, codes::CAPABILITY_UNKNOWN);
    assert!(problem.what.contains("`formatt`"), "{}", problem.what);
    assert!(
        problem.what.contains("did you mean `format`"),
        "{}",
        problem.what
    );
    Ok(())
}

#[test]
fn a_mode_the_capability_does_not_allow_is_an_error() -> Test {
    let text = ENGINE
        .replace("provides = [\"format\"]", "provides = [\"lint\"]")
        .replace("[format.", "[lint.");
    let file = engine(&text)?;
    let problems = check_engine(&text, &file, &known()?);
    let problem = one(&problems)?;
    assert_eq!(problem.code, codes::ENGINE_MODE);
    assert!(problem.what.contains("fix"), "{}", problem.what);
    assert!(problem.what.contains("lint"), "{}", problem.what);
    assert_eq!(problem.location.map(|l| l.line), Some(15));
    Ok(())
}

#[test]
fn an_engine_that_fits_its_capabilities_has_no_problem() -> Test {
    let file = engine(ENGINE)?;
    assert!(check_engine(ENGINE, &file, &known()?).is_empty());
    Ok(())
}
