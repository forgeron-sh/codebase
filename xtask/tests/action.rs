//! MIS-0062: `action.yml`, the composite action `forgeron-sh/codebase` (`setup-codebase`), and the
//! job `action` of `.github/workflows/ci.yml` that uses it (`docs/ci.md`, "The Action").
//!
//! The action installs the pinned release of `codebase` with its SHA-256, sets `CODEBASE_HOME`,
//! restores the task cache, saves it on a push to the default branch only, and runs a workflow
//! as checks. Each rule below is shown failing on an edited copy of the committed file, and the
//! install script is run for real against a fake release served from a scratch directory (a
//! `curl` first on the `PATH`, as `crates/codebase/tests/ci_install.rs` does).
//!
//! No YAML dependency: the file must be in the small block-style subset of
//! `release_workflow.rs` (unquoted keys, no flow collection, anchor, alias, tag, merge key,
//! folded scalar or tab); the reader below turns it into `path = value` leaves.

use std::fs;
use std::path::Path;

const ASSET: &str = "codebase-x86_64-unknown-linux-musl";

fn repo_file(path: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path))
        .unwrap_or_default()
}

fn committed() -> String {
    repo_file("action.yml")
}

/// One leaf of the workflow: its path (`jobs.build.steps.0.uses`) and its value. A block
/// scalar (`run: |`) is one leaf whose value is its lines; a key that opens a block is a leaf
/// whose value is empty.
#[derive(Debug)]
struct Leaf {
    path: String,
    value: String,
}

fn key_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

fn spaces(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// The problems of a scalar value outside a block scalar.
fn value_problems(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    if value.starts_with(['{', '[', '&', '*', '!', '>', '%', '@', '`']) {
        out.push(format!("a value outside the subset: {value}"));
    }
    if let Some(inside) = value.strip_prefix('"') {
        match inside.strip_suffix('"') {
            Some(text) if !text.contains('"') && !text.contains('\\') => {}
            _ => out.push(format!("a double-quoted value that is not simple: {value}")),
        }
    } else if value.starts_with('\'') {
        out.push(format!("a single-quoted value: {value}"));
    } else if value.contains(" #") && !value.contains("@") {
        // A comment after a value is allowed only after a pinned action (`@<sha> # v4.2.2`).
        out.push(format!("a comment after a value: {value}"));
    }
    out
}

/// A literal block scalar being read: its leaf, the column of its key, and the indent of its
/// content once known (from the indentation indicator, or from its first line that is not
/// empty).
struct Scalar {
    leaf: Leaf,
    key_indent: usize,
    content: Option<usize>,
}

/// The header of a literal block scalar: `|`, then at most one chomping indicator (`-` or `+`)
/// and at most one indentation indicator (`1` to `9`), in either order. `Some` with the
/// indentation indicator, if any; `None` for any other value.
fn block_header(value: &str) -> Option<Option<usize>> {
    let rest = value.strip_prefix('|')?;
    let mut chomping = false;
    let mut indentation = None;
    for c in rest.chars() {
        match c {
            '-' | '+' if !chomping => chomping = true,
            '1'..='9' if indentation.is_none() => {
                indentation = c.to_digit(10).and_then(|d| usize::try_from(d).ok());
            }
            _ => return None,
        }
    }
    Some(indentation)
}

/// Reads the workflow into leaves, and the problems of every line outside the subset.
fn read(text: &str) -> (Vec<Leaf>, Vec<String>) {
    let mut leaves = Vec::new();
    let mut problems = Vec::new();
    if text.contains('\r') || text.contains('\t') {
        problems.push("a carriage return or a tab".to_owned());
    }
    // (indent of the key, segment), and the next index of each sequence by its path.
    let mut stack: Vec<(usize, String)> = Vec::new();
    let mut counters: std::collections::BTreeMap<String, usize> = Default::default();
    // The block scalar being read.
    let mut scalar: Option<Scalar> = None;
    for (number, line) in text.lines().enumerate() {
        let number = number + 1;
        let indent = spaces(line);
        if let Some(block) = scalar.as_mut() {
            // YAML's rule: the content is indented by the indicator from the key's column, or,
            // with no indicator, as its first line that is not empty, which is deeper than the
            // key; empty lines belong to it, and the first line less indented ends it.
            if line.trim().is_empty() {
                block.leaf.value.push('\n');
                continue;
            }
            let content = *block
                .content
                .get_or_insert(indent.max(block.key_indent + 1));
            if indent >= content {
                block.leaf.value.push_str(line.trim_start());
                block.leaf.value.push('\n');
                continue;
            }
            if indent > block.key_indent {
                problems.push(format!(
                    "line {number}: a line of a block scalar less indented than its content"
                ));
            }
            if let Some(block) = scalar.take() {
                leaves.push(block.leaf);
            }
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed == "---" || trimmed == "..." {
            problems.push(format!("line {number}: a document marker"));
            continue;
        }
        let (dash, content, key_indent) = match trimmed.strip_prefix("- ") {
            Some(rest) => (true, rest.trim_start(), indent + 2),
            None => (false, trimmed, indent),
        };
        while stack.last().is_some_and(|(at, _)| *at >= indent) {
            stack.pop();
        }
        let parent: Vec<&str> = stack.iter().map(|(_, s)| s.as_str()).collect();
        let parent = parent.join(".");
        let mut base = parent.clone();
        if dash {
            if stack.is_empty() {
                problems.push(format!("line {number}: a sequence at the top"));
            }
            let counter = counters.entry(parent.clone()).or_insert(0);
            let index = counter.to_string();
            *counter += 1;
            base = if parent.is_empty() {
                index.clone()
            } else {
                format!("{parent}.{index}")
            };
            stack.push((indent, index));
        }
        let colon = content
            .find(": ")
            .or_else(|| content.ends_with(':').then(|| content.len() - 1));
        let Some(at) = colon else {
            if dash {
                problems.extend(
                    value_problems(content)
                        .into_iter()
                        .map(|p| format!("line {number}: {p}")),
                );
                leaves.push(Leaf {
                    path: base,
                    value: content.to_owned(),
                });
            } else {
                problems.push(format!("line {number}: not `key: value`: {trimmed}"));
            }
            continue;
        };
        let key = content.get(..at).unwrap_or_default();
        let value = content.get(at + 1..).unwrap_or_default().trim();
        if key.is_empty() || !key.chars().all(key_char) {
            problems.push(format!("line {number}: a key outside the subset: {key}"));
            continue;
        }
        let path = if base.is_empty() {
            key.to_owned()
        } else {
            format!("{base}.{key}")
        };
        if value.is_empty() {
            // A key that opens a block is a leaf too, with an empty value: an empty mapping
            // (`workflow_dispatch:`) is a key like any other.
            leaves.push(Leaf {
                path,
                value: String::new(),
            });
            stack.push((key_indent, key.to_owned()));
        } else if let Some(indicator) = block_header(value) {
            scalar = Some(Scalar {
                leaf: Leaf {
                    path,
                    value: String::new(),
                },
                key_indent,
                content: indicator.map(|m| key_indent + m),
            });
        } else {
            problems.extend(
                value_problems(value)
                    .into_iter()
                    .map(|p| format!("line {number}: {p}")),
            );
            leaves.push(Leaf {
                path,
                value: value.to_owned(),
            });
        }
    }
    if let Some(block) = scalar.take() {
        leaves.push(block.leaf);
    }
    (leaves, problems)
}

fn values<'a>(leaves: &'a [Leaf], path: &str) -> Vec<&'a str> {
    leaves
        .iter()
        .filter(|leaf| leaf.path == path)
        .map(|leaf| leaf.value.as_str())
        .collect()
}

/// The leaves under `prefix.` (the prefix removed).
fn under<'a>(leaves: &'a [Leaf], prefix: &str) -> Vec<(&'a str, &'a str)> {
    let prefix = format!("{prefix}.");
    leaves
        .iter()
        .filter_map(|leaf| {
            leaf.path
                .strip_prefix(&prefix)
                .map(|rest| (rest, leaf.value.as_str()))
        })
        .collect()
}

fn pinned(action: &str) -> bool {
    let action = action.split(" #").next().unwrap_or_default().trim();
    let Some((name, version)) = action.split_once('@') else {
        return false;
    };
    let parts: Vec<&str> = name.split('/').collect();
    parts.len() >= 2
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| key_char(c) || c == '.'))
        && version.len() == 40
        && version
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A value without its double quotes.
fn unquoted(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(value)
}

/// The index of the step whose `id` is `id`.
fn step_index(leaves: &[Leaf], id: &str) -> Option<usize> {
    leaves.iter().find_map(|leaf| {
        let rest = leaf.path.strip_prefix("runs.steps.")?;
        let (index, key) = rest.split_once('.')?;
        (key == "id" && leaf.value == id)
            .then(|| index.parse().ok())
            .flatten()
    })
}

/// The value of `key` of step `index` (one value, or `None`).
fn step_value<'a>(leaves: &'a [Leaf], index: usize, key: &str) -> Option<&'a str> {
    let found = values(leaves, &format!("runs.steps.{index}.{key}"));
    (found.len() == 1).then(|| found.first().copied()).flatten()
}

const KEY: &str =
    "codebase-${{ runner.os }}-${{ hashFiles('codebase.lock', 'tools/**') }}-${{ github.sha }}";
const RESTORE_KEYS: &str = "codebase-${{ runner.os }}-${{ hashFiles('codebase.lock', 'tools/**') }}-\ncodebase-${{ runner.os }}-\n";
const CACHE_PATH: &str = "${{ steps.install.outputs.home }}/cache";
const SAVE_IF: &str = "${{ always() && steps.install.outcome == 'success' && inputs.cache == 'true' && inputs.run != '' && steps.restore.outputs.cache-hit != 'true' && github.event_name == 'push' && github.ref == format('refs/heads/{0}', github.event.repository.default_branch) }}";
const TAG_PATTERN: &str = "^[A-Za-z0-9][A-Za-z0-9._+-]*$";

/// Every problem of the text of the action.
fn problems(text: &str) -> Vec<String> {
    let (leaves, mut out) = read(text);

    let mut top: Vec<&str> = leaves
        .iter()
        .filter_map(|leaf| leaf.path.split('.').next())
        .collect();
    top.dedup();
    if top != ["name", "description", "inputs", "outputs", "runs"] {
        out.push(format!("the top-level keys are not as expected: {top:?}"));
    }
    if values(&leaves, "name") != ["setup-codebase"] {
        out.push("the action is not named `setup-codebase`".to_owned());
    }
    if values(&leaves, "runs.using") != ["composite"] {
        out.push("the action is not `runs.using: composite`".to_owned());
    }

    // The inputs and their defaults.
    let defaults = [
        ("version", "v0.2.0"),
        ("sha256", ""),
        ("cache", "true"),
        ("run", ""),
        ("report", "true"),
        ("working-directory", "."),
        ("token", "${{ github.token }}"),
    ];
    let mut names: Vec<&str> = under(&leaves, "inputs")
        .iter()
        .filter_map(|(path, _)| path.split('.').next())
        .collect();
    names.dedup();
    let wanted: Vec<&str> = defaults.iter().map(|(name, _)| *name).collect();
    if names != wanted {
        out.push(format!("the inputs are not {wanted:?}: {names:?}"));
    }
    for (name, default) in defaults {
        let found = values(&leaves, &format!("inputs.{name}.default"));
        if found.len() != 1 || found.iter().any(|v| unquoted(v) != default) {
            out.push(format!(
                "the default of the input `{name}` is not `{default}`"
            ));
        }
    }

    // The outputs.
    let mut outputs: Vec<&str> = under(&leaves, "outputs")
        .iter()
        .filter_map(|(path, _)| path.split('.').next())
        .collect();
    outputs.dedup();
    if outputs != ["version", "cache-hit", "cache-key", "home"] {
        out.push(format!("the outputs are not as expected: {outputs:?}"));
    }
    for (name, value) in [
        ("version", "${{ steps.install.outputs.version }}"),
        ("cache-hit", "${{ steps.restore.outputs.cache-hit }}"),
        (
            "cache-key",
            "${{ steps.restore.outputs.cache-primary-key }}",
        ),
        ("home", "${{ steps.install.outputs.home }}"),
    ] {
        if values(&leaves, &format!("outputs.{name}.value")) != [value] {
            out.push(format!("the output `{name}` is not `{value}`"));
        }
    }

    // Actions: pinned by a commit, `actions/cache/restore` and `actions/cache/save` only.
    for leaf in &leaves {
        if leaf.path.split('.').next_back() == Some("uses") {
            if !pinned(&leaf.value) {
                out.push(format!("an action not pinned by a commit: {}", leaf.value));
            }
            let name = leaf.value.split('@').next().unwrap_or_default();
            if name != "actions/cache/restore" && name != "actions/cache/save" {
                out.push(format!(
                    "an action other than actions/cache: {}",
                    leaf.value
                ));
            }
        }
    }

    // Every script: bash, and no expression inside (an input reaches a script through `env:`).
    for leaf in &leaves {
        if leaf.path.starts_with("runs.steps.") && leaf.path.ends_with(".run") {
            for bad in ["${{", "inputs.", "github.event", "github.token"] {
                if leaf.value.contains(bad) {
                    out.push(format!("`{bad}` inside the script {}", leaf.path));
                }
            }
            let shell = leaf.path.replace(".run", ".shell");
            if values(&leaves, &shell) != ["bash"] {
                out.push(format!(
                    "the script {} does not run under `bash`",
                    leaf.path
                ));
            }
        }
    }

    let install = step_index(&leaves, "install");
    let restore = step_index(&leaves, "restore");
    let run = step_index(&leaves, "run");
    let save = step_index(&leaves, "save");
    let (Some(install), Some(restore), Some(run), Some(save)) = (install, restore, run, save)
    else {
        out.push(format!(
            "the steps `install`, `restore`, `run` and `save` are not all there: {install:?} {restore:?} {run:?} {save:?}"
        ));
        return out;
    };
    if !(install < restore && restore < run && run < save) {
        out.push("the steps are not install, restore, run, save in this order".to_owned());
    }
    if leaves
        .iter()
        .filter(|l| l.path.starts_with("runs.steps.") && l.path.ends_with(".id"))
        .count()
        != 4
    {
        out.push("the action has other steps than install, restore, run and save".to_owned());
    }

    // install
    let env = |index: usize, name: &str| step_value(&leaves, index, &format!("env.{name}"));
    if env(install, "CODEBASE_VERSION") != Some("${{ inputs.version }}") {
        out.push("`CODEBASE_VERSION` is not the input `version`".to_owned());
    }
    if env(install, "CODEBASE_SHA256") != Some("${{ inputs.sha256 }}") {
        out.push("`CODEBASE_SHA256` is not the input `sha256`".to_owned());
    }
    let script = step_value(&leaves, install, "run").unwrap_or_default();
    for (needle, why) in [
        (TAG_PATTERN, "the tag pattern"),
        ("--proto '=https'", "https only"),
        (ASSET, "the asset"),
        ("sha256sum", "the hash"),
        ("GITHUB_PATH", "the PATH"),
        ("GITHUB_ENV", "CODEBASE_HOME"),
        ("RUNNER_OS", "the system check"),
    ] {
        if !script.contains(needle) {
            out.push(format!("the install script lacks {why}: `{needle}`"));
        }
    }
    if script.contains("http://") || script.contains("RUNNER_TEMP/.codebase") {
        out.push("the install script uses http or a home under RUNNER_TEMP".to_owned());
    }
    let order = [TAG_PATTERN, "curl", "sha256sum", ">> \"$GITHUB_PATH\""];
    let at: Vec<Option<usize>> = order.iter().map(|n| script.find(n)).collect();
    if at.iter().any(Option::is_none) || at.windows(2).any(|w| w.first() >= w.get(1)) {
        out.push(
            "the install script does not check the tag, then download, then hash, then add to the PATH"
                .to_owned(),
        );
    }

    // restore
    let uses = |index: usize| step_value(&leaves, index, "uses").unwrap_or_default();
    if !uses(restore).starts_with("actions/cache/restore@") {
        out.push("`restore` is not `actions/cache/restore`".to_owned());
    }
    if !uses(save).starts_with("actions/cache/save@") {
        out.push("`save` is not `actions/cache/save`".to_owned());
    }
    if step_value(&leaves, restore, "if") != Some("${{ inputs.cache == 'true' }}") {
        out.push("`restore` does not run on `cache: true` only".to_owned());
    }
    for (name, index) in [("restore", restore), ("save", save)] {
        if step_value(&leaves, index, "with.path") != Some(CACHE_PATH) {
            out.push(format!(
                "`{name}` does not cache `$CODEBASE_HOME/cache` alone"
            ));
        }
        if step_value(&leaves, index, "with.key") != Some(KEY) {
            out.push(format!("the key of `{name}` is not the coarse key"));
        }
    }
    if step_value(&leaves, restore, "with.restore-keys").map(str::trim_end)
        != Some(RESTORE_KEYS.trim_end())
    {
        out.push("the `restore-keys` are not the two prefixes".to_owned());
    }
    if step_value(&leaves, save, "with.restore-keys").is_some() {
        out.push("`save` has restore-keys".to_owned());
    }

    // save: the default branch only, never a pull request.
    if step_value(&leaves, save, "if") != Some(SAVE_IF) {
        out.push(format!("the condition of `save` is not `{SAVE_IF}`"));
    }
    for step in 0..=save {
        if step != save
            && step_value(&leaves, step, "uses")
                .is_some_and(|u| u.starts_with("actions/cache/save"))
        {
            out.push("a second save step".to_owned());
        }
    }
    if text.contains("pull_request") {
        out.push("`pull_request` is named in the action".to_owned());
    }

    // run: the token goes to this step only, as `GITHUB_TOKEN`.
    if step_value(&leaves, run, "if") != Some("${{ inputs.run != '' }}") {
        out.push("`run` does not run when the input `run` is not empty only".to_owned());
    }
    if step_value(&leaves, run, "working-directory") != Some("${{ inputs.working-directory }}") {
        out.push("`run` does not use the input `working-directory`".to_owned());
    }
    if env(run, "GITHUB_TOKEN") != Some("${{ inputs.token }}") {
        out.push("`GITHUB_TOKEN` of `run` is not the input `token`".to_owned());
    }
    if env(run, "CODEBASE_TARGETS") != Some("${{ inputs.run }}")
        || env(run, "CODEBASE_REPORT") != Some("${{ inputs.report }}")
    {
        out.push("the targets and the report do not reach `run` through `env`".to_owned());
    }
    for leaf in &leaves {
        let path = &leaf.path;
        let mentions = leaf.value.contains("inputs.token")
            || leaf.value.contains("github.token")
            || leaf.value.to_lowercase().contains("secrets")
            || path.ends_with(".GITHUB_TOKEN");
        let allowed = *path == format!("runs.steps.{run}.env.GITHUB_TOKEN")
            || *path == "inputs.token.default";
        if mentions && !allowed {
            out.push(format!("the token is named at {path}"));
        }
    }
    let script = step_value(&leaves, run, "run").unwrap_or_default();
    if !script.contains("--report-md \"$GITHUB_STEP_SUMMARY\" --checks github") {
        out.push(
            "`run` does not add `--report-md \"$GITHUB_STEP_SUMMARY\" --checks github`".to_owned(),
        );
    }
    if script.contains("--no-cache") || script.contains("--cache") {
        out.push("`run` decides the cache flags itself".to_owned());
    }
    out
}

#[test]
fn the_committed_action_passes() {
    let text = committed();
    assert!(!text.is_empty(), "action.yml is missing");
    assert_eq!(problems(&text), Vec::<String>::new());
}

fn fails_with(text: &str, needle: &str) {
    let found = problems(text);
    assert!(
        found.iter().any(|p| p.contains(needle)),
        "expected a problem with `{needle}`: {found:?}"
    );
}

fn replaced(from: &str, to: &str) -> String {
    let text = committed();
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1)
}

#[test]
fn an_action_that_is_not_composite_fails() {
    fails_with(&replaced("using: composite", "using: node20"), "composite");
}

#[test]
fn an_action_not_pinned_by_a_commit_or_a_third_party_one_fails() {
    let text = committed();
    let pin = "1bd1e32a3bdc45362d1e726936510720a7c30a57";
    assert!(text.contains(pin));
    fails_with(&text.replace(pin, "v4"), "not pinned by a commit");
    fails_with(
        &text.replacen("actions/cache/restore@", "actions/checkout@", 1),
        "other than actions/cache",
    );
}

#[test]
fn an_expression_in_a_script_fails() {
    let text = committed();
    fails_with(
        &text.replacen(
            "set -euo pipefail\n",
            "set -euo pipefail\n          echo ${{ inputs.version }}\n",
            1,
        ),
        "inside the script",
    );
    fails_with(
        &text.replacen(
            "set -euo pipefail\n",
            "set -euo pipefail\n          echo ${{ github.event.pull_request.title }}\n",
            1,
        ),
        "github.event",
    );
}

#[test]
fn a_script_not_under_bash_fails() {
    fails_with(
        &replaced("shell: bash", "shell: sh"),
        "does not run under `bash`",
    );
}

#[test]
fn a_weaker_tag_check_fails() {
    fails_with(
        &replaced(TAG_PATTERN, "^[A-Za-z0-9._+/-]*$"),
        "the tag pattern",
    );
    fails_with(
        &replaced("--proto '=https'", "--proto '=https,http'"),
        "https only",
    );
    fails_with(&replaced("--proto '=https'", "--silent"), "https only");
}

#[test]
fn the_save_on_a_pull_request_or_another_ref_fails() {
    let text = committed();
    fails_with(
        &text.replacen(
            "github.event_name == 'push' && ",
            "github.event_name != 'issues' && ",
            1,
        ),
        "the condition of `save`",
    );
    fails_with(
        &text.replacen(
            " && github.ref == format('refs/heads/{0}', github.event.repository.default_branch)",
            "",
            1,
        ),
        "the condition of `save`",
    );
    fails_with(
        &text.replacen(
            "github.event_name == 'push'",
            "github.event_name == 'pull_request'",
            1,
        ),
        "the condition of `save`",
    );
    fails_with(
        &text.replacen("steps.restore.outputs.cache-hit != 'true' && ", "", 1),
        "the condition of `save`",
    );
    fails_with(
        &text.replacen("always() && ", "", 1),
        "the condition of `save`",
    );
}

#[test]
fn another_key_or_restore_keys_or_path_fail() {
    let text = committed();
    fails_with(
        &text.replacen("-${{ github.sha }}", "", 1),
        "is not the coarse key",
    );
    fails_with(
        &text.replacen(
            "hashFiles('codebase.lock', 'tools/**')",
            "hashFiles('**')",
            1,
        ),
        "is not the coarse key",
    );
    fails_with(
        &text.replacen("          codebase-${{ runner.os }}-\n", "", 1),
        "restore-keys",
    );
    fails_with(
        &text.replacen("/cache\n", "\n", 1),
        "does not cache `$CODEBASE_HOME/cache` alone",
    );
    fails_with(
        &text.replacen(
            "if: ${{ inputs.cache == 'true' }}",
            "if: ${{ always() }}",
            1,
        ),
        "`restore` does not run on `cache: true` only",
    );
}

#[test]
fn the_token_anywhere_but_the_running_step_fails() {
    let text = committed();
    fails_with(
        &text.replacen(
            "CODEBASE_SHA256: ${{ inputs.sha256 }}",
            "CODEBASE_SHA256: ${{ inputs.sha256 }}\n          GITHUB_TOKEN: ${{ inputs.token }}",
            1,
        ),
        "the token is named at",
    );
    fails_with(
        &text.replacen(
            "GITHUB_TOKEN: ${{ inputs.token }}",
            "GITHUB_TOKEN: ${{ github.token }}",
            1,
        ),
        "`GITHUB_TOKEN` of `run` is not the input `token`",
    );
    fails_with(
        &text.replacen(
            "CODEBASE_REPORT: ${{ inputs.report }}",
            "CODEBASE_REPORT: ${{ inputs.report }}\n        PAT: ${{ secrets.PAT }}",
            1,
        ),
        "the token is named at",
    );
}

#[test]
fn a_run_that_decides_the_cache_or_skips_the_report_fails() {
    fails_with(
        &replaced("--checks github", "--checks github --no-cache"),
        "cache flags",
    );
    fails_with(&replaced("--checks github", "--plain"), "--checks github");
}

/// The text of the job `action` of `ci.yml`, as a workflow of its own (`jobs:` and the job).
fn action_job() -> String {
    let ci = repo_file(".github/workflows/ci.yml");
    let mut job = String::from("jobs:\n");
    let mut inside = false;
    for line in ci.lines() {
        if line == "  action:" {
            inside = true;
        } else if inside
            && spaces(line) <= 2
            && !line.trim().is_empty()
            && !line.trim_start().starts_with('#')
        {
            break;
        }
        if inside {
            job.push_str(line);
            job.push('\n');
        }
    }
    job
}

/// Every problem of the job `action` of `ci.yml`.
fn job_problems(job: &str) -> Vec<String> {
    let (leaves, mut out) = read(job);
    let get = |path: &str| values(&leaves, &format!("jobs.action.{path}"));
    if get("needs") != ["scope"] {
        out.push("the job does not need `scope`".to_owned());
    }
    if get("if") != ["${{ !cancelled() && needs.scope.outputs.mode != 'reduced' }}"] {
        out.push("the job is not skipped when `scope` says `reduced`".to_owned());
    }
    let timeout = get("timeout-minutes");
    if timeout.len() != 1
        || timeout
            .iter()
            .any(|t| t.parse::<u32>().map_or(true, |m| m == 0 || m > 30))
    {
        out.push("the job has no timeout of 30 minutes or less".to_owned());
    }
    let permissions: Vec<String> = under(&leaves, "jobs.action.permissions")
        .iter()
        .map(|(path, value)| format!("{path}={value}"))
        .collect();
    if permissions != ["contents=read", "checks=write"] {
        out.push(format!(
            "the permissions are not contents read, checks write: {permissions:?}"
        ));
    }
    if get("runs-on") != ["ubuntu-24.04"] {
        out.push("the job does not run on ubuntu-24.04".to_owned());
    }
    let uses: Vec<&str> = leaves
        .iter()
        .filter(|l| l.path.starts_with("jobs.action.steps.") && l.path.ends_with(".uses"))
        .map(|l| l.value.as_str())
        .collect();
    if uses.len() != 2
        || uses
            .first()
            .is_none_or(|u| !u.starts_with("actions/checkout@") || !pinned(u))
        || uses.get(1) != Some(&"./")
    {
        out.push(format!(
            "the steps do not use a pinned checkout, then `./`: {uses:?}"
        ));
    }
    let checkout_before = leaves
        .iter()
        .position(|l| l.value.starts_with("actions/checkout@"))
        < leaves.iter().position(|l| l.value == "./");
    if !checkout_before {
        out.push("the action is used before the checkout".to_owned());
    }
    let local = leaves
        .iter()
        .find(|l| l.value == "./")
        .map(|l| l.path.trim_end_matches(".uses").to_owned());
    let local = local.unwrap_or_default();
    let with = |key: &str| values(&leaves, &format!("{local}.with.{key}"));
    if with("run") != ["check"] {
        out.push("the action does not run `check`".to_owned());
    }
    if with("version").iter().any(|_| true) {
        out.push("the job names a version: it uses the default".to_owned());
    }
    if with("working-directory") != ["${{ runner.temp }}/checks-report"] {
        out.push("the action does not run in the copy of the fixture".to_owned());
    }
    let id = values(&leaves, &format!("{local}.id"));
    if id != ["setup"] {
        out.push("the action step has no id `setup`".to_owned());
    }
    let scripts: String = leaves
        .iter()
        .filter(|l| l.path.starts_with("jobs.action.steps.") && l.path.ends_with(".run"))
        .map(|l| l.value.as_str())
        .collect();
    for needle in [
        "cp -r tests/fixtures/run/checks-report",
        "git init -q -b main",
        "command -v codebase",
        "CODEBASE_HOME",
        "steps.setup",
        "check-runs",
    ] {
        if !job.contains(needle) && !scripts.contains(needle) {
            out.push(format!("the job does not hold `{needle}`"));
        }
    }
    // The fixture is made before the action runs, the verification after.
    let position = |needle: &str| job.find(needle).unwrap_or(usize::MAX);
    if position("cp -r tests/fixtures/run/checks-report") > position("uses: ./")
        || position("command -v codebase") < position("uses: ./")
    {
        out.push("the fixture is not made before the action, or the check not after it".to_owned());
    }
    out
}

#[test]
fn the_action_job_of_ci_is_what_the_contract_says() {
    let job = action_job();
    assert!(!job.trim().eq("jobs:"), "ci.yml has no job `action`");
    assert_eq!(job_problems(&job), Vec::<String>::new());
}

fn job_fails_with(text: &str, needle: &str) {
    let found = job_problems(text);
    assert!(
        found.iter().any(|p| p.contains(needle)),
        "expected a problem with `{needle}`: {found:?}"
    );
}

fn job_replaced(from: &str, to: &str) -> String {
    let job = action_job();
    assert!(job.contains(from), "{from}");
    job.replacen(from, to, 1)
}

#[test]
fn a_wider_or_unbounded_action_job_fails() {
    job_fails_with(
        &job_replaced("checks: write", "checks: write\n      contents: write"),
        "the permissions",
    );
    job_fails_with(
        &job_replaced("contents: read", "contents: write"),
        "the permissions",
    );
    job_fails_with(
        &job_replaced("timeout-minutes:", "retry-minutes:"),
        "no timeout",
    );
    job_fails_with(
        &job_replaced("needs: scope", "needs: check"),
        "does not need `scope`",
    );
    job_fails_with(&job_replaced("!= 'reduced'", "!= 'full'"), "`reduced`");
}

#[test]
fn an_action_job_that_uses_another_action_or_an_unpinned_one_fails() {
    let job = action_job();
    let pin = "11bd71901bbe5b1630ceea73d27597364c9af683";
    assert!(job.contains(pin), "the checkout is pinned");
    job_fails_with(&job.replace(pin, "v4"), "a pinned checkout");
    job_fails_with(
        &job_replaced("uses: ./", "uses: forgeron-sh/codebase@v0.1.0"),
        "a pinned checkout",
    );
    job_fails_with(
        &job_replaced("run: check", "run: check\n          version: v0.2.0"),
        "names a version",
    );
}

// The install script, run for real.

#[cfg(unix)]
mod install {
    //! The script of the step `install`, as the runner runs it (`bash --noprofile --norc -eo
    //! pipefail`), with a `curl` first on the `PATH` that serves the files of a directory for
    //! the URLs of the release, refuses any other URL and logs its arguments.

    use super::{ASSET, committed, read, step_index, step_value};
    use sha2::{Digest, Sha256};
    use std::error::Error;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    type Test = Result<(), Box<dyn Error>>;

    const TAG: &str = "v9.9.9";
    const BINARY: &[u8] = b"#!/bin/sh\necho \"fake codebase $*\"\n";

    const CURL: &str = r#"#!/usr/bin/env bash
printf '%s\n' "$*" >> "$SHIM_LOG"
out=""; url=""; proto=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o|--output) out="$2"; shift 2 ;;
    --proto) proto="$2"; shift 2 ;;
    http://*|https://*|file://*) url="$1"; shift ;;
    *) shift ;;
  esac
done
[ "$proto" = "=https" ] || { echo "curl: no --proto =https" >&2; exit 2; }
prefix="https://github.com/forgeron-sh/codebase/releases/download/"
case "$url" in "$prefix"*) ;; *) echo "curl: refused $url" >&2; exit 22 ;; esac
file="$SHIM_ROOT/${url#"$prefix"}"
[ -f "$file" ] || { echo "curl: 404 $url" >&2; exit 22; }
cp "$file" "$out"
"#;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Result<Self, Box<dyn Error>> {
            let dir =
                std::env::temp_dir().join(format!("codebase-action-{name}-{}", std::process::id()));
            fs::remove_dir_all(&dir).ok();
            fs::create_dir_all(&dir)?;
            Ok(Self(dir))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    fn sha256(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn executable(path: &Path, text: &str) -> Test {
        fs::write(path, text)?;
        let mut permissions = fs::metadata(path)?.permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions)?;
        Ok(())
    }

    /// What the run is given.
    struct Case {
        /// The bytes of the asset the release serves.
        binary: Vec<u8>,
        /// The text of the `.sha256` file; `None`: the release has none.
        checksum: Option<String>,
        version: String,
        sha256: String,
        os: &'static str,
        arch: &'static str,
    }

    impl Case {
        fn good() -> Self {
            Self {
                binary: BINARY.to_vec(),
                checksum: Some(format!("{}  {ASSET}\n", sha256(BINARY))),
                version: TAG.to_owned(),
                sha256: String::new(),
                os: "Linux",
                arch: "X64",
            }
        }
    }

    struct Run {
        output: Output,
        home: PathBuf,
        github_path: String,
        github_env: String,
        github_output: String,
        calls: String,
    }

    impl Run {
        fn ok(&self) -> bool {
            self.output.status.success()
        }

        fn text(&self) -> String {
            format!(
                "{}\n{}",
                String::from_utf8_lossy(&self.output.stdout),
                String::from_utf8_lossy(&self.output.stderr)
            )
        }

        fn binary(&self) -> PathBuf {
            self.home.join(".codebase/bin/codebase")
        }

        /// Nothing the step wrote lets a binary be run: no PATH entry, no binary, no home.
        fn refused(&self) -> bool {
            !self.ok()
                && self.github_path.is_empty()
                && self.github_env.is_empty()
                && !self.binary().exists()
        }
    }

    fn run_install(scratch: &Scratch, case: &Case) -> Result<Run, Box<dyn Error>> {
        let (leaves, problems) = read(&committed());
        assert!(problems.is_empty(), "{problems:?}");
        let index = step_index(&leaves, "install").ok_or("no step `install`")?;
        let script = step_value(&leaves, index, "run").ok_or("no script")?;

        let served = scratch.0.join("served").join(TAG);
        fs::create_dir_all(&served)?;
        fs::write(served.join(ASSET), &case.binary)?;
        if let Some(checksum) = &case.checksum {
            fs::write(served.join(format!("{ASSET}.sha256")), checksum)?;
        }
        let shims = scratch.0.join("shims");
        fs::create_dir_all(&shims)?;
        executable(&shims.join("curl"), CURL)?;
        let script_file = scratch.0.join("step.sh");
        fs::write(&script_file, script)?;
        let home = scratch.0.join("home");
        fs::create_dir_all(&home)?;
        let runner_temp = scratch.0.join("runner-temp");
        fs::create_dir_all(&runner_temp)?;
        let files = scratch.0.join("files");
        fs::create_dir_all(&files)?;
        let (github_path, github_env, github_output, log) = (
            files.join("path"),
            files.join("env"),
            files.join("output"),
            scratch.0.join("curl.log"),
        );
        for file in [&github_path, &github_env, &github_output] {
            fs::write(file, "")?;
        }
        let path = format!(
            "{}:{}",
            shims.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let output = Command::new("bash")
            .args(["--noprofile", "--norc", "-eo", "pipefail"])
            .arg(&script_file)
            .env_remove("CODEBASE_HOME")
            .env("PATH", path)
            .env("HOME", &home)
            .env("CODEBASE_VERSION", &case.version)
            .env("CODEBASE_SHA256", &case.sha256)
            .env("RUNNER_OS", case.os)
            .env("RUNNER_ARCH", case.arch)
            .env("RUNNER_TEMP", &runner_temp)
            .env("GITHUB_PATH", &github_path)
            .env("GITHUB_ENV", &github_env)
            .env("GITHUB_OUTPUT", &github_output)
            .env("SHIM_ROOT", scratch.0.join("served"))
            .env("SHIM_LOG", &log)
            .output()?;
        Ok(Run {
            output,
            home,
            github_path: fs::read_to_string(&github_path)?,
            github_env: fs::read_to_string(&github_env)?,
            github_output: fs::read_to_string(&github_output)?,
            calls: fs::read_to_string(&log).unwrap_or_default(),
        })
    }

    #[test]
    fn a_good_asset_is_installed_and_put_on_the_path() -> Test {
        let scratch = Scratch::new("good")?;
        let run = run_install(&scratch, &Case::good())?;
        assert!(run.ok(), "{}", run.text());
        let bin = run.home.join(".codebase/bin");
        assert_eq!(run.github_path, format!("{}\n", bin.display()));
        let binary = run.binary();
        assert_eq!(fs::read(&binary)?, BINARY);
        assert_ne!(fs::metadata(&binary)?.permissions().mode() & 0o111, 0);
        let said = Command::new(&binary).arg("--version").output()?;
        assert_eq!(
            String::from_utf8_lossy(&said.stdout),
            "fake codebase --version\n"
        );
        assert!(run.calls.contains("--proto =https"), "{}", run.calls);
        assert!(!run.calls.contains("http://"), "{}", run.calls);
        Ok(())
    }

    #[test]
    fn codebase_home_is_under_the_home_and_the_outputs_are_set() -> Test {
        let scratch = Scratch::new("home")?;
        let run = run_install(&scratch, &Case::good())?;
        assert!(run.ok(), "{}", run.text());
        let home = run.home.join(".codebase");
        assert_eq!(
            run.github_env,
            format!("CODEBASE_HOME={}\n", home.display()),
            "an absolute path under the home, not under RUNNER_TEMP"
        );
        assert!(home.is_absolute());
        let outputs: Vec<&str> = run.github_output.lines().collect();
        assert!(
            outputs.contains(&format!("version={TAG}").as_str()),
            "{outputs:?}"
        );
        assert!(
            outputs.contains(&format!("home={}", home.display()).as_str()),
            "{outputs:?}"
        );
        Ok(())
    }

    #[test]
    fn both_spellings_of_the_checksum_line_are_read() -> Test {
        let scratch = Scratch::new("star")?;
        let mut case = Case::good();
        case.checksum = Some(format!("{} *{ASSET}\n\n", sha256(BINARY)));
        let run = run_install(&scratch, &case)?;
        assert!(run.ok(), "{}", run.text());
        Ok(())
    }

    #[test]
    fn a_tampered_asset_is_refused_with_nothing_on_the_path() -> Test {
        let scratch = Scratch::new("tampered")?;
        let mut case = Case::good();
        case.binary = b"#!/bin/sh\necho tampered\n".to_vec();
        let run = run_install(&scratch, &case)?;
        assert!(run.refused(), "{}", run.text());
        assert!(run.text().contains("SHA-256"), "{}", run.text());
        Ok(())
    }

    #[test]
    fn a_checksum_file_that_is_not_one_line_of_the_asset_is_refused() -> Test {
        let good = sha256(BINARY);
        let cases = [
            ("two lines", format!("{good}  {ASSET}\n{good}  {ASSET}\n")),
            ("a second line", format!("{good}  {ASSET}\n{good}  other\n")),
            ("empty", String::new()),
            ("another asset", format!("{good}  other\n")),
            ("no name", format!("{good}\n")),
            ("a short hash", format!("{}  {ASSET}\n", &good[..63])),
            (
                "an upper-case hash",
                format!("{}  {ASSET}\n", good.to_uppercase()),
            ),
        ];
        for (name, checksum) in cases {
            let scratch = Scratch::new("checksum")?;
            let mut case = Case::good();
            case.checksum = Some(checksum);
            let run = run_install(&scratch, &case)?;
            assert!(run.refused(), "{name}: {}", run.text());
        }
        let scratch = Scratch::new("no-checksum")?;
        let mut case = Case::good();
        case.checksum = None;
        let run = run_install(&scratch, &case)?;
        assert!(run.refused(), "{}", run.text());
        Ok(())
    }

    #[test]
    fn a_version_that_is_not_a_tag_is_refused_before_any_download() -> Test {
        for version in [
            "",
            "-v1",
            ".v1",
            "v1/../x",
            "../v1",
            "v1 && id",
            "v1;id",
            "v1\nx",
            "$(id)",
            "v1%0a",
            "https://evil.example/x",
            "v 1",
            "v1\"",
            "v1`id`",
        ] {
            let scratch = Scratch::new("tag")?;
            let mut case = Case::good();
            case.version = version.to_owned();
            let run = run_install(&scratch, &case)?;
            assert!(run.refused(), "{version:?}: {}", run.text());
            assert_eq!(run.calls, "", "{version:?}: no download");
        }
        Ok(())
    }

    #[test]
    fn a_sha256_input_replaces_the_checksum_of_the_release() -> Test {
        // The hash the user gives is the one checked, even when the release file is wrong or absent.
        let scratch = Scratch::new("input-good")?;
        let mut case = Case::good();
        case.sha256 = sha256(BINARY);
        case.checksum = Some(format!("{}  {ASSET}\n", "0".repeat(64)));
        let run = run_install(&scratch, &case)?;
        assert!(run.ok(), "{}", run.text());

        let scratch = Scratch::new("input-absent")?;
        let mut case = Case::good();
        case.sha256 = sha256(BINARY);
        case.checksum = None;
        let run = run_install(&scratch, &case)?;
        assert!(run.ok(), "{}", run.text());
        Ok(())
    }

    #[test]
    fn a_malformed_sha256_input_is_refused_before_any_download() -> Test {
        // NB-0116 N4 (MIS-0062): the value is checked before the loop that downloads.
        for input in ["1".repeat(63), "g".repeat(64), "--help".to_owned()] {
            let scratch = Scratch::new("input-before-download")?;
            let mut case = Case::good();
            case.sha256 = input;
            let run = run_install(&scratch, &case)?;
            assert!(run.refused(), "{}", run.text());
            assert_eq!(run.calls, "", "a download was made first");
        }
        Ok(())
    }

    #[test]
    fn a_bad_sha256_input_is_refused_with_nothing_on_the_path() -> Test {
        // A hash that is not the asset's (the release file agrees with the asset: the input wins),
        // and values that are not a SHA-256 at all.
        for (name, input) in [
            ("another hash", "1".repeat(64)),
            ("short", sha256(BINARY)[..63].to_owned()),
            ("long", format!("{}0", sha256(BINARY))),
            ("not hex", "g".repeat(64)),
            ("a flag", "--help".to_owned()),
            (
                "two words",
                format!("{} {}", sha256(BINARY), sha256(BINARY)),
            ),
        ] {
            let scratch = Scratch::new("input-bad")?;
            let mut case = Case::good();
            case.sha256 = input;
            let run = run_install(&scratch, &case)?;
            assert!(run.refused(), "{name}: {}", run.text());
        }
        Ok(())
    }

    #[test]
    fn a_runner_that_is_not_linux_x86_64_fails_and_says_so() -> Test {
        for (os, arch) in [
            ("macOS", "ARM64"),
            ("Windows", "X64"),
            ("Linux", "ARM64"),
            ("Linux", "X86"),
        ] {
            let scratch = Scratch::new("os")?;
            let mut case = Case::good();
            case.os = os;
            case.arch = arch;
            let run = run_install(&scratch, &case)?;
            assert!(run.refused(), "{os} {arch}: {}", run.text());
            assert!(
                run.text().contains("Linux") && run.text().contains("x86_64"),
                "{os} {arch}: {}",
                run.text()
            );
            assert_eq!(run.calls, "", "{os} {arch}: no download");
        }
        Ok(())
    }
}

// The documents.

#[test]
fn the_docs_describe_the_action() {
    let ci = repo_file("docs/ci.md");
    assert!(
        ci.contains("## The Action"),
        "docs/ci.md has no section `The Action`"
    );
    for needle in [
        "forgeron-sh/codebase@",
        "setup-codebase",
        "actions/cache/save",
        "cache-key",
        "sha256",
        "working-directory",
        "default branch",
        "CODEBASE_HOME",
    ] {
        assert!(
            ci.contains(needle),
            "docs/ci.md does not mention `{needle}`"
        );
    }
    for doc in ["docs/release.md", "docs/cache.md"] {
        assert!(
            repo_file(doc).contains("The Action"),
            "{doc} does not point to the Action"
        );
    }
    let design = repo_file("design/08-remote-cache-and-ci.md");
    assert!(
        design.contains("forgeron-sh/codebase@") && !design.contains("bloomery-sh/codebase-action"),
        "design/08 5.1 is not aligned"
    );
}

/// MIS-0068: the job `action-remote` uses the action as another repository does, by the commit of
/// the tag `v0.2.0`, and not `./`.
#[test]
fn the_remote_action_job_uses_the_released_action_by_its_tag_commit() {
    let ci = repo_file(".github/workflows/ci.yml");
    let start = ci
        .find("\n  action-remote:\n")
        .expect("ci.yml has no job `action-remote`");
    let job = &ci[start..];
    let line = job
        .lines()
        .find(|line| line.contains("uses: forgeron-sh/codebase@"))
        .expect("the job does not use forgeron-sh/codebase");
    let reference = line
        .split('@')
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or("");
    assert!(
        reference.len() == 40 && reference.chars().all(|c| c.is_ascii_hexdigit()),
        "not a commit: {line}"
    );
    assert!(line.ends_with("# v0.2.0"), "the tag is not said: {line}");
    assert!(!job.contains("uses: ./"), "the job uses the working tree");
    for needle in [
        "version: v0.2.0",
        "run: check",
        "permissions:\n      contents: read\n    steps:",
    ] {
        assert!(job.contains(needle), "the job does not hold `{needle}`");
    }
    assert!(
        !job.contains("checks: write"),
        "the job needs no more than the contents"
    );
}
