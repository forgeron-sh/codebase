//! The brief of an agent: `.codebase/update/GUIDE.md` (design/04 section 5.6, MIS-0016).
//!
//! The guide is a pure function of the state: no disk, no clock, no environment. Everything it
//! shows is in `state.json`, so the same state gives the same bytes on every system, and the
//! guide can be golden-tested. The text is UTF-8 with LF line ends, paths use `/`, and nothing
//! in it names the machine.

use std::collections::BTreeSet;

use crate::diff::unified_diff;
use crate::state::{Blob, ConflictState, LayerState, PathState, STATE_DIR, State, Versions};

/// The first line of every guide.
pub const GUIDE_HEADER: &str = "<!-- codebase-update-guide/1 -->";

/// The longest diff of the local side a guide shows, in lines.
const DIFF_LINES: usize = 200;

/// `text` as inline code, with a delimiter that the text cannot end.
fn code(text: &str) -> String {
    let longest = longest_run(text, '`');
    let ticks = "`".repeat(longest + 1);
    let pad = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{ticks}{pad}{text}{pad}{ticks}")
}

fn longest_run(text: &str, wanted: char) -> usize {
    let mut longest = 0;
    let mut current = 0;
    for c in text.chars() {
        if c == wanted {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }
    longest
}

/// A fenced block: the fence is longer than any run of backticks inside.
fn fenced(info: &str, text: &str) -> String {
    let fence = "`".repeat(longest_run(text, '`').max(2) + 1);
    let body = text.strip_suffix('\n').unwrap_or(text);
    if body.is_empty() {
        format!("{fence}{info}\n{fence}\n")
    } else {
        format!("{fence}{info}\n{body}\n{fence}\n")
    }
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("{count} {word}")
    } else {
        format!("{count} {word}s")
    }
}

/// `line 7`, `lines 5-9, 20-22`.
fn lines_text(conflict: &ConflictState) -> String {
    let parts: Vec<String> = conflict
        .lines
        .iter()
        .map(|span| {
            if span.end <= span.start {
                span.start.to_string()
            } else {
                format!("{}-{}", span.start, span.end)
            }
        })
        .collect();
    let single = matches!(conflict.lines.as_slice(), [one] if one.end <= one.start);
    format!(
        "{} {}",
        if single { "line" } else { "lines" },
        parts.join(", ")
    )
}

fn layer_range(layer: &LayerState) -> String {
    if layer.from == layer.to {
        format!("{} {} (unchanged)", layer.name, layer.from)
    } else {
        format!("{} {} → {}", layer.name, layer.from, layer.to)
    }
}

fn ownership_text(ownership: &str) -> String {
    let what = match ownership {
        "managed" => "Codebase owns the whole file, your edits are merged with the new version",
        "regions" => "Codebase owns the marked regions of the file, the text outside them is yours",
        "seeded" => {
            "created once and then yours, only the keys that layers patch into it are merged"
        }
        "patch" => "Codebase owns some keys of the file, the rest of the file is yours",
        other => return code(other),
    };
    format!("{} ({what})", code(ownership))
}

fn kind_text(conflict: &ConflictState) -> String {
    match conflict.kind.as_str() {
        "lines" => "both sides changed the same lines.".to_owned(),
        "keys" if conflict.keys.len() > 1 => "both sides changed the same keys.".to_owned(),
        "keys" => "both sides changed the same key.".to_owned(),
        "binary" => "binary file changed on both sides.".to_owned(),
        "add" => "both sides created the file, with different content.".to_owned(),
        "deleted-upstream" => "edited here, removed upstream.".to_owned(),
        "deleted-locally" => "removed here, changed upstream.".to_owned(),
        "no-base" => "no base: the base could not be reproduced, `CBK-0412`.".to_owned(),
        "ownership-changed" => "a layer changed the ownership of the file.".to_owned(),
        "region-deleted" => "a region that upstream removed was edited here.".to_owned(),
        "region-missing" => "the markers of a region of the layers are missing here.".to_owned(),
        "unreadable" => "the file cannot be read as the format its layers patch.".to_owned(),
        other => other.to_owned(),
    }
}

fn names(items: &[String]) -> String {
    let parts: Vec<String> = items.iter().map(|item| code(item)).collect();
    parts.join(", ")
}

/// The text of a version, `None` when it is not text.
fn text_of(blob: &Blob) -> Option<String> {
    let bytes = blob.bytes()?;
    if bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn version_path(path: &str, side: &str) -> String {
    code(&format!("{STATE_DIR}/conflicts/{path}/{side}"))
}

fn why_upstream(state: &State, conflict: &ConflictState, out: &mut String) {
    out.push_str("#### Why upstream changed\n\n");
    if conflict.layers.is_empty() {
        out.push_str(
            "The layers that produce this file are not recorded, so there is no changelog to show.\n\n",
        );
        return;
    }
    for name in &conflict.layers {
        let Some(layer) = state.layers.iter().find(|layer| &layer.name == name) else {
            out.push_str(&format!(
                "The layer {} is not part of this update.\n\n",
                code(name)
            ));
            continue;
        };
        match &layer.changelog {
            None => out.push_str(&format!(
                "The layer {} has no changelog.\n\n",
                code(&layer.name)
            )),
            Some(_) if layer.from == layer.to => out.push_str(&format!(
                "The layer {} did not change version ({}).\n\n",
                code(&layer.name),
                layer.from
            )),
            Some(text) if text.trim().is_empty() => out.push_str(&format!(
                "The changelog of the layer {} has no section from {} to {}.\n\n",
                code(&layer.name),
                layer.from,
                layer.to
            )),
            Some(text) => {
                out.push_str(&format!(
                    "Changelog of the layer {}, {} → {}:\n\n",
                    code(&layer.name),
                    layer.from,
                    layer.to
                ));
                out.push_str(&fenced("markdown", text));
                out.push('\n');
            }
        }
    }
}

fn local_change(path: &str, conflict: &ConflictState, out: &mut String) {
    out.push_str("#### What your side changed\n\n");
    let Some(versions) = &conflict.versions else {
        out.push_str("The versions of this file are not recorded in this state.\n\n");
        return;
    };
    let Some(yours) = &versions.yours else {
        out.push_str("You removed this file before the update.\n\n");
        return;
    };
    let Some(base) = &versions.base else {
        if conflict.kind == "no-base" {
            out.push_str("No diff: the base could not be reproduced (`CBK-0412`), so there is nothing to compare your file with. Compare `yours` with `upstream`.\n\n");
        } else {
            out.push_str("No diff: the file did not exist in the old render.\n\n");
        }
        return;
    };
    let (Some(old), Some(new)) = (text_of(base), text_of(yours)) else {
        out.push_str("Binary file: no text diff.\n\n");
        return;
    };
    let diff = unified_diff(
        &format!("base/{path}"),
        &format!("yours/{path}"),
        &old,
        &new,
    );
    if diff.is_empty() {
        out.push_str("Nothing: your file is the same as the old render.\n\n");
        return;
    }
    out.push_str("From the old render to your file:\n\n");
    let lines: Vec<&str> = diff.lines().collect();
    let shown: Vec<&str> = lines.iter().copied().take(DIFF_LINES).collect();
    out.push_str(&fenced("diff", &(shown.join("\n") + "\n")));
    let cut = lines.len().saturating_sub(shown.len());
    if cut > 0 {
        out.push_str(&format!(
            "\n({cut} more lines: the whole files are in the versions below.)\n"
        ));
    }
    out.push('\n');
}

fn versions_list(path: &str, conflict: &ConflictState, out: &mut String) {
    out.push_str("#### Versions\n\n");
    let Some(versions) = &conflict.versions else {
        out.push_str(
            "Not recorded in this state: no copy of this file is under `.codebase/update/conflicts/`.\n\n",
        );
        return;
    };
    let Versions {
        base,
        yours,
        upstream,
    } = versions;
    let line = |label: &str, what: &str, side: &str, present: bool, absent: &str| {
        if present {
            format!("- {label} ({what}): {}\n", version_path(path, side))
        } else {
            format!("- {label} ({what}): absent, {absent}\n")
        }
    };
    let base_absent = if conflict.kind == "no-base" {
        "the base could not be reproduced (`CBK-0412`)"
    } else {
        "the file did not exist in the old render"
    };
    out.push_str(&line(
        "base",
        "the old render",
        "base",
        base.is_some(),
        base_absent,
    ));
    out.push_str(&line(
        "yours",
        "your file before the update",
        "yours",
        yours.is_some(),
        "you removed the file",
    ));
    out.push_str(&line(
        "upstream",
        "the new render",
        "upstream",
        upstream.is_some(),
        "upstream removed the file",
    ));
    out.push('\n');
}

fn how_to_resolve(conflict: &ConflictState, path: &str, out: &mut String) {
    let text = match conflict.kind.as_str() {
        "lines" | "add" => "In each marked block keep what you want from both sides, then delete the marker lines of the block.".to_owned(),
        "region-deleted" => "Upstream removed the region that you edited. Keep your text if it still matters, or delete it, then delete the marker lines.".to_owned(),
        "region-missing" => "The begin and end markers of the region are missing from your file. Put them back around the region's text (see the upstream version), keeping your changes inside it, then delete the marker lines.".to_owned(),
        "keys" => "The file holds no marker: it keeps your value for each key. Set each key to the value you want (yours, upstream's or a mix).".to_owned(),
        "binary" => format!(
            "A binary file cannot be merged. The file is as it was before the update. Keep it, or take the upstream one by copying {} over it.",
            version_path(path, "upstream")
        ),
        "deleted-upstream" => "Upstream removed this file and you edited it. Keep your file, or delete it.".to_owned(),
        "deleted-locally" => "You removed this file and upstream changed it. Keep it removed, or take the upstream version.".to_owned(),
        "no-base" => "Compare `yours` with `upstream` by hand. Keep your customisations and take the upstream changes that are needed; the file is left as it was.".to_owned(),
        "ownership-changed" => "A layer changed who owns this file. Compare `yours` with `upstream` and decide which text the file keeps.".to_owned(),
        "unreadable" => "The file is not valid in the format its layers patch. Fix its syntax, then compare the keys the layers patch with `upstream`.".to_owned(),
        _ => "Compare `yours` with `upstream` and decide which text the file keeps.".to_owned(),
    };
    out.push_str("#### To resolve\n\n");
    out.push_str(&text);
    out.push_str("\n\n");
}

fn conflict_section(state: &State, path: &str, out: &mut String) {
    out.push_str(&format!("### {}\n\n", code(path)));
    let entry: Option<&PathState> = state.path(path);
    let Some(conflict) = entry.and_then(|entry| entry.conflict.as_ref()) else {
        out.push_str("No detail of this conflict is recorded in this state.\n\n");
        return;
    };
    let ownership = entry.map_or("", |entry| entry.ownership.as_str());
    out.push_str(&format!("- Ownership: {}.\n", ownership_text(ownership)));
    out.push_str(&format!("- Conflict: {}\n", kind_text(conflict)));
    if conflict.layers.is_empty() {
        out.push_str("- Layers: not recorded.\n");
    } else {
        out.push_str(&format!("- Layers: {}.\n", names(&conflict.layers)));
    }
    if !conflict.regions.is_empty() {
        out.push_str(&format!("- Regions: {}.\n", names(&conflict.regions)));
    }
    if !conflict.lines.is_empty() {
        out.push_str(&format!(
            "- Where: {} of {}, between {} (your text) and {} (the upstream text), with `=======` between the two.\n",
            lines_text(conflict),
            code(path),
            code(&format!("<<<<<<< {}", state.markers.yours)),
            code(&format!(">>>>>>> {} <layer>@<version>", state.markers.upstream)),
        ));
    }
    if !conflict.keys.is_empty() {
        out.push_str("- Keys changed on both sides:\n");
        for key in &conflict.keys {
            match conflict.values.iter().find(|values| &values.key == key) {
                Some(values) => {
                    let show = |value: &Option<String>| {
                        value.as_deref().map_or_else(|| "absent".to_owned(), code)
                    };
                    out.push_str(&format!(
                        "  - {}: yours {}, upstream {}\n",
                        code(key),
                        show(&values.yours),
                        show(&values.upstream)
                    ));
                }
                None => out.push_str(&format!("  - {}\n", code(key))),
            }
        }
    }
    let sidecars: Vec<String> = state
        .sidecars
        .iter()
        .filter(|name| {
            name.strip_prefix(path)
                .is_some_and(|rest| rest == ".rej" || rest == ".upstream")
        })
        .cloned()
        .collect();
    if !sidecars.is_empty() {
        out.push_str(&format!("- Sidecars to delete: {}.\n", names(&sidecars)));
    }
    out.push('\n');
    why_upstream(state, conflict, out);
    local_change(path, conflict, out);
    versions_list(path, conflict, out);
    how_to_resolve(conflict, path, out);
}

fn finding_lines(state: &State, out: &mut String) {
    out.push_str("## Findings to fix\n\n");
    out.push_str("`codebase update --continue` ran `codebase check` and it found errors. Fix them in the files listed under \"Files to edit\", then run `codebase update --continue` again.\n\n");
    for finding in &state.findings {
        let place = match (&finding.path, finding.line) {
            (Some(path), Some(line)) => code(&format!("{path}:{line}")),
            (Some(path), None) => code(path),
            (None, _) => "no file".to_owned(),
        };
        out.push_str(&format!(
            "- {place} {} ({}): {}\n  Fix: {}\n",
            code(&finding.rule),
            finding.code,
            finding.message,
            finding.fix
        ));
    }
    out.push('\n');
}

/// The text of `GUIDE.md` for a pending update: a pure function of the state.
#[must_use]
pub fn guide(state: &State) -> String {
    let mut out = String::new();
    out.push_str(GUIDE_HEADER);
    out.push_str("\n# Update guide\n\n");
    out.push_str("An update of the layers of this repository stopped on conflicts. Read this guide to the end, resolve the conflicts with your own tools, then finish with `codebase update --continue`.\n\n");

    out.push_str("## Goal\n\n");
    let layers: Vec<String> = state
        .layers
        .iter()
        .map(|layer| code(&layer_range(layer)))
        .collect();
    out.push_str(&format!("Update the layers: {}.\n\n", layers.join(", ")));
    out.push_str("Keep the intent of the local changes and take the upstream changes that are needed. End with `codebase check` green: `codebase update --continue` runs it.\n\n");
    if !state.findings.is_empty() {
        out.push_str("`codebase update --continue` already ran and stopped on findings: see \"Findings to fix\".\n\n");
    }

    out.push_str("## Files to edit\n\n");
    out.push_str("These are the only files you may change, one path per line:\n\n");
    let allowed: BTreeSet<&str> = state.allowed.iter().map(String::as_str).collect();
    let listed: Vec<&str> = allowed.into_iter().collect();
    out.push_str(&fenced(
        "text",
        &if listed.is_empty() {
            String::new()
        } else {
            listed.join("\n") + "\n"
        },
    ));
    out.push('\n');

    let conflicts: BTreeSet<&str> = state.conflicts.iter().map(String::as_str).collect();
    if !conflicts.is_empty() {
        out.push_str("## Conflicts\n\n");
        out.push_str(&format!(
            "{}, in the order of the paths. A file that no longer holds a conflict marker is already resolved.\n\n",
            plural(conflicts.len(), "conflict")
        ));
        for path in conflicts {
            conflict_section(state, path, &mut out);
        }
    }

    if !state.migrations.is_empty() {
        out.push_str("## Migrations that ran\n\n");
        out.push_str("These steps of the layers' migrations already changed files. Leave those files as they are unless a conflict or a finding asks otherwise.\n\n");
        let mut steps: Vec<_> = state.migrations.iter().collect();
        steps.sort_by(|a, b| (&a.path, &a.origin, &a.what).cmp(&(&b.path, &b.origin, &b.what)));
        for step in steps {
            out.push_str(&format!(
                "- {} (migration {})\n",
                code(&step.what),
                code(&step.origin)
            ));
        }
        out.push('\n');
    }

    if !state.findings.is_empty() {
        finding_lines(state, &mut out);
    }

    out.push_str("## Rules of resolution\n\n");
    out.push_str("- Edit only the files listed under \"Files to edit\".\n");
    out.push_str("- Never touch a `seeded` file that is not listed: it is yours, the update does not change it.\n");
    out.push_str("- Keep the local customisation, unless the upstream change is a required fix (the changelog says so, or `codebase check` fails without it).\n");
    out.push_str("- Do not edit `codebase.lock`, `.codebase/answers.toml`, the `extends` of `codebase.toml` or anything under `.codebase/update/`: `codebase update --continue` writes the first three.\n");
    out.push_str("- Remove every conflict marker (`<<<<<<< yours`, the `=======` between the sides, `>>>>>>> upstream ...`) and delete every `.rej` and `.upstream` file next to a conflicted file.\n\n");

    out.push_str("## How to finish\n\n");
    out.push_str("1. Edit the files listed under \"Files to edit\" with your own tools.\n");
    out.push_str("2. Run `codebase update --continue`. It checks that no marker and no sidecar is left and that nothing outside those files changed, moves the repository to the new versions, then runs `codebase check`.\n");
    out.push_str("3. If it prints findings, the update is not finished: fix them in the files it then allows, run `codebase update --handoff` again to get a guide that lists them, then run `codebase update --continue` again.\n");
    out.push_str("4. `codebase update --status --json` says what is left to resolve and which files are allowed.\n");
    out.push_str(
        "5. `codebase update --abort` undoes everything and puts the repository back as it was.\n",
    );
    out
}
