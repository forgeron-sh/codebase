//! Rewriting the references of `extends` in `codebase.toml` (design/04 section 5.2, DEC-0048).
//!
//! An update moves a layer to another tag: the entry of `extends` that names it changes its
//! reference, and nothing else in the file does. The edit is made on the text, at the span
//! `toml_edit` reports for the string, so comments, spacing, the quoting and the other
//! entries stay byte for byte.

use toml_edit::{Document, Item, Value};

use crate::error::{Result, TemplateError, codes};

/// One entry of `extends` to move to another reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReferenceChange {
    /// The source as `extends` writes it today, with its old reference.
    pub source: String,
    /// The old reference, the part after the last `@`.
    pub from: String,
    /// The new reference.
    pub to: String,
}

/// The text with the references changed, and the sources of `changes` that no entry of
/// `extends` has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewritten {
    pub text: String,
    pub missing: Vec<String>,
}

fn unreadable(what: String) -> TemplateError {
    TemplateError::new(
        codes::EXTENDS,
        what,
        "an update changes the reference of each layer in `extends`, in place",
        "fix `codebase.toml`, then run the update again",
    )
}

/// Changes the reference of every entry of `extends` that is one of `changes`.
///
/// # Errors
///
/// The text is not TOML, or `extends` is not an array (`CBK-0418`).
pub fn rewrite_extends(text: &str, changes: &[ReferenceChange]) -> Result<Rewritten> {
    let document = Document::parse(text)
        .map_err(|error| unreadable(format!("`codebase.toml` is not valid TOML: {error}")))?;
    let Some(item) = document.get("extends") else {
        return Ok(Rewritten {
            text: text.to_owned(),
            missing: changes.iter().map(|c| c.source.clone()).collect(),
        });
    };
    let Item::Value(Value::Array(array)) = item else {
        return Err(unreadable("`extends` is not an array".to_owned()));
    };
    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let mut missing = Vec::new();
    for change in changes {
        let found = array.iter().find_map(|value| match value {
            Value::String(formatted) if formatted.value() == &change.source => {
                formatted.span().and_then(|span| {
                    // The text as written, not as toml_edit would write it again.
                    let raw = text.get(span.clone())?.to_owned();
                    Some((span, raw))
                })
            }
            Value::String(_)
            | Value::Integer(_)
            | Value::Float(_)
            | Value::Boolean(_)
            | Value::Datetime(_)
            | Value::Array(_)
            | Value::InlineTable(_) => None,
        });
        let Some((span, repr)) = found else {
            missing.push(change.source.clone());
            continue;
        };
        let old = format!("@{}", change.from);
        let new = format!("@{}", change.to);
        // The reference is the end of the string: right before the closing quote.
        let edited = repr
            .rfind(&old)
            .filter(|at| {
                repr.get(at + old.len()..)
                    .is_some_and(|rest| rest.len() == 1)
            })
            .and_then(|at| {
                let mut out = repr.get(..at)?.to_owned();
                out.push_str(&new);
                out.push_str(repr.get(at + old.len()..)?);
                Some(out)
            });
        match edited {
            Some(edited) => edits.push((span, edited)),
            None => missing.push(change.source.clone()),
        }
    }
    edits.sort_by_key(|(span, _)| span.start);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (span, replacement) in edits {
        out.push_str(text.get(cursor..span.start).unwrap_or(""));
        out.push_str(&replacement);
        cursor = span.end;
    }
    out.push_str(text.get(cursor..).unwrap_or(""));
    Ok(Rewritten { text: out, missing })
}

#[cfg(test)]
mod tests {
    use super::{ReferenceChange, rewrite_extends};

    fn change(source: &str, from: &str, to: &str) -> ReferenceChange {
        ReferenceChange {
            source: source.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
        }
    }

    #[test]
    fn only_the_reference_of_the_named_entry_changes() {
        let text = "# the contract\nschema = 1\nextends = [\n  \"gh:acme/policy//layers/base@v1.0.0\", # base\n  'git:/x//layers/kit@v1.0.0',\n]\n";
        let done = rewrite_extends(
            text,
            &[change(
                "gh:acme/policy//layers/base@v1.0.0",
                "v1.0.0",
                "v1.1.0",
            )],
        );
        assert_eq!(
            done.map(|d| (d.text, d.missing)).ok(),
            Some((text.replace("base@v1.0.0", "base@v1.1.0"), Vec::new()))
        );
    }

    #[test]
    fn a_source_that_is_not_there_is_reported() {
        let done = rewrite_extends(
            "extends = [\"path:/x\"]\n",
            &[change("git:/y@v1", "v1", "v2")],
        );
        assert_eq!(
            done.ok().map(|d| (d.text, d.missing)),
            Some((
                "extends = [\"path:/x\"]\n".to_owned(),
                vec!["git:/y@v1".to_owned()]
            ))
        );
    }

    #[test]
    fn a_basic_string_with_escapes_keeps_them() {
        let text = "extends = [\"git:C:\\\\p//layers/base@v1\"]\n";
        let done = rewrite_extends(text, &[change("git:C:\\p//layers/base@v1", "v1", "v2")]);
        assert_eq!(done.ok().map(|d| d.text), Some(text.replace("@v1", "@v2")));
    }

    #[test]
    fn a_literal_string_keeps_its_quotes() {
        let done = rewrite_extends(
            "extends = ['git:C:\\p//layers/base@v1']\n",
            &[change("git:C:\\p//layers/base@v1", "v1", "v2")],
        );
        assert_eq!(
            done.ok().map(|d| d.text),
            Some("extends = ['git:C:\\p//layers/base@v2']\n".to_owned())
        );
    }
}
