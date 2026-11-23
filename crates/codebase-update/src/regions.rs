//! The merge of a `regions` file (design/04 sections 4 and 7): the text outside the regions of
//! the layers is the working tree's, each region is merged on its own body.

use std::collections::{BTreeMap, BTreeSet};

use codebase_template::{Region, merge_regions};

use crate::diff::{slice, split_lines};
use crate::merge::{ConflictStyle, FileMerge, LineRange, MergeOptions, three_way};
use crate::outcome::ConflictKind;
use crate::ownership::UpdateOptions;

/// A region of a file: the lines of its markers and what it is called.
struct Found {
    /// The begin line, without its newline: what makes two regions the same.
    key: String,
    id: String,
    begin: usize,
    end: usize,
}

/// The id and the end marker that a begin line announces.
fn begin_of(line: &str) -> Option<(String, String)> {
    let line = line.trim_end_matches(['\n', '\r']);
    if let Some(id) = line.strip_prefix("# >>> codebase:") {
        return Some((id.to_owned(), format!("# <<< codebase:{id}")));
    }
    let rest = line.strip_prefix("<!-- codebase:begin ")?;
    let id = rest.strip_suffix(" -->")?;
    Some((id.to_owned(), "<!-- codebase:end -->".to_owned()))
}

/// The regions of a file, in order. A begin marker with no end marker after it is plain text,
/// and so is a second region with the begin line of an earlier one.
fn find(lines: &[&str]) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    let mut index = 0;
    while let Some(line) = lines.get(index) {
        let region = begin_of(line).and_then(|(id, end_marker)| {
            let end = (index + 1..lines.len()).find(|&candidate| {
                lines
                    .get(candidate)
                    .is_some_and(|text| text.trim_end_matches(['\n', '\r']) == end_marker)
            })?;
            Some(Found {
                key: line.trim_end_matches(['\n', '\r']).to_owned(),
                id,
                begin: index,
                end,
            })
        });
        match region {
            Some(region) => {
                index = region.end + 1;
                if !found.iter().any(|known| known.key == region.key) {
                    found.push(region);
                }
            }
            None => index += 1,
        }
    }
    found
}

struct Known {
    id: String,
    begin_line: String,
    end_line: String,
    body: String,
}

fn known(text: &str) -> BTreeMap<String, Known> {
    let lines = split_lines(text);
    find(&lines)
        .into_iter()
        .map(|region| {
            let begin_line = lines.get(region.begin).copied().unwrap_or_default();
            let end_line = lines.get(region.end).copied().unwrap_or_default();
            (
                region.key,
                Known {
                    id: region.id,
                    begin_line: begin_line.to_owned(),
                    end_line: end_line.to_owned(),
                    body: slice(&lines, region.begin + 1..region.end).concat(),
                },
            )
        })
        .collect()
}

/// The merged file and what needs a decision.
pub(crate) struct RegionsMerge {
    pub(crate) text: String,
    /// One kind and region id per problem, in the order of the file.
    pub(crate) problems: Vec<(ConflictKind, String)>,
    pub(crate) lines: Vec<LineRange>,
    pub(crate) rejected: Option<String>,
}

fn line_count(text: &str) -> usize {
    text.matches('\n').count()
}

fn is_blank(line: &str) -> bool {
    line.trim_end_matches(['\n', '\r']).is_empty()
}

/// Merges `n` into `w` region by region, `o` being what the layers generated before.
pub(crate) fn merge(
    path: &str,
    o: &str,
    w: &str,
    n: &str,
    options: &UpdateOptions<'_>,
) -> RegionsMerge {
    let merge_options = MergeOptions {
        style: options.style,
        yours_label: options.yours_label,
        upstream_label: options.upstream_label,
        path,
    };
    let old = known(o);
    let new = known(n);
    let lines = split_lines(w);
    let working = find(&lines);

    let mut out = String::new();
    let mut result = RegionsMerge {
        text: String::new(),
        problems: Vec::new(),
        lines: Vec::new(),
        rejected: None,
    };
    let mut position = 0;
    for region in &working {
        let (before, after) = (old.get(&region.key), new.get(&region.key));
        if before.is_none() && after.is_none() {
            // A region of another tool, or of a layer this update does not know.
            continue;
        }
        out.push_str(&slice(&lines, position..region.begin).concat());
        position = region.end + 1;
        let begin_line = lines.get(region.begin).copied().unwrap_or_default();
        let end_line = lines.get(region.end).copied().unwrap_or_default();
        let body = slice(&lines, region.begin + 1..region.end).concat();
        let merged = match (before, after) {
            (Some(before), Some(after)) => Some(three_way(
                Some(before.body.as_bytes()),
                Some(body.as_bytes()),
                Some(after.body.as_bytes()),
                &merge_options,
            )),
            (None, Some(after)) if after.body != body => Some(three_way(
                None,
                Some(body.as_bytes()),
                Some(after.body.as_bytes()),
                &merge_options,
            )),
            (Some(before), None) => {
                if before.body == body {
                    // Gone upstream and untouched: gone, and its blank separator with it.
                    if lines.get(position).is_some_and(|line| is_blank(line)) {
                        position += 1;
                    } else if position >= lines.len() && out.ends_with("\n\n") {
                        out.pop();
                    }
                    continue;
                }
                result
                    .problems
                    .push((ConflictKind::RegionDeleted, region.id.clone()));
                if options.style == ConflictStyle::Theirs {
                    continue;
                }
                None
            }
            (None, _) => None,
        };
        out.push_str(begin_line);
        let kind = if before.is_some() {
            ConflictKind::Lines
        } else {
            ConflictKind::Add
        };
        match merged {
            Some(FileMerge::Clean(Some(bytes))) => {
                out.push_str(&String::from_utf8_lossy(&bytes));
            }
            Some(FileMerge::Conflicted(conflicted)) => {
                let first = line_count(&out);
                result
                    .lines
                    .extend(conflicted.conflicts.iter().map(|range| LineRange {
                        start: first + range.start,
                        end: first + range.end,
                    }));
                out.push_str(&conflicted.text);
                if let Some(rejected) = conflicted.rejected {
                    result
                        .rejected
                        .get_or_insert_with(String::new)
                        .push_str(&rejected);
                }
                result.problems.push((kind, region.id.clone()));
            }
            Some(FileMerge::Binary) => {
                out.push_str(&body);
                result
                    .problems
                    .push((ConflictKind::Binary, region.id.clone()));
            }
            Some(
                FileMerge::Clean(None) | FileMerge::DeletedUpstream | FileMerge::DeletedLocally,
            )
            | None => out.push_str(&body),
        }
        out.push_str(end_line);
    }
    out.push_str(&slice(&lines, position..lines.len()).concat());

    let present: BTreeSet<&str> = working.iter().map(|region| region.key.as_str()).collect();
    let mut missing = Vec::new();
    let mut inserted = Vec::new();
    for (key, region) in &new {
        if present.contains(key.as_str()) {
            continue;
        }
        if old.contains_key(key) {
            // The user took the markers away; they are not put back behind their back.
            result
                .problems
                .push((ConflictKind::RegionMissing, region.id.clone()));
            if options.style == ConflictStyle::Theirs {
                missing.push(region);
            }
        } else {
            inserted.push(region);
        }
    }
    let ordered = |regions: Vec<&Known>| -> Vec<Region> {
        let mut regions = regions;
        let position = |region: &Known| n.find(&region.begin_line).unwrap_or(usize::MAX);
        regions.sort_by_key(|region| position(region));
        regions
            .into_iter()
            .map(|region| Region {
                begin: region.begin_line.trim_end_matches(['\n', '\r']).to_owned(),
                end: region.end_line.trim_end_matches(['\n', '\r']).to_owned(),
                body: region.body.clone(),
            })
            .collect()
    };
    inserted.extend(missing);
    let to_add = ordered(inserted);
    if !to_add.is_empty() {
        out = merge_regions(Some(&out), &to_add);
    }
    result.text = out;
    result
}
