//! Line diffs: the changes between two texts, and unified diffs in git's format.
//!
//! The diff is Myers' (DEC-0051, `imara-diff`), with the hunks slid down and merged the way
//! git does when its indent heuristic is off, so the changes are the ones `git diff
//! --diff-algorithm=myers --no-indent-heuristic` finds. A line is its text with its newline: a
//! last line without a newline differs from the same line with one.

use std::ops::Range;

use imara_diff::{Algorithm, Diff, InternedInput};

/// Lines of context around a change in a unified diff (`-U3`).
const CONTEXT: usize = 3;

/// The longest text git puts after a hunk header, in bytes.
const HEADING_LIMIT: usize = 80;

/// One change: the lines `old` of the first text became the lines `new` of the second.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) old: Range<usize>,
    pub(crate) new: Range<usize>,
}

/// The lines of a text, each with its newline (the last one may have none).
pub(crate) fn split_lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// The lines `range` of `lines`, or none when the range is not inside it.
pub(crate) fn slice<'a, 'b>(lines: &'b [&'a str], range: Range<usize>) -> &'b [&'a str] {
    lines.get(range).unwrap_or_default()
}

fn index(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// The changes that turn `old` into `new`, in order.
pub(crate) fn changes(old: &str, new: &str) -> Vec<Change> {
    let input = InternedInput::new(old, new);
    let mut diff = Diff::compute(Algorithm::Myers, &input);
    diff.postprocess_no_heuristic(&input);
    diff.hunks()
        .map(|hunk| Change {
            old: index(hunk.before.start)..index(hunk.before.end),
            new: index(hunk.after.start)..index(hunk.after.end),
        })
        .collect()
}

/// The unified diff (`-U3`) from `old` to `new`, with the headers `--- old_name` and
/// `+++ new_name`; empty when the texts are the same. The hunks are git's: `@@ -a,b +c,d @@`,
/// the nearest line above a hunk that starts with a letter, `_` or `$` after it (git's
/// default heading), and `\ No newline at end of file` after a last line without a newline.
#[must_use]
pub fn unified_diff(old_name: &str, new_name: &str, old: &str, new: &str) -> String {
    let old_lines = split_lines(old);
    let new_lines = split_lines(new);
    render(
        &old_lines,
        &new_lines,
        &changes(old, new),
        old_name,
        new_name,
    )
}

/// Renders the given changes (all of them, or the rejected ones of a merge) as a unified diff.
pub(crate) fn render(
    old: &[&str],
    new: &[&str],
    changes: &[Change],
    old_name: &str,
    new_name: &str,
) -> String {
    if changes.is_empty() {
        return String::new();
    }
    let mut out = format!("--- {old_name}\n+++ {new_name}\n");
    let mut group: Vec<&Change> = Vec::new();
    for change in changes {
        let joins = group
            .last()
            .is_none_or(|last| change.old.start.saturating_sub(last.old.end) <= 2 * CONTEXT);
        if !joins {
            hunk(&mut out, old, new, &group);
            group.clear();
        }
        group.push(change);
    }
    hunk(&mut out, old, new, &group);
    out
}

fn hunk(out: &mut String, old: &[&str], new: &[&str], group: &[&Change]) {
    let (Some(first), Some(last)) = (group.first(), group.last()) else {
        return;
    };
    let old_start = first.old.start.saturating_sub(CONTEXT);
    let old_end = (last.old.end + CONTEXT).min(old.len());
    let new_start = first
        .new
        .start
        .saturating_sub(first.old.start.saturating_sub(old_start));
    let new_end = last.new.end + old_end.saturating_sub(last.old.end);

    out.push_str(&format!(
        "@@ -{} +{} @@",
        range_text(old_start, old_end.saturating_sub(old_start)),
        range_text(new_start, new_end.saturating_sub(new_start))
    ));
    if let Some(heading) = heading(old, old_start) {
        out.push(' ');
        out.push_str(&heading);
    }
    out.push('\n');

    let mut position = old_start;
    for change in group {
        for line in slice(old, position..change.old.start) {
            emit(out, ' ', line);
        }
        for line in slice(old, change.old.clone()) {
            emit(out, '-', line);
        }
        for line in slice(new, change.new.clone()) {
            emit(out, '+', line);
        }
        position = change.old.end;
    }
    for line in slice(old, position..old_end) {
        emit(out, ' ', line);
    }
}

/// `start,count` of a hunk header: lines are numbered from 1, an empty range names the line
/// before it, and a count of 1 is left out.
fn range_text(start: usize, count: usize) -> String {
    match count {
        0 => format!("{start},0"),
        1 => format!("{}", start + 1),
        _ => format!("{},{count}", start + 1),
    }
}

/// Git's default heading: the last line before the hunk that starts with a letter, `_` or
/// `$`, cut to 80 bytes without its trailing white space.
fn heading(old: &[&str], hunk_start: usize) -> Option<String> {
    let lines = old.get(..hunk_start)?;
    let line = lines.iter().rev().find(|line| {
        line.bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_' || byte == b'$')
    })?;
    let cut = line.floor_char_boundary(HEADING_LIMIT);
    let text = line
        .get(..cut)?
        .trim_end_matches(|c: char| c.is_ascii_whitespace() || c == '\u{b}');
    Some(text.to_owned())
}

fn emit(out: &mut String, sign: char, line: &str) {
    out.push(sign);
    out.push_str(line);
    if !line.ends_with('\n') {
        out.push_str("\n\\ No newline at end of file\n");
    }
}
