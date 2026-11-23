//! The three-way text merge (design/04 sections 5.2 and 5.3, DEC-0014, DEC-0051).
//!
//! [`three_way`] decides, for one file, whether a merge is needed at all (the file-level cases
//! of `design/04` 5.2) and calls [`diff3_merge`] for the line-level merge. Both are pure
//! functions of their inputs: the same bytes in, the same bytes out, on every system.
//!
//! The merge is git's `merge-file` as users know it, measured against it by the differential
//! test: two changes of the same lines conflict, and so do two changes that touch (the last
//! line of one is next to the first line of the other); an identical change on both sides is
//! taken once; then each conflict is refined line by line (lines both sides share at its
//! edges leave the conflict) and conflicts at most three lines apart, or apart by lines with
//! no letter or digit, are joined. Written from that behaviour, not copied from git.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::diff::{Change, changes, render, slice, split_lines};

/// What to do with the hunks that conflict (`--conflict` of `codebase update`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictStyle {
    /// Both versions in the text, between git's markers.
    Markers,
    /// The text keeps yours; the upstream hunks that did not apply come back as a unified
    /// diff in [`Merged::rejected`].
    Rej,
    /// The text keeps yours.
    Ours,
    /// The text takes upstream's.
    Theirs,
}

/// How to merge, and what to call the sides.
#[derive(Clone, Copy, Debug)]
pub struct MergeOptions<'a> {
    pub style: ConflictStyle,
    /// The label after `<<<<<<<`, for example `yours`.
    pub yours_label: &'a str,
    /// The label after `>>>>>>>`, for example `upstream base@3.3.0`.
    pub upstream_label: &'a str,
    /// The path of the file, for the headers `--- a/<path>` and `+++ b/<path>` of the
    /// rejected hunks.
    pub path: &'a str,
}

/// Lines `start` to `end` of the merged text, numbered from 1, both included. A range with
/// `end` one less than `start` holds no line (a hunk resolved to nothing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineRange {
    pub start: usize,
    pub end: usize,
}

/// The result of a line-level merge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merged {
    /// The merged text.
    pub text: String,
    /// One range per conflict. With [`ConflictStyle::Markers`] it covers the marker lines too;
    /// with the other styles it is the lines the chosen side put in the text.
    pub conflicts: Vec<LineRange>,
    /// With [`ConflictStyle::Rej`] and at least one conflict: the upstream hunks that conflict,
    /// as a unified diff from the base to upstream.
    pub rejected: Option<String>,
}

/// The result of merging one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileMerge {
    /// No conflict: the content to write, or `None` when the file must not exist.
    Clean(Option<Vec<u8>>),
    /// The texts merge with conflicts, in the style asked for.
    Conflicted(Merged),
    /// Both sides changed a file that is not UTF-8 text, or has a NUL byte: no markers, the
    /// caller decides what to write.
    Binary,
    /// Yours edited the file, upstream deleted it.
    DeletedUpstream,
    /// Yours deleted the file, upstream edited it.
    DeletedLocally,
}

/// Merges one file: `base` is what the layers generated last time (`o`), `yours` the working
/// tree (`w`), `upstream` what they generate now (`n`); `None` is a file that does not exist.
#[must_use]
pub fn three_way(
    base: Option<&[u8]>,
    yours: Option<&[u8]>,
    upstream: Option<&[u8]>,
    options: &MergeOptions<'_>,
) -> FileMerge {
    if yours == base {
        return FileMerge::Clean(upstream.map(<[u8]>::to_vec));
    }
    if upstream == base || yours == upstream {
        return FileMerge::Clean(yours.map(<[u8]>::to_vec));
    }
    match (base, yours, upstream) {
        (Some(_), None, _) => FileMerge::DeletedLocally,
        (Some(_), _, None) => FileMerge::DeletedUpstream,
        (_, Some(yours), Some(upstream)) => {
            let base = base.unwrap_or_default();
            match (as_text(base), as_text(yours), as_text(upstream)) {
                (Some(base), Some(yours), Some(upstream)) => {
                    let merged = diff3_merge(base, yours, upstream, options);
                    if merged.conflicts.is_empty() {
                        FileMerge::Clean(Some(merged.text.into_bytes()))
                    } else {
                        FileMerge::Conflicted(merged)
                    }
                }
                _ => FileMerge::Binary,
            }
        }
        // The other shapes have `yours == base` or `yours == upstream`, handled above.
        (None, _, _) => FileMerge::Clean(yours.map(<[u8]>::to_vec)),
    }
}

fn as_text(bytes: &[u8]) -> Option<&str> {
    if bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

/// The line-level merge of three texts. When `yours` is in CRLF and `base` and `upstream`
/// are in LF (a working tree checked out with `core.autocrlf`), `yours` is merged as LF and
/// the result is written back in CRLF; any other mix of endings is merged as it is.
#[must_use]
pub fn diff3_merge(base: &str, yours: &str, upstream: &str, options: &MergeOptions<'_>) -> Merged {
    let crlf = yours.contains("\r\n")
        && yours.matches("\r\n").count() == yours.matches('\n').count()
        && !base.contains("\r\n")
        && !upstream.contains("\r\n");
    if !crlf {
        return merge_lines(base, yours, upstream, options);
    }
    let mut merged = merge_lines(base, &yours.replace("\r\n", "\n"), upstream, options);
    merged.text = merged.text.replace('\n', "\r\n");
    merged
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Taken from yours: a change of yours alone, or the same change on both sides.
    Yours,
    /// Taken from upstream: a change of upstream alone.
    Upstream,
    Conflict,
}

/// A stretch of the merge: the lines `yours` of the working tree and `upstream` of the new
/// text, which stand in the same place. For a conflict, `rejected` holds the indexes of the
/// changes of upstream (base to upstream) that it covers.
#[derive(Clone, Debug)]
struct Record {
    kind: Kind,
    yours: Range<usize>,
    upstream: Range<usize>,
    rejected: Range<usize>,
}

fn shift(position: usize, delta: isize) -> usize {
    position.checked_add_signed(delta).unwrap_or(0)
}

fn delta(changes: &[Change]) -> isize {
    changes
        .iter()
        .map(|change| {
            let new = isize::try_from(change.new.len()).unwrap_or(0);
            let old = isize::try_from(change.old.len()).unwrap_or(0);
            new - old
        })
        .sum()
}

/// Whether a line holds a letter or a digit (git looks at ASCII only).
fn has_alphanumeric(line: &str) -> bool {
    line.bytes().any(|byte| byte.is_ascii_alphanumeric())
}

/// Walks the changes of both sides in the order of the base and cuts the base into records.
fn records(
    yours_lines: &[&str],
    upstream_lines: &[&str],
    ours: &[Change],
    theirs: &[Change],
) -> Vec<Record> {
    let mut records = Vec::new();
    let (mut i, mut j) = (0, 0);
    // How far each side has moved from the base so far, in lines.
    let (mut yours_delta, mut upstream_delta) = (0isize, 0isize);
    let nothing = 0..0;
    loop {
        let (x, y) = (ours.get(i), theirs.get(j));
        match (x, y) {
            (None, None) => break,
            (Some(x), Some(y)) if x.old.end >= y.old.start && y.old.end >= x.old.start => {
                let same = x.old == y.old
                    && slice(yours_lines, x.new.clone()) == slice(upstream_lines, y.new.clone());
                if same {
                    records.push(Record {
                        kind: Kind::Yours,
                        yours: x.new.clone(),
                        upstream: y.new.clone(),
                        rejected: nothing.clone(),
                    });
                    yours_delta += delta(ours.get(i..=i).unwrap_or_default());
                    upstream_delta += delta(theirs.get(j..=j).unwrap_or_default());
                    i += 1;
                    j += 1;
                    continue;
                }
                // A conflict: grow the stretch of the base while a change of either side
                // overlaps or touches it.
                let start = x.old.start.min(y.old.start);
                let mut end = x.old.end.max(y.old.end);
                let (mut next_i, mut next_j) = (i + 1, j + 1);
                loop {
                    let mut grown = false;
                    if let Some(change) = ours.get(next_i)
                        && change.old.start <= end
                    {
                        end = end.max(change.old.end);
                        next_i += 1;
                        grown = true;
                    }
                    if let Some(change) = theirs.get(next_j)
                        && change.old.start <= end
                    {
                        end = end.max(change.old.end);
                        next_j += 1;
                        grown = true;
                    }
                    if !grown {
                        break;
                    }
                }
                let yours_after = yours_delta + delta(ours.get(i..next_i).unwrap_or_default());
                let upstream_after =
                    upstream_delta + delta(theirs.get(j..next_j).unwrap_or_default());
                records.push(Record {
                    kind: Kind::Conflict,
                    yours: shift(start, yours_delta)..shift(end, yours_after),
                    upstream: shift(start, upstream_delta)..shift(end, upstream_after),
                    rejected: j..next_j,
                });
                yours_delta = yours_after;
                upstream_delta = upstream_after;
                i = next_i;
                j = next_j;
            }
            (Some(x), Some(y)) if x.old.end < y.old.start => {
                records.push(Record {
                    kind: Kind::Yours,
                    yours: x.new.clone(),
                    upstream: shift(x.old.start, upstream_delta)..shift(x.old.end, upstream_delta),
                    rejected: nothing.clone(),
                });
                yours_delta += delta(ours.get(i..=i).unwrap_or_default());
                i += 1;
            }
            (Some(x), None) => {
                records.push(Record {
                    kind: Kind::Yours,
                    yours: x.new.clone(),
                    upstream: shift(x.old.start, upstream_delta)..shift(x.old.end, upstream_delta),
                    rejected: nothing.clone(),
                });
                yours_delta += delta(ours.get(i..=i).unwrap_or_default());
                i += 1;
            }
            (_, Some(y)) => {
                records.push(Record {
                    kind: Kind::Upstream,
                    yours: shift(y.old.start, yours_delta)..shift(y.old.end, yours_delta),
                    upstream: y.new.clone(),
                    rejected: nothing.clone(),
                });
                upstream_delta += delta(theirs.get(j..=j).unwrap_or_default());
                j += 1;
            }
        }
    }
    records
}

/// Splits each conflict where the two sides share lines: only the stretches that differ stay
/// in conflict.
fn refine(records: Vec<Record>, yours_lines: &[&str], upstream_lines: &[&str]) -> Vec<Record> {
    let mut refined = Vec::new();
    for record in records {
        if record.kind != Kind::Conflict {
            refined.push(record);
            continue;
        }
        let yours = slice(yours_lines, record.yours.clone()).concat();
        let upstream = slice(upstream_lines, record.upstream.clone()).concat();
        for change in changes(&yours, &upstream) {
            refined.push(Record {
                kind: Kind::Conflict,
                yours: record.yours.start + change.old.start..record.yours.start + change.old.end,
                upstream: record.upstream.start + change.new.start
                    ..record.upstream.start + change.new.end,
                rejected: record.rejected.clone(),
            });
        }
    }
    refined
}

/// Joins two conflicts that follow each other when at most three lines, or only lines with no
/// letter and no digit, separate them.
fn join(records: Vec<Record>, yours_lines: &[&str]) -> Vec<Record> {
    let mut joined: Vec<Record> = Vec::new();
    for record in records {
        if let Some(last) = joined.last_mut()
            && last.kind == Kind::Conflict
            && record.kind == Kind::Conflict
        {
            let between = slice(yours_lines, last.yours.end..record.yours.start);
            if between.len() <= 3 || !between.iter().any(|line| has_alphanumeric(line)) {
                last.yours.end = record.yours.end;
                last.upstream.end = record.upstream.end;
                last.rejected = last.rejected.start.min(record.rejected.start)
                    ..last.rejected.end.max(record.rejected.end);
                continue;
            }
        }
        joined.push(record);
    }
    joined
}

struct Output {
    text: String,
    lines: usize,
}

impl Output {
    fn push_lines(&mut self, lines: &[&str]) {
        for line in lines {
            self.text.push_str(line);
        }
        self.lines += lines.len();
    }

    fn end_line(&mut self) {
        if !self.text.ends_with('\n') {
            self.text.push('\n');
        }
    }

    fn marker(&mut self, text: &str) {
        self.text.push_str(text);
        self.text.push('\n');
        self.lines += 1;
    }
}

fn merge_lines(base: &str, yours: &str, upstream: &str, options: &MergeOptions<'_>) -> Merged {
    let base_lines = split_lines(base);
    let yours_lines = split_lines(yours);
    let upstream_lines = split_lines(upstream);
    let ours = changes(base, yours);
    let theirs = changes(base, upstream);

    let records = records(&yours_lines, &upstream_lines, &ours, &theirs);
    let records = join(refine(records, &yours_lines, &upstream_lines), &yours_lines);

    let mut out = Output {
        text: String::new(),
        lines: 0,
    };
    let mut conflicts = Vec::new();
    let mut rejected = BTreeSet::new();
    let mut position = 0;
    for record in &records {
        out.push_lines(slice(&yours_lines, position..record.yours.start));
        match record.kind {
            Kind::Yours => out.push_lines(slice(&yours_lines, record.yours.clone())),
            Kind::Upstream => out.push_lines(slice(&upstream_lines, record.upstream.clone())),
            Kind::Conflict => {
                rejected.extend(record.rejected.clone());
                let mine = slice(&yours_lines, record.yours.clone());
                let theirs = slice(&upstream_lines, record.upstream.clone());
                let first = out.lines + 1;
                match options.style {
                    ConflictStyle::Markers => {
                        out.marker(&format!("<<<<<<< {}", options.yours_label));
                        out.push_lines(mine);
                        out.end_line();
                        out.marker("=======");
                        out.push_lines(theirs);
                        out.end_line();
                        out.marker(&format!(">>>>>>> {}", options.upstream_label));
                    }
                    ConflictStyle::Rej | ConflictStyle::Ours => out.push_lines(mine),
                    ConflictStyle::Theirs => out.push_lines(theirs),
                }
                conflicts.push(LineRange {
                    start: first,
                    end: out.lines,
                });
            }
        }
        position = record.yours.end;
    }
    out.push_lines(slice(&yours_lines, position..yours_lines.len()));

    let rejected = if options.style == ConflictStyle::Rej && !rejected.is_empty() {
        let kept: Vec<Change> = rejected
            .iter()
            .filter_map(|index| theirs.get(*index).cloned())
            .collect();
        Some(render(
            &base_lines,
            &upstream_lines,
            &kept,
            &format!("a/{}", options.path),
            &format!("b/{}", options.path),
        ))
    } else {
        None
    };
    Merged {
        text: out.text,
        conflicts,
        rejected,
    }
}
