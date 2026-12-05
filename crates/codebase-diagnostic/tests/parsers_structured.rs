//! Milestone D3 acceptance check: the SARIF and cargo JSON parsers. SARIF: the report of this
//! repository's own `codebase check --format sarif` and the `--format sarif` of oxlint 1.96.0.
//! Cargo JSON: `cargo clippy --message-format=json` of clippy 0.1.93 on
//! `tests/fixtures/diagnostic-rust`. The small inline documents are written by hand from the
//! SARIF 2.1.0 and rustc JSON formats, to reach what the captured output does not contain
//! (fixes, levels, URIs).

use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_contract::Severity;
use codebase_diagnostic::cargo_json::{self, Options as CargoOptions};
use codebase_diagnostic::sarif::{self, Options as SarifOptions};
use codebase_diagnostic::{ColumnUnit, Diagnostic, Position, stamp};

type Test = Result<(), Box<dyn Error>>;

fn fixture(name: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    Ok(fs::read(path)?)
}

fn golden(name: &str) -> Result<Vec<Diagnostic>, Box<dyn Error>> {
    Ok(serde_json::from_slice(&fixture(name)?)?)
}

// ---- SARIF ---------------------------------------------------------------------------------

#[test]
fn the_sarif_of_oxlint_gives_the_golden_diagnostics() -> Test {
    let parsed = sarif::parse(
        &fixture("sarif/oxlint-1.96.0.sarif")?,
        &SarifOptions::default(),
    )?;
    let parsed = stamp(parsed, "lint", "oxlint", "1.96.0");
    assert_eq!(parsed, golden("sarif/oxlint-1.96.0.golden.json")?);
    Ok(())
}

#[test]
fn the_sarif_of_the_check_of_this_repository_gives_the_golden_diagnostics() -> Test {
    let parsed = sarif::parse(
        &fixture("sarif/codebase-check-0.0.0.sarif")?,
        &SarifOptions::default(),
    )?;
    let parsed = stamp(parsed, "check", "codebase", "0.0.0");
    assert_eq!(parsed, golden("sarif/codebase-check-0.0.0.golden.json")?);
    Ok(())
}

fn one_result(result: &str, extra_run: &str) -> String {
    format!(
        r#"{{"version": "2.1.0", "runs": [{{"tool": {{"driver": {{"name": "t", "rules": [
            {{"id": "R1", "helpUri": "https://example.invalid/R1", "defaultConfiguration": {{"level": "error"}}}}
        ]}}}}, "results": [{result}] {extra_run}}}]}}"#
    )
}

const LOCATION: &str = r#""locations": [{"physicalLocation": {"artifactLocation": {"uri": "src/a.rs"},
    "region": {"startLine": 4, "startColumn": 2, "endLine": 4, "endColumn": 9}}}]"#;

#[test]
fn levels_map_to_severities_and_a_missing_level_comes_from_the_rule_then_warning() -> Test {
    let result = |level: &str, rule: &str| {
        format!(
            r#"{{"ruleId": "{rule}", "level": "{level}", "message": {{"text": "m"}}, {LOCATION}}}"#
        )
    };
    for (level, expected) in [
        ("error", Severity::Error),
        ("warning", Severity::Warning),
        ("note", Severity::Info),
        ("none", Severity::Info),
    ] {
        let parsed = sarif::parse(
            one_result(&result(level, "R1"), "").as_bytes(),
            &SarifOptions::default(),
        )?;
        assert_eq!(
            parsed.first().map(|d| d.severity),
            Some(expected),
            "{level}"
        );
    }
    let no_level = format!(r#"{{"ruleId": "R1", "message": {{"text": "m"}}, {LOCATION}}}"#);
    let parsed = sarif::parse(
        one_result(&no_level, "").as_bytes(),
        &SarifOptions::default(),
    )?;
    assert_eq!(
        parsed.first().map(|d| d.severity),
        Some(Severity::Error),
        "the rule's default level"
    );
    assert_eq!(
        parsed.first().and_then(|d| d.docs.as_deref()),
        Some("https://example.invalid/R1")
    );
    let no_level = format!(r#"{{"ruleId": "R9", "message": {{"text": "m"}}, {LOCATION}}}"#);
    let parsed = sarif::parse(
        one_result(&no_level, "").as_bytes(),
        &SarifOptions::default(),
    )?;
    assert_eq!(
        parsed.first().map(|d| d.severity),
        Some(Severity::Warning),
        "SARIF's default"
    );
    Ok(())
}

#[test]
fn the_rule_comes_from_the_result_or_from_its_rule_reference() -> Test {
    let by_ref = format!(r#"{{"rule": {{"id": "R1"}}, "message": {{"text": "m"}}, {LOCATION}}}"#);
    let parsed = sarif::parse(one_result(&by_ref, "").as_bytes(), &SarifOptions::default())?;
    assert_eq!(parsed.first().map(|d| d.rule.as_str()), Some("R1"));
    let by_index = format!(r#"{{"ruleIndex": 0, "message": {{"text": "m"}}, {LOCATION}}}"#);
    let parsed = sarif::parse(
        one_result(&by_index, "").as_bytes(),
        &SarifOptions::default(),
    )?;
    assert_eq!(parsed.first().map(|d| d.rule.as_str()), Some("R1"));
    Ok(())
}

#[test]
fn a_fix_gives_edits_and_the_fix_text() -> Test {
    let result = format!(
        r#"{{"ruleId": "R1", "level": "warning", "message": {{"text": "m"}}, {LOCATION},
        "fixes": [{{"description": {{"text": "Use const"}}, "artifactChanges": [
          {{"artifactLocation": {{"uri": "src/a.rs"}}, "replacements": [
            {{"deletedRegion": {{"startLine": 4, "startColumn": 2, "endLine": 4, "endColumn": 5}},
              "insertedContent": {{"text": "const"}}}},
            {{"deletedRegion": {{"startLine": 6, "startColumn": 1, "endLine": 7, "endColumn": 1}}}}
          ]}}]}}]}}"#
    );
    let parsed = sarif::parse(one_result(&result, "").as_bytes(), &SarifOptions::default())?;
    let diagnostic = parsed.first().ok_or("no diagnostic")?;
    assert_eq!(diagnostic.fix_text.as_deref(), Some("Use const"));
    let [replace, delete] = diagnostic.edits.as_slice() else {
        return Err("two edits".into());
    };
    assert_eq!(replace.path, "src/a.rs");
    assert_eq!((replace.range.line, replace.range.column), (4, 2));
    assert_eq!(
        (replace.range.end_line, replace.range.end_column),
        (Some(4), Some(5))
    );
    assert_eq!(replace.new_text, "const");
    assert_eq!(delete.new_text, "", "no insertedContent is a deletion");
    Ok(())
}

#[test]
fn locations_are_read_as_paths_relative_to_the_root() -> Test {
    let with = |uri: &str| {
        let result = format!(
            r#"{{"ruleId": "R1", "message": {{"text": "m"}}, "locations": [{{"physicalLocation": {{"artifactLocation": {{"uri": "{uri}"}}, "region": {{"startLine": 1}}}}}}]}}"#
        );
        one_result(&result, "")
    };
    let options = SarifOptions {
        root: Some("/work/repo".to_owned()),
        ..SarifOptions::default()
    };
    for (uri, expected) in [
        ("src/a%20b.rs", "src/a b.rs"),
        ("./src/a.rs", "src/a.rs"),
        ("file:///work/repo/src/a.rs", "src/a.rs"),
        ("/work/repo/src/a.rs", "src/a.rs"),
    ] {
        let parsed = sarif::parse(with(uri).as_bytes(), &options)?;
        assert_eq!(
            parsed.first().map(|d| d.path.as_str()),
            Some(expected),
            "{uri}"
        );
        assert_eq!(
            parsed.first().map(|d| d.range.column),
            Some(1),
            "no startColumn is column 1"
        );
    }
    let error = sarif::parse(with("file:///elsewhere/a.rs").as_bytes(), &options).err();
    assert!(error.is_some_and(|e| e.message.contains("absolute")));
    Ok(())
}

#[test]
fn a_result_with_no_file_is_an_error_naming_it() {
    let results = r#"{"ruleId": "R1", "message": {"text": "m"}}"#;
    let error = sarif::parse(one_result(results, "").as_bytes(), &SarifOptions::default())
        .expect_err("an error");
    assert_eq!(error.parser, "sarif");
    assert_eq!(error.at, Position::Item("runs[0].results[0]".to_owned()));
}

#[test]
fn what_is_not_sarif_2_1_0_is_an_error_with_its_position() {
    let error = sarif::parse(
        b"{\"version\": \"2.1.0\", \"runs\": [",
        &SarifOptions::default(),
    )
    .expect_err("an error");
    assert!(matches!(error.at, Position::LineColumn(1, _)), "{error}");
    for bad in [
        r#"{"version": "2.0.0", "runs": []}"#,
        r#"{"runs": []}"#,
        r#"{"version": "2.1.0"}"#,
        r#"{"version": "2.1.0", "runs": {}}"#,
        r#"{"version": "2.1.0", "runs": [{"results": {}}]}"#,
        r#"{"version": "2.1.0", "runs": [{"results": [{"locations": []}]}]}"#,
        r#"[]"#,
    ] {
        assert!(
            sarif::parse(bad.as_bytes(), &SarifOptions::default()).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn a_run_without_results_gives_nothing() -> Test {
    let parsed = sarif::parse(
        br#"{"version": "2.1.0", "runs": [{"tool": {"driver": {"name": "t"}}}]}"#,
        &SarifOptions::default(),
    )?;
    assert!(parsed.is_empty());
    Ok(())
}

#[test]
fn the_column_kind_of_the_run_decides_the_unit() -> Test {
    // A run in UTF-16 code units: column 6 of "😀😀 bad" is the 4th character.
    let result = r#"{"ruleId": "R1", "message": {"text": "m"}, "locations": [{"physicalLocation":
        {"artifactLocation": {"uri": "a.js"}, "region": {"startLine": 3, "startColumn": 6, "endColumn": 9}}}]}"#;
    let lines = |_: &str, _: u32| Some("\u{1F600}\u{1F600} bad".to_owned());
    let utf16 = one_result(result, r#", "columnKind": "utf16CodeUnits""#);
    let parsed = sarif::parse_with_lines(utf16.as_bytes(), &SarifOptions::default(), Some(&lines))?;
    let range = parsed.first().map(|d| d.range).ok_or("no diagnostic")?;
    assert_eq!((range.column, range.end_column), (4, Some(7)));
    // Unicode code points are already what a diagnostic holds.
    let scalar = one_result(result, r#", "columnKind": "unicodeCodePoints""#);
    let parsed =
        sarif::parse_with_lines(scalar.as_bytes(), &SarifOptions::default(), Some(&lines))?;
    assert_eq!(parsed.first().map(|d| d.range.column), Some(6));
    // No columnKind: the option says (the SARIF default is UTF-16, the option's default is not).
    let none = one_result(result, "");
    let options = SarifOptions {
        column_unit: ColumnUnit::Utf16,
        ..SarifOptions::default()
    };
    let parsed = sarif::parse_with_lines(none.as_bytes(), &options, Some(&lines))?;
    assert_eq!(parsed.first().map(|d| d.range.column), Some(4));
    Ok(())
}

// ---- cargo JSON ----------------------------------------------------------------------------

#[test]
fn the_clippy_json_gives_the_golden_diagnostics_with_edits_only_when_machine_applicable() -> Test {
    let parsed = cargo_json::parse(
        &fixture("clippy/clippy-0.1.93.jsonl")?,
        &CargoOptions::default(),
    )?;
    let parsed = stamp(parsed, "lint", "clippy", "0.1.93");
    let want = golden("clippy/clippy-0.1.93.golden.json")?;
    assert_eq!(parsed, want);

    let by_rule = |rule: &str| parsed.iter().find(|d| d.rule == rule);
    // `MachineApplicable` suggestions are edits.
    let needless = by_rule("clippy::needless_return").ok_or("needless_return")?;
    assert_eq!(needless.edits.len(), 2);
    let unused = by_rule("unused_variables").ok_or("unused_variables")?;
    assert_eq!(
        unused.edits.first().map(|e| e.new_text.as_str()),
        Some("_x")
    );
    // `Unspecified` is not: `ptr_arg` has a suggestion and no edit.
    let ptr = by_rule("clippy::ptr_arg").ok_or("ptr_arg")?;
    assert!(ptr.edits.is_empty());
    assert_eq!(ptr.severity, Severity::Warning);
    assert_eq!(
        ptr.docs.as_deref(),
        Some("https://rust-lang.github.io/rust-clippy/rust-1.93.0/index.html#ptr_arg")
    );
    Ok(())
}

#[test]
fn only_the_compiler_messages_are_read() -> Test {
    let input = fixture("clippy/clippy-0.1.93.jsonl")?;
    let text = String::from_utf8(input)?;
    let others = text
        .lines()
        .filter(|l| !l.contains("\"compiler-message\""))
        .count();
    assert!(
        others >= 2,
        "the fixture has artifact and build-finished lines"
    );
    let parsed = cargo_json::parse(text.as_bytes(), &CargoOptions::default())?;
    assert_eq!(parsed.len(), 4);
    Ok(())
}

const ERROR_LINE: &str = r#"{"reason":"compiler-message","package_id":"x 0.0.0 (path+file:///w/x)","manifest_path":"/w/x/Cargo.toml","target":{"kind":["lib"],"crate_types":["lib"],"name":"x","src_path":"/w/x/src/lib.rs","edition":"2024","doc":true,"doctest":true,"test":true},"message":{"rendered":"error[E0425]: cannot find value `y` in this scope\n","$message_type":"diagnostic","children":[{"children":[],"code":null,"level":"help","message":"a local variable with a similar name exists: `x`","rendered":null,"spans":[{"byte_end":30,"byte_start":29,"column_end":9,"column_start":8,"expansion":null,"file_name":"src/lib.rs","is_primary":true,"label":null,"line_end":2,"line_start":2,"suggested_replacement":"x","suggestion_applicability":"MaybeIncorrect","text":[]}]}],"code":{"code":"E0425","explanation":null},"level":"error","message":"cannot find value `y` in this scope","spans":[{"byte_end":30,"byte_start":29,"column_end":9,"column_start":8,"expansion":null,"file_name":"src/lib.rs","is_primary":true,"label":"not found","line_end":2,"line_start":2,"suggested_replacement":null,"suggestion_applicability":null,"text":[]}]}}"#;

#[test]
fn a_rustc_error_is_an_error_diagnostic_and_a_maybe_incorrect_suggestion_is_no_edit() -> Test {
    let parsed = cargo_json::parse(ERROR_LINE.as_bytes(), &CargoOptions::default())?;
    let diagnostic = parsed.first().ok_or("no diagnostic")?;
    assert_eq!(diagnostic.rule, "E0425");
    assert_eq!(diagnostic.severity, Severity::Error);
    assert_eq!(diagnostic.path, "src/lib.rs");
    assert_eq!((diagnostic.range.line, diagnostic.range.column), (2, 8));
    assert_eq!(
        (diagnostic.range.end_line, diagnostic.range.end_column),
        (Some(2), Some(9))
    );
    assert!(diagnostic.edits.is_empty());
    assert_eq!(
        diagnostic.fix_text.as_deref(),
        Some("a local variable with a similar name exists: `x`")
    );
    assert_eq!(
        diagnostic.detail.as_deref(),
        Some("error[E0425]: cannot find value `y` in this scope\n")
    );
    Ok(())
}

#[test]
fn a_line_that_is_not_json_is_an_error_naming_the_line() {
    let input = format!("{ERROR_LINE}\nwarning: not json\n");
    let error =
        cargo_json::parse(input.as_bytes(), &CargoOptions::default()).expect_err("an error");
    assert_eq!(error.parser, "cargo-json");
    assert_eq!(error.at, Position::Line(2));
}

#[test]
fn a_compiler_message_without_a_message_or_a_known_level_is_an_error() {
    for bad in [
        r#"{"reason":"compiler-message"}"#,
        r#"{"reason":"compiler-message","message":{"level":"catastrophe","message":"m","code":null,"spans":[{"file_name":"a.rs","is_primary":true,"line_start":1,"line_end":1,"column_start":1,"column_end":2}],"children":[]}}"#,
    ] {
        let error = cargo_json::parse(bad.as_bytes(), &CargoOptions::default()).expect_err(bad);
        assert_eq!(error.at, Position::Line(1), "{bad}");
    }
}

#[test]
fn summaries_without_a_span_are_not_diagnostics() -> Test {
    let line = r#"{"reason":"compiler-message","message":{"rendered":"warning: 1 warning emitted\n","children":[],"code":null,"level":"warning","message":"1 warning emitted","spans":[]}}"#;
    assert!(cargo_json::parse(line.as_bytes(), &CargoOptions::default())?.is_empty());
    Ok(())
}

#[test]
fn an_absolute_file_name_is_stripped_of_the_root() -> Test {
    let line = ERROR_LINE.replace(
        "\"file_name\":\"src/lib.rs\"",
        "\"file_name\":\"/w/x/src/lib.rs\"",
    );
    let options = CargoOptions {
        root: Some("/w/x".to_owned()),
    };
    let parsed = cargo_json::parse(line.as_bytes(), &options)?;
    assert_eq!(parsed.first().map(|d| d.path.as_str()), Some("src/lib.rs"));
    assert!(cargo_json::parse(line.as_bytes(), &CargoOptions::default()).is_err());
    Ok(())
}

// ---- SARIF: a result with no file (MIS-0098, NB-0123 N1) --------------------------------------

const PATHLESS: &str = r#"{"version":"2.1.0","runs":[{"results":[
  {"ruleId":"R1","level":"error","message":{"text":"repository level"}},
  {"ruleId":"R2","message":{"text":"has a file"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"src/a.rs"},"region":{"startLine":4,"startColumn":2}}}]}
]}]}"#;

#[test]
fn a_result_with_no_file_is_an_error_without_a_fallback_path() {
    let error = sarif::parse(PATHLESS.as_bytes(), &SarifOptions::default());
    assert!(error.is_err(), "{error:?}");
}

#[test]
fn a_result_with_no_file_is_read_at_the_fallback_path() -> Test {
    let options: SarifOptions = serde_json::from_str(r#"{"fallback_path":"codebase.toml"}"#)?;
    let parsed = sarif::parse(PATHLESS.as_bytes(), &options)?;
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].path, "codebase.toml");
    assert_eq!((parsed[0].range.line, parsed[0].range.column), (1, 1));
    assert_eq!(parsed[0].severity, Severity::Error);
    assert!(
        parsed[0]
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("no file") && d.contains("codebase.toml")),
        "{:?}",
        parsed[0].detail
    );
    // A result with a file is read as before.
    assert_eq!(parsed[1].path, "src/a.rs");
    assert_eq!((parsed[1].range.line, parsed[1].range.column), (4, 2));
    assert!(parsed[1].detail.is_none());
    Ok(())
}

#[test]
fn a_fallback_path_that_is_not_relative_is_refused() {
    let options = serde_json::from_str::<SarifOptions>(r#"{"fallback_path":"/etc/passwd"}"#);
    let parsed = options
        .map_err(|e| e.to_string())
        .and_then(|o| sarif::parse(PATHLESS.as_bytes(), &o).map_err(|e| e.to_string()));
    assert!(parsed.is_err(), "{parsed:?}");
}
