//! SARIF 2.1.0: results, locations with regions, levels, rule ids, fixes when present.

use codebase_contract::Severity;
use serde::Deserialize;
use serde_json::Value;

use crate::columns::Converter;
use crate::util::checked;
use crate::{ColumnUnit, Diagnostic, Edit, LineSource, ParseError, Position, Range};

const PARSER: &str = "sarif";

/// The options of the SARIF parser.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    /// The prefix to strip from an absolute path.
    #[serde(default)]
    pub root: Option<String>,
    /// The unit of the columns when the run has no `columnKind`.
    #[serde(default)]
    pub column_unit: ColumnUnit,
    /// The path a result with no file is read at (line 1, column 1), relative to the root:
    /// without it such a result is an error. A repository-level finding is at the file that
    /// governs the repository (MIS-0098).
    #[serde(default)]
    pub fallback_path: Option<String>,
}

/// Parses a SARIF 2.1.0 log; every run is read.
///
/// A result becomes one diagnostic: the rule id of the result (or of its rule reference), the
/// level (or the default level of the rule, or `warning`), the message text, the region of the
/// first location, the `helpUri` of the rule as `docs`, and the replacements of its fixes as
/// edits. A result with no file is an error, a result with a file and no region is at
/// line 1, column 1.
///
/// # Errors
/// [`ParseError`] when the input is not a SARIF 2.1.0 log, or a result has no usable location.
pub fn parse(input: &[u8], options: &Options) -> Result<Vec<Diagnostic>, ParseError> {
    parse_with_lines(input, options, None)
}

fn fail(at: &str, message: impl Into<String>) -> ParseError {
    ParseError::new(PARSER, Position::Item(at.to_owned()), message)
}

fn as_u32(value: Option<&Value>) -> Option<u32> {
    value
        .and_then(Value::as_u64)
        .and_then(|number| u32::try_from(number).ok())
}

fn text_at<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    let mut current = value;
    for key in keys {
        current = current.get(key)?;
    }
    current.as_str()
}

/// A region as a range, columns converted.
fn region(
    value: &Value,
    path: &str,
    at: &str,
    converter: &Converter<'_>,
    whole_lines: bool,
) -> Result<Range, ParseError> {
    let line = as_u32(value.get("startLine")).ok_or_else(|| {
        fail(
            at,
            "the region has no `startLine` (only lines and columns are read)",
        )
    })?;
    let start_column = as_u32(value.get("startColumn"));
    let end_line = as_u32(value.get("endLine"));
    let end_column = as_u32(value.get("endColumn"));
    let convert = |on: u32, column: u32| {
        converter
            .column(path, on, column)
            .map_err(|message| fail(at, message))
    };
    let mut range = Range::at(
        line,
        start_column.map_or(Ok(1), |column| convert(line, column))?,
    );
    if whole_lines && start_column.is_none() && end_column.is_none() {
        // A deleted region of whole lines: from the start of the first to the start of the
        // line after the last.
        range.end_line = Some(end_line.unwrap_or(line).saturating_add(1));
        range.end_column = Some(1);
        return Ok(range);
    }
    range.end_line = end_line;
    range.end_column = end_column
        .map(|column| convert(end_line.unwrap_or(line), column))
        .transpose()?;
    Ok(range)
}

fn level(word: &str, at: &str) -> Result<Severity, ParseError> {
    match word {
        "error" => Ok(Severity::Error),
        "warning" => Ok(Severity::Warning),
        "note" | "none" => Ok(Severity::Info),
        other => Err(fail(at, format!("`{other}` is not a SARIF level"))),
    }
}

/// The uri of an `artifactLocation`, or of the artifact it points to by `index`.
fn uri_of<'a>(location: &'a Value, run: &'a Value) -> Option<&'a str> {
    if let Some(uri) = location.get("uri").and_then(Value::as_str) {
        return Some(uri);
    }
    let index = usize::try_from(location.get("index")?.as_u64()?).ok()?;
    text_at(
        run.get("artifacts")?.as_array()?.get(index)?,
        &["location", "uri"],
    )
}

/// Like [`parse`], converting columns with `lines`.
///
/// # Errors
/// As [`parse`].
pub fn parse_with_lines(
    input: &[u8],
    options: &Options,
    lines: Option<&dyn LineSource>,
) -> Result<Vec<Diagnostic>, ParseError> {
    let document: Value = serde_json::from_slice(input).map_err(|error| {
        ParseError::new(
            PARSER,
            Position::LineColumn(error.line(), error.column()),
            error.to_string(),
        )
    })?;
    let whole = "$";
    if document.get("version").and_then(Value::as_str) != Some("2.1.0") {
        return Err(fail(
            whole,
            "`version` is not \"2.1.0\": only SARIF 2.1.0 is read",
        ));
    }
    let Some(runs) = document.get("runs").and_then(Value::as_array) else {
        return Err(fail(whole, "`runs` is missing or not an array"));
    };
    let mut out = Vec::new();
    for (run_index, run) in runs.iter().enumerate() {
        let run_at = format!("runs[{run_index}]");
        let unit = match run.get("columnKind").and_then(Value::as_str) {
            None => options.column_unit,
            Some("utf16CodeUnits") => ColumnUnit::Utf16,
            Some("unicodeCodePoints") => ColumnUnit::Scalar,
            Some(other) => {
                return Err(fail(
                    &run_at,
                    format!("`{other}` is not a SARIF columnKind"),
                ));
            }
        };
        let converter = Converter { unit, lines };
        let rules = run
            .pointer("/tool/driver/rules")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let results = match run.get("results") {
            None | Some(Value::Null) => continue,
            Some(Value::Array(results)) => results,
            Some(_) => return Err(fail(&run_at, "`results` is not an array")),
        };
        for (index, result) in results.iter().enumerate() {
            let at = format!("{run_at}.results[{index}]");
            out.push(one(result, run, rules, options, &converter, &at)?);
        }
    }
    Ok(out)
}

fn one(
    result: &Value,
    run: &Value,
    rules: &[Value],
    options: &Options,
    converter: &Converter<'_>,
    at: &str,
) -> Result<Diagnostic, ParseError> {
    let rule_index = as_u32(result.get("ruleIndex"))
        .or_else(|| as_u32(result.pointer("/rule/index")))
        .and_then(|index| usize::try_from(index).ok());
    let rule_id = text_at(result, &["ruleId"]).or_else(|| text_at(result, &["rule", "id"]));
    let descriptor = rule_index.and_then(|index| rules.get(index)).or_else(|| {
        rule_id.and_then(|id| rules.iter().find(|rule| text_at(rule, &["id"]) == Some(id)))
    });
    let rule = rule_id
        .or_else(|| descriptor.and_then(|rule| text_at(rule, &["id"])))
        .unwrap_or("unknown");

    let severity = match text_at(result, &["level"])
        .or_else(|| descriptor.and_then(|rule| text_at(rule, &["defaultConfiguration", "level"])))
    {
        Some(word) => level(word, at)?,
        None => Severity::Warning,
    };

    let message = text_at(result, &["message", "text"])
        .or_else(|| text_at(result, &["message", "markdown"]))
        .or_else(|| {
            let id = text_at(result, &["message", "id"])?;
            text_at(descriptor?, &["messageStrings", id, "text"])
        })
        .ok_or_else(|| fail(at, "the result has no message text"))?;

    let located = result
        .pointer("/locations/0/physicalLocation")
        .and_then(|physical| {
            physical
                .get("artifactLocation")
                .and_then(|location| uri_of(location, run))
                .map(|uri| (physical, uri))
        });
    let (path, range, unplaced) = match located {
        Some((physical, uri)) => {
            let path =
                crate::paths::relative(uri, options.root.as_deref()).map_err(|m| fail(at, m))?;
            let range = match physical.get("region") {
                Some(region_value) => region(region_value, &path, at, converter, false)?,
                None => Range::at(1, 1),
            };
            (path, range, None)
        }
        None => {
            let Some(fallback) = options.fallback_path.as_deref() else {
                return Err(fail(
                    at,
                    "the result has no file (`locations[0].physicalLocation.artifactLocation.uri`): a diagnostic needs a path",
                ));
            };
            let path = crate::paths::relative(fallback, None).map_err(|m| fail(at, m))?;
            let note = format!(
                "the result names no file: it is read at {path}, line 1, column 1 (`fallback_path`)"
            );
            (path, Range::at(1, 1), Some(note))
        }
    };

    let mut diagnostic = Diagnostic::new(rule, severity, path, range, message);
    diagnostic.detail = unplaced;
    diagnostic.docs = descriptor
        .and_then(|rule| text_at(rule, &["helpUri"]))
        .map(str::to_owned);
    if let Some(fixes) = result.get("fixes").and_then(Value::as_array) {
        diagnostic.fix_text = fixes
            .iter()
            .find_map(|fix| text_at(fix, &["description", "text"]))
            .map(str::to_owned);
        for fix in fixes {
            edits(fix, run, options, converter, at, &mut diagnostic.edits)?;
        }
    }
    checked(PARSER, Position::Item(at.to_owned()), diagnostic)
}

fn edits(
    fix: &Value,
    run: &Value,
    options: &Options,
    converter: &Converter<'_>,
    at: &str,
    out: &mut Vec<Edit>,
) -> Result<(), ParseError> {
    let Some(changes) = fix.get("artifactChanges").and_then(Value::as_array) else {
        return Ok(());
    };
    for change in changes {
        let uri = change
            .get("artifactLocation")
            .and_then(|location| uri_of(location, run))
            .ok_or_else(|| fail(at, "a fix has a change with no file"))?;
        let path = crate::paths::relative(uri, options.root.as_deref()).map_err(|m| fail(at, m))?;
        let replacements = change
            .get("replacements")
            .and_then(Value::as_array)
            .ok_or_else(|| fail(at, "a change of a fix has no `replacements`"))?;
        for replacement in replacements {
            let deleted = replacement
                .get("deletedRegion")
                .ok_or_else(|| fail(at, "a replacement has no `deletedRegion`"))?;
            out.push(Edit {
                path: path.clone(),
                range: region(deleted, &path, at, converter, true)?,
                new_text: text_at(replacement, &["insertedContent", "text"])
                    .unwrap_or_default()
                    .to_owned(),
            });
        }
    }
    Ok(())
}
