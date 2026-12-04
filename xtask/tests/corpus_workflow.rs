//! Milestone J3 acceptance check (MIS-0057): `.github/workflows/corpus.yml`, the weekly job that
//! runs third-party code, grants `contents: read` and nothing else, names no secret and no
//! token, uses actions pinned by a 40-hex commit only, runs on a schedule and on a manual
//! dispatch only, is bounded by a timeout, and keeps its report 90 days.
//!
//! Line checks, no YAML dependency (as `scope.rs` reads `ci.yml`). Each rule is shown failing on
//! an edited copy of the committed file.

use std::fs;
use std::path::Path;

fn committed() -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/workflows/corpus.yml"),
    )
    .unwrap_or_default()
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Whether a line is only a comment or blank.
fn quiet(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty() || trimmed.starts_with('#')
}

fn without_comment(line: &str) -> &str {
    match line.find(" #") {
        Some(at) => &line[..at],
        None => line,
    }
}

fn pinned(action: &str) -> bool {
    let Some((name, version)) = action.split_once('@') else {
        return false;
    };
    let parts: Vec<&str> = name.split('/').collect();
    parts.len() >= 2
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        })
        && version.len() == 40
        && version
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Every problem of the text of a workflow, by the rules of C3.
fn problems(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut permission_blocks = 0;
    for (at, line) in lines.iter().enumerate() {
        let number = at + 1;
        let code = without_comment(line);
        if line.contains("secrets.") {
            out.push(format!("line {number}: names `secrets.`"));
        }
        if line.contains("GITHUB_TOKEN") || line.contains("github.token") {
            out.push(format!("line {number}: names the GitHub token"));
        }
        let trimmed = code.trim().trim_start_matches("- ").trim();
        if let Some(action) = trimmed.strip_prefix("uses:") {
            let action = action.trim();
            if !pinned(action) {
                out.push(format!(
                    "line {number}: `{action}` is not pinned by a 40-hex commit"
                ));
            }
        }
        if let Some(rest) = trimmed.strip_prefix("permissions:") {
            permission_blocks += 1;
            let rest: String = rest.split_whitespace().collect();
            if !rest.is_empty() {
                if rest != "{contents:read}" {
                    out.push(format!(
                        "line {number}: permissions `{}` is not `contents: read`",
                        rest
                    ));
                }
                continue;
            }
            let mut entries = Vec::new();
            for next in lines.iter().skip(at + 1) {
                if quiet(next) {
                    continue;
                }
                if indent(next) <= indent(line) {
                    break;
                }
                entries.push(without_comment(next).split_whitespace().collect::<String>());
            }
            if entries != ["contents:read"] {
                out.push(format!(
                    "line {number}: permissions {entries:?} are not exactly `contents: read`"
                ));
            }
        }
    }
    if permission_blocks == 0 {
        out.push("no `permissions:`: the default token would be granted".to_owned());
    }
    // The triggers: a schedule and a manual dispatch, nothing else.
    match lines
        .iter()
        .position(|l| without_comment(l).trim_end() == "on:")
    {
        None => out.push("no `on:` block".to_owned()),
        Some(at) => {
            let mut triggers = Vec::new();
            for next in lines.iter().skip(at + 1) {
                if quiet(next) {
                    continue;
                }
                if indent(next) == 0 {
                    break;
                }
                if indent(next) == 2 {
                    triggers.push(without_comment(next).trim().to_owned());
                }
            }
            if triggers != ["schedule:", "workflow_dispatch:"] {
                out.push(format!(
                    "the triggers are {triggers:?}, not a schedule and a manual dispatch"
                ));
            }
            if !text.contains("- cron: ") {
                out.push("the schedule has no cron".to_owned());
            }
        }
    }
    if !lines
        .iter()
        .any(|l| l.trim_start().starts_with("timeout-minutes: "))
    {
        out.push("no `timeout-minutes`: the job is not bounded".to_owned());
    }
    if !lines.iter().any(|l| l.trim() == "retention-days: 90") {
        out.push("the report is not kept 90 days".to_owned());
    }
    if !text.contains("xtask corpus --report") {
        out.push("the job does not run `xtask corpus --report`".to_owned());
    }
    if !lines
        .iter()
        .any(|l| l.trim() == "persist-credentials: false")
    {
        out.push("the checkout keeps its credential in .git/config".to_owned());
    }
    if !lines.iter().any(|l| l.trim() == "runs-on: ubuntu-24.04") {
        out.push("the job does not run on Linux".to_owned());
    }
    out
}

#[test]
fn the_committed_workflow_passes() {
    assert!(
        !committed().is_empty(),
        ".github/workflows/corpus.yml is missing or empty"
    );
    let found = problems(&committed());
    assert!(found.is_empty(), "{found:#?}");
}

fn fails_with(text: &str, needle: &str) {
    let found = problems(text);
    assert!(
        found.iter().any(|p| p.contains(needle)),
        "expected a problem with `{needle}`, found {found:#?}"
    );
}

#[test]
fn a_permission_other_than_contents_read_fails() {
    let text = committed();
    // A second permission in the job's block.
    let job = text.replacen(
        "    permissions:\n      contents: read\n",
        "    permissions:\n      contents: read\n      actions: read\n",
        1,
    );
    assert_ne!(job, text);
    fails_with(&job, "are not exactly `contents: read`");
    // A write permission at the top.
    let top = text.replacen(
        "permissions:\n  contents: read\n",
        "permissions:\n  contents: write\n",
        1,
    );
    assert_ne!(top, text);
    fails_with(&top, "are not exactly `contents: read`");
    // The inline forms.
    let all = text.replacen(
        "permissions:\n  contents: read\n",
        "permissions: write-all\n",
        1,
    );
    fails_with(&all, "is not `contents: read`");
    let inline = text.replacen(
        "permissions:\n  contents: read\n",
        "permissions: { contents: read }\n",
        1,
    );
    assert!(problems(&inline).is_empty(), "{:#?}", problems(&inline));
}

#[test]
fn a_secret_or_the_token_fails() {
    let text = committed();
    let anchor = "          CODEBASE_BIN: ";
    assert!(text.contains(anchor));
    let secret = text.replacen(
        anchor,
        &format!("          SOME: ${{{{ {}.SOME }}}}\n{anchor}", "secrets"),
        1,
    );
    fails_with(&secret, "names `secrets.`");
    let token = text.replacen(
        anchor,
        &format!(
            "          {}: ${{{{ github.token }}}}\n{anchor}",
            "GITHUB_TOKEN"
        ),
        1,
    );
    fails_with(&token, "names the GitHub token");
    let context = text.replacen(
        anchor,
        &format!("          GH: ${{{{ {} }}}}\n{anchor}", "github.token"),
        1,
    );
    fails_with(&context, "names the GitHub token");
}

#[test]
fn an_action_not_pinned_by_a_commit_fails() {
    let text = committed();
    let tag = text.replacen(
        "actions/checkout@11bd71901bbe5b1630ceea73d27597364c9af683",
        "actions/checkout@v4",
        1,
    );
    assert_ne!(tag, text);
    fails_with(&tag, "is not pinned by a 40-hex commit");
    let short = text.replacen(
        "actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02",
        "actions/upload-artifact@ea165f8",
        1,
    );
    assert_ne!(short, text);
    fails_with(&short, "is not pinned by a 40-hex commit");
    let branch = text.replacen(
        "actions/setup-node@39370e3970a6d050c480ffad4ff0ed4d3fdee5af",
        "actions/setup-node@main",
        1,
    );
    fails_with(&branch, "is not pinned by a 40-hex commit");
}

#[test]
fn another_trigger_or_no_bound_fails() {
    let text = committed();
    let pull = text.replacen(
        "  workflow_dispatch:\n",
        "  workflow_dispatch:\n  pull_request:\n",
        1,
    );
    assert_ne!(pull, text);
    fails_with(&pull, "not a schedule and a manual dispatch");
    let unbounded = text.replace("    timeout-minutes: 360\n", "");
    fails_with(&unbounded, "the job is not bounded");
    let short = text.replace("retention-days: 90", "retention-days: 7");
    fails_with(&short, "not kept 90 days");
    let credential = text.replace("persist-credentials: false", "persist-credentials: true");
    fails_with(&credential, "keeps its credential");
}

// Review round 1, B1: the spellings that passed the line checks while granting more than
// `contents: read`, naming the secrets or the token, or using an unpinned action.

/// The committed file with `line` inserted before the env line of the replay step.
fn with_env(line: &str) -> String {
    let anchor = "          CODEBASE_BIN: ";
    let text = committed();
    assert!(text.contains(anchor));
    text.replacen(anchor, &format!("          {line}\n{anchor}"), 1)
}

/// The committed file with `step` inserted as a step before `Install Node`.
fn with_step(step: &str) -> String {
    let anchor = "      - name: Install Node\n";
    let text = committed();
    assert!(text.contains(anchor));
    text.replacen(anchor, &format!("      {step}\n{anchor}"), 1)
}

#[test]
fn a_job_without_permissions_and_no_top_level_block_fails() {
    let text = committed();
    let top = "\npermissions:\n  contents: read\n";
    assert!(text.contains(top));
    let mut edited = text.replacen(top, "\n", 1);
    edited.push_str("\n  other:\n    runs-on: ubuntu-24.04\n    steps:\n      - run: echo hi\n");
    fails_with(&edited, "no top-level `permissions:`");
}

#[test]
fn the_secrets_context_in_any_spelling_fails() {
    let word = "secrets";
    for line in [
        format!("ALL: ${{{{ toJSON({word}) }}}}"),
        format!("ONE: ${{{{ {word}['SOME'] }}}}"),
        format!("UP: ${{{{ {}.SOME }}}}", word.to_uppercase()),
    ] {
        fails_with(&with_env(&line), "names the `secrets` context");
    }
}

#[test]
fn the_github_context_other_than_by_a_property_fails() {
    for line in [
        "T: ${{ github['token'] }}",
        "T: ${{ github[\"token\"] }}",
        "T: ${{ toJSON(github) }}",
        "T: ${{ GITHUB.TOKEN }}",
        "T: ${{ github.* }}",
    ] {
        fails_with(&with_env(line), "names the GitHub token");
    }
}

#[test]
fn a_flow_collection_fails() {
    fails_with(
        &with_step("- { uses: actions/checkout@v4 }"),
        "a flow collection",
    );
    let mut job = committed();
    job.push_str(
        "  other: { runs-on: ubuntu-24.04, permissions: write-all, steps: [ { uses: actions/checkout@v4 } ] }\n",
    );
    fails_with(&job, "a flow collection");
}

#[test]
fn a_quoted_key_fails() {
    fails_with(
        &with_step("- \"uses\": actions/checkout@v4"),
        "a quoted key",
    );
    fails_with(&with_step("- 'uses': actions/checkout@v4"), "a quoted key");
}
