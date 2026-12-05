//! A formatter's `--check` diff, or `diff -u` between a file and its formatted version, turned
//! into one diagnostic per hunk, with the exact edits.

use codebase_contract::Severity;
use serde::Deserialize;

use crate::util::{checked, utf8};
use crate::{Diagnostic, Edit, ParseError, Position, Range};

const PARSER: &str = "unified-diff";

/// Which side of a `---`/`+++` pair names the file to edit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// The `---` file: the original (`diff -u file formatted`).
    #[default]
    Old,
    /// The `+++` file.
    New,
}

/// The options of the diff parser.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    /// The rule of the diagnostics: the formatter's name.
    #[serde(default = "default_rule")]
    pub rule: String,
    /// Their severity.
    #[serde(default = "default_severity")]
    pub severity: Severity,
    /// The side of `---`/`+++` that names the file.
    #[serde(default)]
    pub side: Side,
    /// The prefix to strip from an absolute path.
    #[serde(default)]
    pub root: Option<String>,
}

fn default_severity() -> Severity {
    Severity::Warning
}

fn default_rule() -> String {
    "format".to_owned()
}

impl Default for Options {
    fn default() -> Self {
        Self {
            rule: default_rule(),
            severity: default_severity(),
            side: Side::Old,
            root: None,
        }
    }
}

/// Parses a diff.
///
/// Two forms are read: the hunks of `diff -u` (and `git diff`), with `---`/`+++` headers and
/// `@@` lines whose counts say where a hunk ends, and the hunks of `rustfmt --check`
/// (`Diff in <path>:<line>:` or `Diff in <path> at line <line>:`, then lines prefixed by a
/// space, `-` or `+`).
///
/// # Errors
/// [`ParseError`] naming the line that is not part of a diff, or a hunk that is cut short.
pub fn parse(input: &[u8], options: &Options) -> Result<Vec<Diagnostic>, ParseError> {
    let text = utf8(PARSER, input)?;
    let mut lines: Vec<&str> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let mut reader = Reader {
        lines,
        next: 0,
        options,
        file: None,
        out: Vec::new(),
    };
    reader.run()?;
    Ok(reader.out)
}

struct Reader<'a> {
    lines: Vec<&'a str>,
    /// The index of the next line to read.
    next: usize,
    options: &'a Options,
    /// The file named by the last `---`/`+++` pair.
    file: Option<String>,
    out: Vec<Diagnostic>,
}

/// How a hunk says where it ends.
enum Extent {
    /// `@@ -a,b +c,d @@`: the numbers of lines on each side.
    Counted { old: usize, new: usize },
    /// rustfmt: up to the next `Diff in` line.
    Open,
}

fn fail(line: usize, message: impl Into<String>) -> ParseError {
    ParseError::new(PARSER, Position::Line(line), message)
}

impl Reader<'_> {
    fn run(&mut self) -> Result<(), ParseError> {
        while let Some(&line) = self.lines.get(self.next) {
            let number = self.next + 1;
            if line.trim().is_empty() || is_extended_header(line) {
                self.next += 1;
            } else if let Some(rest) = line.strip_prefix("--- ") {
                self.file_header(rest, number)?;
            } else if let Some((path, start)) = rustfmt_header(line) {
                self.next += 1;
                let path = self.path(&path, number)?;
                self.hunk(path, start, Extent::Open, line, number)?;
            } else if let Some((old_start, extent)) = hunk_header(line) {
                let Some(path) = self.file.clone() else {
                    return Err(fail(number, "a hunk with no `---`/`+++` header before it"));
                };
                self.next += 1;
                self.hunk(path, old_start, extent, line, number)?;
            } else {
                return Err(fail(number, format!("not part of a diff: `{line}`")));
            }
        }
        Ok(())
    }

    fn path(&self, raw: &str, number: usize) -> Result<String, ParseError> {
        crate::paths::relative(raw, self.options.root.as_deref()).map_err(|m| fail(number, m))
    }

    fn file_header(&mut self, old: &str, number: usize) -> Result<(), ParseError> {
        let Some(new) = self
            .lines
            .get(self.next + 1)
            .and_then(|line| line.strip_prefix("+++ "))
        else {
            return Err(fail(number + 1, "`---` is not followed by `+++`"));
        };
        let name = |raw: &str| raw.split('\t').next().unwrap_or(raw).trim().to_owned();
        let (mut old, mut new) = (name(old), name(new));
        if old.starts_with("a/") && new.starts_with("b/") {
            old = old.split_off(2);
            new = new.split_off(2);
        }
        let chosen = match (self.options.side, old.as_str(), new.as_str()) {
            (Side::Old, "/dev/null", _) => new,
            (Side::New, _, "/dev/null") => old,
            (Side::Old, _, _) => old,
            (Side::New, _, _) => new,
        };
        self.file = Some(self.path(&chosen, number)?);
        self.next += 2;
        Ok(())
    }

    /// Reads the body of a hunk that starts at `old_start` and turns it into a diagnostic.
    fn hunk(
        &mut self,
        path: String,
        old_start: usize,
        extent: Extent,
        header: &str,
        header_number: usize,
    ) -> Result<(), ParseError> {
        let counted = matches!(extent, Extent::Counted { .. });
        let (mut left_old, mut left_new) = match extent {
            Extent::Counted { old, new } => (old, new),
            Extent::Open => (0, 0),
        };
        let mut body: Vec<&str> = Vec::new();
        let mut state = Changes::new(old_start);
        loop {
            if counted && left_old == 0 && left_new == 0 {
                // A `\ No newline` marker may follow the last line.
                if let Some(&marker) = self.lines.get(self.next).filter(|l| l.starts_with('\\')) {
                    state.no_newline();
                    body.push(marker);
                    self.next += 1;
                }
                break;
            }
            let Some(&line) = self.lines.get(self.next) else {
                if counted {
                    return Err(fail(
                        self.lines.len(),
                        format!("the hunk at line {header_number} is cut short"),
                    ));
                }
                break;
            };
            if !counted && rustfmt_header(line).is_some() {
                break;
            }
            let number = self.next + 1;
            match line.chars().next() {
                Some('\\') => state.no_newline(),
                Some('+') => {
                    state.added(line.get(1..).unwrap_or_default());
                    left_new = left_new.saturating_sub(1);
                }
                Some('-') => {
                    state.removed(line.get(1..).unwrap_or_default());
                    left_old = left_old.saturating_sub(1);
                }
                Some(' ') | None => {
                    state.context();
                    left_old = left_old.saturating_sub(1);
                    left_new = left_new.saturating_sub(1);
                }
                Some(_) => {
                    return Err(if counted {
                        fail(
                            self.lines.len().min(number),
                            format!("the hunk at line {header_number} is cut short by `{line}`"),
                        )
                    } else {
                        fail(number, format!("not part of a hunk: `{line}`"))
                    });
                }
            }
            body.push(line);
            self.next += 1;
        }
        let edits = state.finish(&path);
        let (Some(first), Some(last)) = (edits.first(), edits.last()) else {
            return Ok(());
        };
        let range = Range {
            line: first.range.line,
            column: first.range.column,
            end_line: last.range.end_line,
            end_column: last.range.end_column,
        };
        let message = format!(
            "formatting differs here: {} line(s) removed, {} line(s) added",
            state.removed, state.added
        );
        let mut diagnostic = Diagnostic::new(
            self.options.rule.clone(),
            self.options.severity,
            path,
            range,
            message,
        );
        let mut detail = Vec::new();
        if counted {
            detail.push(header);
        }
        detail.extend(body);
        diagnostic.detail = Some(detail.join("\n"));
        diagnostic.edits = edits;
        self.out
            .push(checked(PARSER, Position::Line(header_number), diagnostic)?);
        Ok(())
    }
}

/// `diff --git`, `index`, modes, renames: lines of a diff that carry nothing for a diagnostic.
fn is_extended_header(line: &str) -> bool {
    [
        "diff ",
        "index ",
        "old mode ",
        "new mode ",
        "deleted file mode ",
        "new file mode ",
        "similarity index ",
        "dissimilarity index ",
        "rename from ",
        "rename to ",
        "copy from ",
        "copy to ",
        "Binary files ",
    ]
    .iter()
    .any(|prefix| line.starts_with(prefix))
}

/// `Diff in <path>:<line>:` or `Diff in <path> at line <line>:`.
fn rustfmt_header(line: &str) -> Option<(String, usize)> {
    let rest = line.strip_prefix("Diff in ")?.strip_suffix(':')?;
    if let Some((path, number)) = rest.rsplit_once(" at line ") {
        return Some((path.to_owned(), number.parse().ok()?));
    }
    let (path, number) = rest.rsplit_once(':')?;
    Some((path.to_owned(), number.parse().ok()?))
}

/// `@@ -a[,b] +c[,d] @@`: the first old line and the counts.
fn hunk_header(line: &str) -> Option<(usize, Extent)> {
    let rest = line.strip_prefix("@@ -")?;
    let (ranges, _) = rest.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let pair = |text: &str| -> Option<(usize, usize)> {
        match text.split_once(',') {
            Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
            None => Some((text.parse().ok()?, 1)),
        }
    };
    let (old_start, old_count) = pair(old)?;
    let (_, new_count) = pair(new)?;
    // A hunk of zero old lines names the line it comes after.
    let start = if old_count == 0 {
        old_start + 1
    } else {
        old_start
    };
    Some((
        start,
        Extent::Counted {
            old: old_count,
            new: new_count,
        },
    ))
}

/// The groups of changes of a hunk, as edits.
struct Changes {
    /// The old line the next line read is, 1-based.
    old: usize,
    removed: usize,
    added: usize,
    group: Option<Group>,
    done: Vec<Group>,
    last_was_added: bool,
}

struct Group {
    start: usize,
    removed: usize,
    new_text: String,
}

impl Changes {
    fn new(old_start: usize) -> Self {
        Self {
            old: old_start,
            removed: 0,
            added: 0,
            group: None,
            done: Vec::new(),
            last_was_added: false,
        }
    }

    fn group(&mut self) -> &mut Group {
        let start = self.old;
        self.group.get_or_insert_with(|| Group {
            start,
            removed: 0,
            new_text: String::new(),
        })
    }

    fn removed(&mut self, _text: &str) {
        self.group().removed += 1;
        self.removed += 1;
        self.old += 1;
        self.last_was_added = false;
    }

    fn added(&mut self, text: &str) {
        let group = self.group();
        group.new_text.push_str(text);
        group.new_text.push('\n');
        self.added += 1;
        self.last_was_added = true;
    }

    fn context(&mut self) {
        if let Some(group) = self.group.take() {
            self.done.push(group);
        }
        self.old += 1;
        self.last_was_added = false;
    }

    /// `\ No newline at end of file` after an added line: the new text has none either.
    fn no_newline(&mut self) {
        if self.last_was_added {
            if let Some(group) = self.group.as_mut() {
                group.new_text.pop();
            }
        }
    }

    fn finish(&mut self, path: &str) -> Vec<Edit> {
        if let Some(group) = self.group.take() {
            self.done.push(group);
        }
        self.done
            .iter()
            .map(|group| Edit {
                path: path.to_owned(),
                range: Range::at(u32::try_from(group.start).unwrap_or(u32::MAX), 1).to(
                    u32::try_from(group.start + group.removed).unwrap_or(u32::MAX),
                    1,
                ),
                new_text: group.new_text.clone(),
            })
            .collect()
    }
}
