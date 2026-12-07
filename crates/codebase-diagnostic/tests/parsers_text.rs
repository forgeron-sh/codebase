//! Milestone D2 acceptance check: the regex, json-path and unified-diff parsers, on the real
//! output of rustfmt 1.8.0 `--check`, oxlint 1.96.0, biome 2.6.10 and eslint 10.16.0, captured
//! by running the tools (see `tests/fixtures/README.md`). Each fixture has a golden JSON next
//! to it.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_contract::Severity;
use codebase_diagnostic::json_path::{self, Options as JsonOptions};
use codebase_diagnostic::regex_lines::{self, Options as RegexOptions};
use codebase_diagnostic::unified_diff::{self, Options as DiffOptions, Side};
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

fn oxlint_options() -> JsonOptions {
    let mut options = JsonOptions::new("diagnostics", "filename", "labels[*].span.line", "message");
    options.column = Some("labels[*].span.column".to_owned());
    options.severity = Some("severity".to_owned());
    options.rule = Some("code".to_owned());
    options.fix_text = Some("help".to_owned());
    options.docs = Some("url".to_owned());
    options
}

fn biome_options() -> JsonOptions {
    let mut options = JsonOptions::new(
        "diagnostics",
        "location.path",
        "location.start.line",
        "message",
    );
    options.column = Some("location.start.column".to_owned());
    options.end_line = Some("location.end.line".to_owned());
    options.end_column = Some("location.end.column".to_owned());
    options.severity = Some("severity".to_owned());
    options.rule = Some("category".to_owned());
    options.fix_text = Some("advices[*].text".to_owned());
    options
}

fn eslint_options() -> JsonOptions {
    let mut options = JsonOptions::new("[*].messages[*]", "^.filePath", "line", "message");
    options.column = Some("column".to_owned());
    options.end_line = Some("endLine".to_owned());
    options.end_column = Some("endColumn".to_owned());
    options.severity = Some("severity".to_owned());
    options.rule = Some("ruleId".to_owned());
    options.severity_map = BTreeMap::from([
        ("1".to_owned(), Severity::Warning),
        ("2".to_owned(), Severity::Error),
    ]);
    options.root = Some("/work/sample".to_owned());
    // ESLint counts columns in UTF-16 code units; with no line source they are kept as they are.
    options.column_unit = ColumnUnit::Utf16;
    options
}

#[test]
fn oxlint_json_gives_the_golden_diagnostics() -> Test {
    let parsed = json_path::parse(&fixture("oxlint/oxlint-1.96.0.json")?, &oxlint_options())?;
    let parsed = stamp(parsed, "lint", "oxlint", "1.96.0");
    assert_eq!(parsed, golden("oxlint/oxlint-1.96.0.golden.json")?);
    Ok(())
}

#[test]
fn biome_json_gives_the_golden_diagnostics() -> Test {
    let parsed = json_path::parse(&fixture("biome/biome-2.6.10.json")?, &biome_options())?;
    let parsed = stamp(parsed, "lint", "biome", "2.6.10");
    assert_eq!(parsed, golden("biome/biome-2.6.10.golden.json")?);
    Ok(())
}

#[test]
fn eslint_json_gives_the_golden_diagnostics() -> Test {
    let parsed = json_path::parse(&fixture("eslint/eslint-10.16.0.json")?, &eslint_options())?;
    let parsed = stamp(parsed, "lint", "eslint", "10.16.0");
    assert_eq!(parsed, golden("eslint/eslint-10.16.0.golden.json")?);
    Ok(())
}

#[test]
fn the_rustfmt_check_diff_gives_one_diagnostic_per_hunk_with_exact_edits() -> Test {
    let options = DiffOptions {
        rule: "rustfmt".to_owned(),
        severity: Severity::Error,
        ..DiffOptions::default()
    };
    let parsed = unified_diff::parse(&fixture("rustfmt/rustfmt-1.8.0-check.diff")?, &options)?;
    let parsed = stamp(parsed, "format", "rustfmt", "1.8.0");
    assert_eq!(parsed, golden("rustfmt/rustfmt-1.8.0-check.golden.json")?);
    Ok(())
}

// ---- json-path -----------------------------------------------------------------------------

fn small() -> JsonOptions {
    let mut options = JsonOptions::new("items", "file", "line", "text");
    options.column = Some("col".to_owned());
    options.severity = Some("level".to_owned());
    options
}

#[test]
fn a_json_that_is_cut_is_an_error_with_its_position() {
    let error = json_path::parse(br#"{"items": [{"file": "a.js", "line": 1"#, &small()).err();
    let error = error.expect("an error");
    assert_eq!(error.parser, "json-path");
    assert!(matches!(error.at, Position::LineColumn(1, _)), "{error}");
}

#[test]
fn a_missing_mandatory_field_is_an_error_naming_it_and_the_result() {
    let input = br#"{"items": [
        {"file": "a.js", "line": 1, "text": "ok"},
        {"file": "b.js", "text": "no line"}
    ]}"#;
    let error = json_path::parse(input, &small()).expect_err("an error");
    assert_eq!(error.at, Position::Item("items[1]".to_owned()));
    assert!(error.message.contains("line"), "{error}");

    let input = br#"{"items": [{"file": "a.js", "line": 1}]}"#;
    let error = json_path::parse(input, &small()).expect_err("an error");
    assert!(error.message.contains("text"), "{error}");
}

#[test]
fn the_results_must_be_where_the_mapping_says() {
    let error = json_path::parse(br#"{"other": []}"#, &small()).expect_err("an error");
    assert!(error.message.contains("items"), "{error}");
    let error = json_path::parse(br#"{"items": 3}"#, &small()).expect_err("an error");
    assert!(error.message.contains("array"), "{error}");
}

#[test]
fn a_path_with_a_filter_or_a_hole_is_refused() {
    for bad in ["items[?(@.a)]", "a..b", "items[0]", "", "a.", "items[*"] {
        let mut options = small();
        options.results = bad.to_owned();
        let error = json_path::parse(br#"{"items": []}"#, &options).expect_err(bad);
        assert_eq!(error.at, Position::Input, "{bad}: {error}");
        assert!(error.message.contains(bad), "{bad}: {error}");
    }
}

#[test]
fn an_unknown_severity_value_is_an_error_and_the_usual_words_are_known() -> Test {
    let input = |level: &str| {
        format!(r#"{{"items": [{{"file": "a.js", "line": 1, "text": "t", "level": "{level}"}}]}}"#)
    };
    for (word, expected) in [
        ("error", Severity::Error),
        ("fatal", Severity::Error),
        ("warning", Severity::Warning),
        ("warn", Severity::Warning),
        ("info", Severity::Info),
        ("note", Severity::Info),
        ("hint", Severity::Info),
    ] {
        let parsed = json_path::parse(input(word).as_bytes(), &small())?;
        assert_eq!(parsed.first().map(|d| d.severity), Some(expected), "{word}");
    }
    let error = json_path::parse(input("catastrophic").as_bytes(), &small()).expect_err("an error");
    assert!(error.message.contains("catastrophic"), "{error}");
    Ok(())
}

#[test]
fn a_utf16_column_is_converted_to_scalar_values_when_the_line_is_given() -> Test {
    // "😀😀 bad": each emoji is 2 UTF-16 units, 4 UTF-8 bytes, 1 scalar value.
    let input = br#"{"items": [{"file": "a.js", "line": 3, "text": "t", "col": 6}]}"#;
    let mut options = small();
    options.column_unit = ColumnUnit::Utf16;
    options.end_line = Some("line".to_owned());
    options.end_column = Some("endcol".to_owned());
    let lines = |path: &str, line: u32| {
        (path == "a.js" && line == 3).then(|| "\u{1F600}\u{1F600} bad".to_owned())
    };
    let parsed = json_path::parse_with_lines(input, &options, Some(&lines))?;
    let range = parsed.first().map(|d| d.range).ok_or("no diagnostic")?;
    assert_eq!(
        (range.line, range.column),
        (3, 4),
        "UTF-16 column 6 is the 4th character"
    );

    // The same column read as UTF-8 bytes: byte 6 is inside the second emoji.
    options.column_unit = ColumnUnit::Utf8;
    let error = json_path::parse_with_lines(input, &options, Some(&lines)).err();
    let error = error.ok_or("a column inside a character is an error")?;
    assert!(error.message.contains("boundary"), "{error}");

    // Byte 10 is the `b`.
    let input = br#"{"items": [{"file": "a.js", "line": 3, "text": "t", "col": 10}]}"#;
    let parsed = json_path::parse_with_lines(input, &options, Some(&lines))?;
    assert_eq!(parsed.first().map(|d| d.range.column), Some(4));

    // Without the line, the column is kept as the tool gave it.
    let parsed = json_path::parse(input, &options)?;
    assert_eq!(parsed.first().map(|d| d.range.column), Some(10));

    // A line source that does not know the line is an error, not a guess.
    let none = |_: &str, _: u32| None;
    assert!(json_path::parse_with_lines(input, &options, Some(&none)).is_err());
    Ok(())
}

#[test]
fn an_absolute_path_outside_the_root_is_an_error() {
    let input = br#"{"items": [{"file": "/etc/x.js", "line": 1, "text": "t"}]}"#;
    let error = json_path::parse(input, &small()).expect_err("an error");
    assert!(error.message.contains("absolute"), "{error}");
}

// ---- regex ---------------------------------------------------------------------------------

const PATTERN: &str = r"^(?P<path>[^:\s]+):(?P<line>\d+):(?P<column>\d+): (?P<severity>\w+): (?P<message>.*?)(?: \[(?P<rule>[\w-]+)\])?$";

#[test]
fn matching_lines_become_diagnostics_and_the_others_are_counted() -> Test {
    let input = "\
src/a.c:3:14: error: unknown type name 'foo' [unknown-type]
In file included from src/a.c:1:
src/b.c:10:1: warning: unused variable 'x'

   10 | int x;
src/b.c:11:2: note: declared here
";
    let options = RegexOptions::new(PATTERN);
    let parsed = regex_lines::parse_counted(input.as_bytes(), &options, None)?;
    assert_eq!(parsed.ignored, 2, "the empty line is not counted");
    let [first, second, third] = parsed.diagnostics.as_slice() else {
        return Err("three diagnostics".into());
    };
    assert_eq!(first.path, "src/a.c");
    assert_eq!((first.range.line, first.range.column), (3, 14));
    assert_eq!(first.severity, Severity::Error);
    assert_eq!(first.rule, "unknown-type");
    assert_eq!(first.message, "unknown type name 'foo'");
    assert_eq!(
        first.detail.as_deref(),
        Some("src/a.c:3:14: error: unknown type name 'foo' [unknown-type]")
    );
    assert_eq!(second.severity, Severity::Warning);
    assert_eq!(
        second.rule, "unknown",
        "the default rule when there is no rule group"
    );
    assert_eq!(third.severity, Severity::Info);

    let plain = regex_lines::parse(input.as_bytes(), &options)?;
    assert_eq!(plain, parsed.diagnostics);
    Ok(())
}

#[test]
fn a_line_without_a_column_group_starts_at_column_one() -> Test {
    let mut options = RegexOptions::new(r"^(?P<path>\S+):(?P<line>\d+): (?P<message>.+)$");
    options.severity = Severity::Error;
    options.rule = "my-lint".to_owned();
    let parsed = regex_lines::parse(b"a/b.py:7: too long\n", &options)?;
    let diagnostic = parsed.first().ok_or("no diagnostic")?;
    assert_eq!((diagnostic.range.line, diagnostic.range.column), (7, 1));
    assert_eq!(diagnostic.severity, Severity::Error);
    assert_eq!(diagnostic.rule, "my-lint");
    Ok(())
}

#[test]
fn a_pattern_without_a_required_group_or_not_a_regex_is_an_error() {
    for pattern in [
        r"^(?P<line>\d+) (?P<message>.+)$",
        "(",
        r"(?P<path>.)(?P<line>\d)",
    ] {
        let error = regex_lines::parse(b"x\n", &RegexOptions::new(pattern))
            .err()
            .unwrap_or_else(|| panic!("{pattern} must be refused"));
        assert_eq!(error.parser, "regex");
        assert_eq!(error.at, Position::Input, "{pattern}");
    }
}

#[test]
fn a_matched_value_that_cannot_be_read_is_an_error_naming_the_line() {
    let options = RegexOptions::new(PATTERN);
    let input = "src/a.c:3:14: error: ok\nsrc/a.c:99999999999:1: error: too big\n";
    let error = regex_lines::parse(input.as_bytes(), &options).expect_err("an error");
    assert_eq!(error.at, Position::Line(2));
    let input = "src/a.c:3:14: catastrophic: bad word\n";
    let error = regex_lines::parse(input.as_bytes(), &options).expect_err("an error");
    assert_eq!(error.at, Position::Line(1));
    assert!(error.message.contains("catastrophic"), "{error}");
}

#[test]
fn text_that_is_not_utf8_is_an_error_at_its_offset() {
    let mut input = b"src/a.c:3:14: error: ok\n".to_vec();
    input.extend_from_slice(&[0xff, 0xfe]);
    let error = regex_lines::parse(&input, &RegexOptions::new(PATTERN)).expect_err("an error");
    assert_eq!(error.at, Position::Offset(24));
}

#[test]
fn windows_line_endings_are_read() -> Test {
    let parsed = regex_lines::parse(
        b"a.c:1:2: error: m\r\nb.c:3:4: error: n\r\n",
        &RegexOptions::new(PATTERN),
    )?;
    assert_eq!(
        parsed
            .iter()
            .map(|d| d.message.as_str())
            .collect::<Vec<_>>(),
        ["m", "n"]
    );
    Ok(())
}

#[test]
fn a_utf16_column_of_a_text_line_is_converted_too() -> Test {
    let mut options = RegexOptions::new(PATTERN);
    options.column_unit = ColumnUnit::Utf16;
    let lines = |_: &str, _: u32| Some("\u{1F600}\u{1F600} bad".to_owned());
    let parsed = regex_lines::parse_counted(b"a.c:1:6: error: m\n", &options, Some(&lines))?;
    assert_eq!(parsed.diagnostics.first().map(|d| d.range.column), Some(4));
    Ok(())
}

// ---- unified diff ----------------------------------------------------------------------------

const GIT_DIFF: &str = "\
diff --git a/src/x.rs b/src/x.rs
index 1111111..2222222 100644
--- a/src/x.rs
+++ b/src/x.rs
@@ -1,4 +1,4 @@
 fn a() {
-    let  x = 1;
+    let x = 1;
 }
 
@@ -10,4 +10,5 @@ fn z() {
 fn b() {
+    // added
     body();
-    other( );
+    other();
 }
";

#[test]
fn a_unified_diff_gives_one_diagnostic_per_hunk_with_the_edits_of_its_changes() -> Test {
    let parsed = unified_diff::parse(GIT_DIFF.as_bytes(), &DiffOptions::default())?;
    let [first, second] = parsed.as_slice() else {
        return Err("two hunks".into());
    };
    assert_eq!(first.path, "src/x.rs", "the git a/ b/ prefix is dropped");
    assert_eq!(first.rule, "format");
    assert_eq!(first.severity, Severity::Warning);
    assert_eq!(first.edits.len(), 1);
    let edit = first.edits.first().ok_or("no edit")?;
    assert_eq!(edit.path, "src/x.rs");
    assert_eq!((edit.range.line, edit.range.column), (2, 1));
    assert_eq!(
        (edit.range.end_line, edit.range.end_column),
        (Some(3), Some(1))
    );
    assert_eq!(edit.new_text, "    let x = 1;\n");
    assert_eq!((first.range.line, first.range.end_line), (2, Some(3)));

    assert_eq!(second.edits.len(), 2, "two groups of changes in one hunk");
    let [insert, replace] = second.edits.as_slice() else {
        return Err("two edits".into());
    };
    // An insertion is an empty range at the start of the line it goes before.
    assert_eq!((insert.range.line, insert.range.end_line), (11, Some(11)));
    assert_eq!((insert.range.column, insert.range.end_column), (1, Some(1)));
    assert_eq!(insert.new_text, "    // added\n");
    assert_eq!((replace.range.line, replace.range.end_line), (12, Some(13)));
    assert_eq!(replace.new_text, "    other();\n");
    assert_eq!((second.range.line, second.range.end_line), (11, Some(13)));
    assert!(
        second
            .detail
            .as_deref()
            .is_some_and(|d| d.starts_with("@@ -10,4 +10,5 @@"))
    );
    Ok(())
}

#[test]
fn a_deletion_has_empty_new_text_and_the_new_side_can_name_the_file() -> Test {
    let diff =
        "--- old/f.txt\t2026-01-01\n+++ new/g.txt\t2026-01-01\n@@ -1,3 +1,2 @@\n a\n-b\n c\n";
    let parsed = unified_diff::parse(diff.as_bytes(), &DiffOptions::default())?;
    let edit = parsed
        .first()
        .and_then(|d| d.edits.first())
        .ok_or("no edit")?;
    assert_eq!(parsed.first().map(|d| d.path.as_str()), Some("old/f.txt"));
    assert_eq!(edit.new_text, "");
    assert_eq!((edit.range.line, edit.range.end_line), (2, Some(3)));
    let options = DiffOptions {
        side: Side::New,
        ..DiffOptions::default()
    };
    let parsed = unified_diff::parse(diff.as_bytes(), &options)?;
    assert_eq!(parsed.first().map(|d| d.path.as_str()), Some("new/g.txt"));
    Ok(())
}

#[test]
fn a_line_that_is_not_part_of_a_diff_is_an_error_naming_the_line() {
    let diff = "--- a/f\n+++ b/f\n@@ -1,1 +1,1 @@\n-a\n+b\nwarning: something else\n";
    let error =
        unified_diff::parse(diff.as_bytes(), &DiffOptions::default()).expect_err("an error");
    assert_eq!(error.parser, "unified-diff");
    assert_eq!(error.at, Position::Line(6));
    let error = unified_diff::parse(b"hello\n", &DiffOptions::default()).expect_err("an error");
    assert_eq!(error.at, Position::Line(1));
}

#[test]
fn a_hunk_cut_short_is_an_error() {
    let diff = "--- a/f\n+++ b/f\n@@ -1,3 +1,3 @@\n a\n-b\n+c\n";
    let error =
        unified_diff::parse(diff.as_bytes(), &DiffOptions::default()).expect_err("an error");
    assert!(error.message.contains("hunk"), "{error}");
}

#[test]
fn an_empty_diff_is_no_diagnostic() -> Test {
    assert!(unified_diff::parse(b"", &DiffOptions::default())?.is_empty());
    assert!(unified_diff::parse(b"\n\n", &DiffOptions::default())?.is_empty());
    Ok(())
}

#[test]
fn the_old_rustfmt_header_with_at_line_is_read() -> Test {
    let diff = "Diff in src/a.rs at line 4:\n fn a() {\n-  b();\n+    b();\n }\n";
    let parsed = unified_diff::parse(diff.as_bytes(), &DiffOptions::default())?;
    let edit = parsed
        .first()
        .and_then(|d| d.edits.first())
        .ok_or("no edit")?;
    assert_eq!((edit.range.line, edit.range.end_line), (5, Some(6)));
    assert_eq!(edit.new_text, "    b();\n");
    Ok(())
}

// ---- the formatters of TypeScript: one path per line (MIS-0101) ----------------------------

/// The pattern the engine files `oxfmt` and `prettier` give `parse_options`: a line that is a
/// path of a TypeScript or JavaScript file, nothing else (the tools print no line or column).
const LISTED: &str = r"^(?P<path>[^\s:\[][^:\r\n]*\.(?:[cm]?[jt]s|[jt]sx))$";

fn listed_options() -> RegexOptions {
    let mut options = RegexOptions::new(LISTED);
    options.severity = Severity::Warning;
    options.rule = "format".to_owned();
    options.message = Some("the file is not formatted".to_owned());
    options
}

#[test]
fn oxfmt_list_different_gives_one_diagnostic_per_unformatted_file() -> Test {
    let input = fixture("oxfmt/oxfmt-0.82.0-list-different.txt")?;
    let parsed = regex_lines::parse(&input, &listed_options())?;
    let parsed = stamp(parsed, "format", "oxfmt", "0.82.0");
    assert_eq!(
        parsed,
        golden("oxfmt/oxfmt-0.82.0-list-different.golden.json")?
    );
    Ok(())
}

#[test]
fn prettier_list_different_gives_one_diagnostic_per_unformatted_file() -> Test {
    let input = fixture("prettier/prettier-3.10.2-list-different.txt")?;
    let parsed = regex_lines::parse(&input, &listed_options())?;
    let parsed = stamp(parsed, "format", "prettier", "3.10.2");
    assert_eq!(
        parsed,
        golden("prettier/prettier-3.10.2-list-different.golden.json")?
    );
    Ok(())
}

#[test]
fn the_two_formatters_say_the_same_thing_of_the_same_files() -> Test {
    let oxfmt = regex_lines::parse(
        &fixture("oxfmt/oxfmt-0.82.0-list-different.txt")?,
        &listed_options(),
    )?;
    let prettier = regex_lines::parse(
        &fixture("prettier/prettier-3.10.2-list-different.txt")?,
        &listed_options(),
    )?;
    assert_eq!(oxfmt, prettier, "a parser leaves the engine to the caller");
    Ok(())
}

#[test]
fn what_oxfmt_prints_when_it_cannot_read_its_config_is_no_diagnostic() -> Test {
    let input = fixture("oxfmt/oxfmt-0.82.0-bad-config.stderr.txt")?;
    let parsed = regex_lines::parse_counted(&input, &listed_options(), None)?;
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    assert_eq!(parsed.ignored, 2, "both lines are counted as ignored");
    Ok(())
}

#[test]
fn a_pattern_may_leave_out_the_line_and_the_message_group() -> Test {
    // No `line` group: the finding is about the file, at its first line.
    let mut options = RegexOptions::new(r"^(?P<path>\S+)$");
    options.message = Some("the file is not formatted".to_owned());
    let parsed = regex_lines::parse(b"src/a.ts\n\nsrc/b/c.ts\n", &options)?;
    let [first, second] = parsed.as_slice() else {
        return Err("two diagnostics".into());
    };
    assert_eq!(first.path, "src/a.ts");
    assert_eq!((first.range.line, first.range.column), (1, 1));
    assert_eq!(first.range.end_line, None);
    assert_eq!(first.message, "the file is not formatted");
    assert_eq!(second.path, "src/b/c.ts");
    // A message group wins over the option; a `line` group is still read.
    let mut options = RegexOptions::new(r"^(?P<path>\S+):(?P<line>\d+) (?P<message>.+)$");
    options.message = Some("ignored".to_owned());
    let parsed = regex_lines::parse(b"a.ts:4 too long\n", &options)?;
    let found = parsed.first().ok_or("no diagnostic")?;
    assert_eq!((found.range.line, found.message.as_str()), (4, "too long"));
    Ok(())
}

#[test]
fn a_pattern_with_no_message_group_and_no_message_option_is_refused() {
    let error = regex_lines::parse(b"a.ts\n", &RegexOptions::new(r"^(?P<path>\S+)$"))
        .err()
        .unwrap_or_else(|| panic!("a pattern with no message at all must be refused"));
    assert_eq!(error.at, Position::Input);
    assert!(error.message.contains("message"), "{error}");
}
