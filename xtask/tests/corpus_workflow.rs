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

fn identifier(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// What a line says of the `secrets` and `github` contexts, in any spelling. GitHub expressions
/// ignore case, and `toJSON(...)`, `ctx[...]` and `ctx.*` read a context as a whole, so the
/// checks are on words, not on `secrets.`: the word `secrets` is refused wherever it is, and
/// `github` only as `github.<property>` (not `token`) or as the owner of an action
/// (`github/...`).
fn context_problems(line: &str) -> Vec<&'static str> {
    let lower = line.to_lowercase();
    let mut out = Vec::new();
    let mut rest = lower.as_str();
    let mut previous: Option<char> = None;
    while let Some(c) = rest.chars().next() {
        if !identifier(c) || previous.is_some_and(identifier) {
            previous = Some(c);
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let end = rest.find(|c: char| !identifier(c)).unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        let next = after.trim_start();
        match word {
            "secrets" => out.push("names the `secrets` context"),
            "github_token" => out.push("names the GitHub token"),
            "github" => {
                let fine = match next.strip_prefix('.') {
                    Some(property) => {
                        let property: String = property
                            .trim_start()
                            .chars()
                            .take_while(|c| identifier(*c))
                            .collect();
                        !property.is_empty() && property != "token"
                    }
                    None => next.starts_with('/'),
                };
                if !fine {
                    out.push(
                        "names the GitHub token (the `github` context other than by a property)",
                    );
                }
            }
            _ => {}
        }
        previous = word.chars().last();
        rest = after;
    }
    out
}

/// A line split as `key: value`, at the first `:` followed by a space, a tab or the end; the key
/// and the value trimmed (the value empty for `key:`).
fn key_value(content: &str) -> Option<(&str, &str)> {
    let at = content.char_indices().find_map(|(at, c)| {
        let after = content.get(at + 1..)?;
        (c == ':' && (after.is_empty() || after.starts_with(char::is_whitespace))).then_some(at)
    })?;
    let (key, value) = content.split_at(at);
    Some((key.trim(), value.get(1..).unwrap_or("").trim()))
}

/// Whether a value opens a block scalar (`|`, `>-`, `|2+`, ...).
fn block_scalar(value: &str) -> bool {
    let mut chars = value.chars();
    matches!(chars.next(), Some('|' | '>'))
        && chars.all(|c| c == '-' || c == '+' || c.is_ascii_digit())
}

/// Every problem of the text of a workflow, by the rules of C3. The workflow must be in block
/// style: a flow collection (`{...}`, `[...]`) or a quoted or explicit key is refused, so the
/// line checks below see every key. The one flow form allowed is `permissions: { contents: read
/// }`. A top-level `permissions:` is required, and every `permissions:` (the top one and those
/// of the jobs) is exactly `contents: read`, so a job without its own block gets that.
fn problems(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut top_level_permissions = false;
    // The indent of the line that opened the block scalar being read, if any.
    let mut scalar: Option<usize> = None;
    for (at, line) in lines.iter().enumerate() {
        let number = at + 1;
        for problem in context_problems(line) {
            out.push(format!("line {number}: {problem}"));
        }
        if let Some(opener) = scalar {
            if quiet(line) || indent(line) > opener {
                continue;
            }
            scalar = None;
        }
        if quiet(line) {
            continue;
        }
        let code = without_comment(line);
        if code[..indent(code)].contains('\t') {
            out.push(format!("line {number}: a tab in the indent"));
        }
        let mut content = code.trim();
        while let Some(item) = content.strip_prefix('-') {
            if item.is_empty() || item.starts_with(char::is_whitespace) {
                content = item.trim_start();
            } else {
                break;
            }
        }
        if content.starts_with('{') || content.starts_with('[') {
            out.push(format!("line {number}: a flow collection, not block style"));
            continue;
        }
        if content.starts_with('?') {
            out.push(format!("line {number}: an explicit key (`?`)"));
            continue;
        }
        if let Some(quote) = content.chars().next().filter(|c| *c == '"' || *c == '\'') {
            let after = content[1..].find(quote).map(|end| &content[end + 2..]);
            if after.is_some_and(|after| after.trim_start().starts_with(':')) {
                out.push(format!("line {number}: a quoted key"));
            }
            continue;
        }
        let Some((key, value)) = key_value(content) else {
            continue;
        };
        if block_scalar(value) {
            scalar = Some(indent(line));
            continue;
        }
        let flat: String = value.split_whitespace().collect();
        if (value.starts_with('{') || value.starts_with('['))
            && !(key == "permissions" && flat == "{contents:read}")
        {
            out.push(format!(
                "line {number}: `{key}` is a flow collection, not block style"
            ));
            continue;
        }
        if key == "uses" && !pinned(value) {
            out.push(format!(
                "line {number}: `{value}` is not pinned by a 40-hex commit"
            ));
        }
        if key == "permissions" {
            if indent(line) == 0 {
                top_level_permissions = true;
            }
            if !value.is_empty() {
                if flat != "{contents:read}" {
                    out.push(format!(
                        "line {number}: permissions `{flat}` is not `contents: read`"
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
    if !top_level_permissions {
        out.push(
            "no top-level `permissions:`: a job without its own block would get the default token"
                .to_owned(),
        );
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
    fails_with(&secret, "names the `secrets` context");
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

// Review round 2, B2: a block scalar opened by a step (`- name: >-`) hid the step's later keys,
// so an unpinned `uses:` after it passed. O1 to O3: node properties, escapes in double-quoted
// scalars, and line breaks other than a line feed.

/// The committed file with `lines` (whole lines, their own indent) inserted before
/// `Install Node`.
fn with_lines(lines: &str) -> String {
    let anchor = "      - name: Install Node\n";
    let text = committed();
    assert!(text.contains(anchor));
    text.replacen(anchor, &format!("{lines}{anchor}"), 1)
}

const UNPINNED: &str = "        uses: actions/checkout@v4\n";

#[test]
fn a_block_scalar_opened_by_a_step_does_not_hide_its_keys() {
    let long: String = (0..30)
        .map(|n| format!("          echo {n}\n"))
        .collect::<String>()
        + "\n          cat <<'END'\n            deeper: |\n              deepest\n          END\n";
    for opener in [
        "      - name: >-\n          Check out the corpus tools\n".to_owned(),
        "      - run: |\n          echo hi\n".to_owned(),
        "      - if: >-\n          ${{ always() }}\n".to_owned(),
        format!("      - run: |\n{long}"),
        // An empty scalar: the key at the step's indent ends it at once.
        "      - run: |\n".to_owned(),
    ] {
        let text = with_lines(&format!("{opener}{UNPINNED}"));
        fails_with(
            &text,
            "`actions/checkout@v4` is not pinned by a 40-hex commit",
        );
    }
}

#[test]
fn a_block_scalar_ends_where_yaml_ends_it() {
    for opener in [
        // Indentation indicators: the content is at the key's indent plus the indicator.
        "      - run: |2\n          echo hi\n",
        "      - run: >-2\n            echo hi\n",
        // Keep chomping and empty lines, shorter and longer than the content's indent.
        "      - run: |+\n          echo hi\n\n\n",
        "      - run: |\n          echo hi\n  \n                     \n          echo hi\n",
        // A comment less indented than the content ends the scalar.
        "      - run: |\n          echo hi\n      # a comment\n",
    ] {
        let text = with_lines(&format!("{opener}{UNPINNED}"));
        fails_with(
            &text,
            "`actions/checkout@v4` is not pinned by a 40-hex commit",
        );
    }
}

#[test]
fn a_quoted_scalar_over_more_than_one_line_fails() {
    // The second line looked like a block scalar opened at indent 2, which hid the step's keys.
    for quote in ['"', '\''] {
        let text = with_lines(&format!(
            "      - name: {quote}a\n  b: |\n        {quote}\n{UNPINNED}"
        ));
        fails_with(&text, "a quoted scalar over more than one line");
    }
}

#[test]
fn an_anchor_a_tag_or_an_alias_fails() {
    let needle = "an anchor, a tag or an alias";
    fails_with(&with_step("- &a uses: actions/checkout@v4"), needle);
    fails_with(&with_step("- !!str uses: actions/checkout@v4"), needle);
    let text = committed();
    let bound = "    timeout-minutes: 360\n";
    assert!(text.contains(bound));
    let tagged = text.replacen(
        bound,
        &format!("{bound}    !!str permissions: write-all\n"),
        1,
    );
    fails_with(&tagged, needle);
    let env = "  CARGO_TERM_COLOR: always\n";
    assert!(text.contains(env));
    let alias = text
        .replacen(env, &format!("{env}  KEY: &k permissions\n"), 1)
        .replacen(bound, &format!("{bound}    *k : write-all\n"), 1);
    fails_with(&alias, needle);
}

#[test]
fn an_escape_in_a_double_quoted_scalar_fails() {
    let needle = "a backslash in a double-quoted scalar";
    fails_with(&with_env("SOME: \"${{ \\x73ecrets.SOME }}\""), needle);
    fails_with(&with_env("T: \"${{ \\x67ithub.token }}\""), needle);
    let continued = with_env("SOME: \"${{ secr\\\n            ets.SOME }}\"");
    fails_with(&continued, needle);
}

#[test]
fn a_line_break_other_than_a_line_feed_fails() {
    for brk in ['\r', '\u{85}', '\u{2028}', '\u{2029}'] {
        let text = with_step(&format!(
            "- run: echo hi{brk}      - uses: actions/checkout@v4"
        ));
        fails_with(&text, "a line break or control character");
    }
}
