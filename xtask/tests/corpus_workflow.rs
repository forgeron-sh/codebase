//! Milestone J3 acceptance check (MIS-0057): `.github/workflows/corpus.yml`, the weekly job that
//! runs third-party code, grants `contents: read` and nothing else, names no secret and no
//! token, uses actions pinned by a 40-hex commit only, runs on a schedule and on a manual
//! dispatch only, is bounded by a timeout, and keeps its report 90 days.
//!
//! Line checks, no YAML dependency (as `scope.rs` reads `ci.yml`). Each rule is shown failing on
//! an edited copy of the committed file.
//!
//! MIS-0058 C3: the corpus is replayed by the job `replay`, which writes its report outside the
//! checkout and seals it with its SHA-256 in a step output; the job `report` runs no code of the
//! corpus: it checks the seal and the schema, says whether the week counts, and keeps the report.
//! Every job is held to every rule.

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

/// If a value opens a block scalar (`|`, `>-`, `|2+`, ...), its indentation indicator (0 when
/// there is none).
fn block_scalar(value: &str) -> Option<usize> {
    let mut chars = value.chars();
    if !matches!(chars.next(), Some('|' | '>')) {
        return None;
    }
    let rest = chars.as_str();
    if !rest
        .chars()
        .all(|c| c == '-' || c == '+' || c.is_ascii_digit())
    {
        return None;
    }
    let digits: String = rest.chars().filter(char::is_ascii_digit).collect();
    Some(if digits.is_empty() {
        0
    } else {
        digits.parse().unwrap_or(usize::MAX)
    })
}

/// The count of spaces (not tabs) a line starts with: YAML's indentation.
fn spaces(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// The block scalar being read. Its content is indented at least `minimum` (the column of its
/// key plus the indentation indicator, or plus 1), and at least as much as the blank lines
/// before its first line; the first line fixes `content`. The scalar ends at the first line
/// that is not blank and is indented less, a comment included (as YAML ends it).
struct Scalar {
    minimum: usize,
    blank: usize,
    content: Option<usize>,
}

/// Where the quoted scalar that `text` starts with ends: the text inside the quotes and the
/// text after them, or `None` when it is not closed on the line.
fn quoted(text: &str, quote: char) -> Option<(&str, &str)> {
    let inside = text.get(1..)?;
    let mut chars = inside.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c != quote {
            continue;
        }
        if quote == '\'' && chars.peek().is_some_and(|(_, next)| *next == '\'') {
            chars.next();
            continue;
        }
        return Some((inside.get(..at)?, inside.get(at + 1..)?));
    }
    None
}

/// The problems of a quoted scalar at the start of `text` (`text` read with its comment, so a
/// `#` inside the quotes is not cut): it must close on its line (a quoted scalar over several
/// lines can hold text that reads as a key or a block scalar), and a double-quoted one must
/// have no backslash (an escape spells any word: `\x73ecrets`).
fn quoted_problems(text: &str, quote: char) -> Vec<&'static str> {
    let mut out = Vec::new();
    let inside = match quoted(text, quote) {
        Some((inside, _)) => inside,
        None => {
            out.push("a quoted scalar over more than one line");
            text
        }
    };
    if quote == '"' && inside.contains('\\') {
        out.push("a backslash in a double-quoted scalar (an escape)");
    }
    out
}

/// The keys of the workflow syntax this file can use: one of them spelled with another case
/// (`Uses:`, `PERMISSIONS:`) is refused, whatever a reader of the file makes of it. The names of
/// variables under `env:` are the file's own and are not among them.
const KEYWORDS: &[&str] = &[
    "on",
    "schedule",
    "cron",
    "workflow_dispatch",
    "permissions",
    "contents",
    "concurrency",
    "group",
    "cancel-in-progress",
    "env",
    "jobs",
    "name",
    "needs",
    "if",
    "runs-on",
    "timeout-minutes",
    "outputs",
    "steps",
    "id",
    "uses",
    "with",
    "run",
    "shell",
    "working-directory",
    "continue-on-error",
    "secrets",
    "container",
    "services",
    "strategy",
    "matrix",
    "defaults",
    "environment",
    "persist-credentials",
    "path",
    "retention-days",
    "if-no-files-found",
    "node-version",
];

/// Whether a key is a keyword of [`KEYWORDS`] spelled with another case.
fn other_case(key: &str) -> bool {
    let lower = key.to_lowercase();
    lower != key && KEYWORDS.contains(&lower.as_str())
}

/// Whether a node starts with a property or an alias (`&anchor`, `!tag`, `*alias`): an alias can
/// stand for a key or a value written elsewhere, and a tag can turn `!!str permissions` into the
/// key `permissions`, so neither is read by the line checks.
fn property(node: &str) -> bool {
    node.starts_with(['&', '*', '!'])
}

/// Every problem of the text of a workflow, by the rules of C3. The workflow must be in block
/// style: a flow collection (`{...}`, `[...]`) or a quoted or explicit key is refused, so the
/// line checks below see every key. The one flow form allowed is `permissions: { contents: read
/// }`. A quoted scalar is on one line and a double-quoted one has no escape; no anchor, tag or
/// alias; no line break but a line feed. A top-level `permissions:` is required, and every
/// `permissions:` (the top one and those of the jobs) is exactly `contents: read`, so a job
/// without its own block gets that.
fn problems(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    // `lines()` splits at a line feed only; YAML also breaks lines at a CR, a NEL, an LS and a PS.
    if let Some(at) = text.find(|c: char| {
        (c.is_control() && c != '\n' && c != '\t') || c == '\u{2028}' || c == '\u{2029}'
    }) {
        let number = text
            .get(..at)
            .map_or(0, |before| before.matches('\n').count())
            + 1;
        out.push(format!(
            "line {number}: a line break or control character other than a line feed or a tab"
        ));
    }
    let mut top_level_permissions = false;
    let mut scalar: Option<Scalar> = None;
    // The column of an open `env:` key: the names of its variables are the file's own.
    let mut env_column: Option<usize> = None;
    for (at, line) in lines.iter().enumerate() {
        let number = at + 1;
        for problem in context_problems(line) {
            out.push(format!("line {number}: {problem}"));
        }
        if let Some(open) = scalar.as_mut() {
            if line.trim().is_empty() {
                open.blank = open.blank.max(spaces(line));
                continue;
            }
            let need = open.content.unwrap_or_else(|| open.minimum.max(open.blank));
            if spaces(line) >= need {
                open.content.get_or_insert(spaces(line));
                continue;
            }
            scalar = None;
        }
        if quiet(line) {
            continue;
        }
        let code = without_comment(line);
        // The content after the indent and the `- ` of sequence items: `column` is its column,
        // the indent of a key on this line.
        let mut rest = code.trim_start();
        while let Some(item) = rest.strip_prefix('-') {
            if item.is_empty() || item.starts_with(char::is_whitespace) {
                rest = item.trim_start();
            } else {
                break;
            }
        }
        let column = code.len() - rest.len();
        if code
            .get(..column)
            .is_some_and(|prefix| prefix.contains('\t'))
        {
            out.push(format!("line {number}: a tab in the indent"));
        }
        let content = rest.trim_end();
        let raw = line.get(column..).unwrap_or("");
        if property(content) {
            out.push(format!("line {number}: an anchor, a tag or an alias"));
            continue;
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
            for problem in quoted_problems(raw, quote) {
                out.push(format!("line {number}: {problem}"));
            }
            if quoted(raw, quote).is_some_and(|(_, after)| after.trim_start().starts_with(':')) {
                out.push(format!("line {number}: a quoted key"));
            }
            continue;
        }
        let Some((key, value)) = key_value(content) else {
            continue;
        };
        if env_column.is_some_and(|open| column <= open) {
            env_column = None;
        }
        let in_env = env_column.is_some();
        if key == "env" && value.is_empty() {
            env_column = Some(column);
        }
        if !in_env && other_case(key) {
            out.push(format!(
                "line {number}: the key `{key}` is spelled with another case than `{}`",
                key.to_lowercase()
            ));
        }
        if property(value) {
            out.push(format!("line {number}: an anchor, a tag or an alias"));
            continue;
        }
        if let Some(quote) = value.chars().next().filter(|c| *c == '"' || *c == '\'') {
            let raw_value = key_value(raw).map_or(value, |(_, value)| value);
            for problem in quoted_problems(raw_value, quote) {
                out.push(format!("line {number}: {problem}"));
            }
        }
        if let Some(indicator) = block_scalar(value) {
            let lower = key.to_lowercase();
            if lower == "uses" || lower == "permissions" {
                out.push(format!(
                    "line {number}: a block scalar as the value of `{lower}`"
                ));
                if lower == "permissions" && indent(line) == 0 {
                    top_level_permissions = true;
                }
            }
            scalar = Some(Scalar {
                minimum: column.saturating_add(indicator.max(1)),
                blank: 0,
                content: None,
            });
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
    out.extend(layout_problems(text));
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
    out
}

/// The jobs of a workflow: each name with the lines of its body (comments and blank lines
/// included), in the order of the file.
fn job_bodies(text: &str) -> Vec<(String, Vec<&str>)> {
    let mut jobs: Vec<(String, Vec<&str>)> = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if quiet(line) {
            if let Some(last) = jobs.last_mut().filter(|_| inside) {
                last.1.push(line);
            }
            continue;
        }
        match indent(line) {
            0 => inside = without_comment(line).trim_end() == "jobs:",
            2 if inside => jobs.push((
                without_comment(line)
                    .trim()
                    .trim_end_matches(':')
                    .to_owned(),
                Vec::new(),
            )),
            _ if inside => {
                if let Some(last) = jobs.last_mut() {
                    last.1.push(line);
                }
            }
            _ => {}
        }
    }
    jobs
}

/// The rules of each job, and the layout of C3 (MIS-0058): `replay` runs the corpus, writes the
/// report outside the checkout (under `$RUNNER_TEMP`), seals it with its SHA-256 in the step
/// output `seal` that the job outputs, and hands it on under another name than the kept one;
/// `report` needs `replay`, checks the seal (`sha256sum --check --strict`) and the schema
/// (`xtask corpus --check-report`), says whether the week counts, and keeps the report as
/// `corpus-report` for 90 days; it builds nothing of the corpus and runs none of it.
fn layout_problems(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let jobs = job_bodies(text);
    let names: Vec<&str> = jobs.iter().map(|(name, _)| name.as_str()).collect();
    if names != ["replay", "report"] {
        out.push(format!(
            "the jobs are {names:?}, not `replay` then `report`"
        ));
    }
    for (name, lines) in &jobs {
        let code: Vec<&str> = lines
            .iter()
            .filter(|l| !quiet(l))
            .map(|l| without_comment(l).trim())
            .collect();
        if !code.contains(&"runs-on: ubuntu-24.04") {
            out.push(format!(
                "job `{name}` does not run on Linux (`runs-on: ubuntu-24.04`)"
            ));
        }
        if !code.iter().any(|l| l.starts_with("timeout-minutes: ")) {
            out.push(format!(
                "job `{name}`: no `timeout-minutes`: the job is not bounded"
            ));
        }
        if !lines
            .iter()
            .any(|l| indent(l) == 4 && without_comment(l).trim_start().starts_with("permissions:"))
        {
            out.push(format!("job `{name}` has no `permissions:` of its own"));
        }
        let checkouts = code
            .iter()
            .filter(|l| l.contains("actions/checkout@"))
            .count();
        let kept = code
            .iter()
            .filter(|l| **l == "persist-credentials: false")
            .count();
        if kept < checkouts {
            out.push(format!(
                "job `{name}`: a checkout keeps its credential in .git/config"
            ));
        }
    }
    let body = |wanted: &str| -> String {
        jobs.iter()
            .find(|(name, _)| name == wanted)
            .map(|(_, lines)| {
                lines
                    .iter()
                    .filter(|l| !quiet(l))
                    .map(|l| without_comment(l))
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n"
            })
            .unwrap_or_default()
    };
    let replay = body("replay");
    let report = body("report");
    if !replay.contains("xtask corpus --report /home/corpus/") {
        out.push(
            "the replay job does not write the report outside the checkout, in the corpus user's home (`--report /home/corpus/...`)"
                .to_owned(),
        );
    }
    out.extend(isolation_problems(text, &jobs));
    if !replay.contains("      sha256: ${{ steps.seal.outputs.sha256 }}\n") {
        out.push("the replay job does not output the seal of the report".to_owned());
    }
    if replay.contains("name: corpus-report\n") {
        out.push(
            "the replay job keeps the report itself: the job that ran the corpus could rewrite it"
                .to_owned(),
        );
    }
    for (wanted, what) in [
        ("    needs: replay\n", "does not need the replay job"),
        ("sha256sum --check --strict", "does not check the seal"),
        ("xtask corpus --check-report", "does not check the schema"),
        ("name: corpus-report\n", "does not keep the report"),
        ("counts=", "does not say whether the week counts"),
    ] {
        if !report.contains(wanted) {
            out.push(format!("the report job {what}"));
        }
    }
    for forbidden in [
        "xtask corpus --report",
        "codebase run",
        "CODEBASE_BIN",
        "setup-node",
        "-p codebase",
    ] {
        if report.contains(forbidden) {
            out.push(format!(
                "the report job runs the corpus or its tools (`{forbidden}`)"
            ));
        }
    }
    if report.matches("xtask corpus").count()
        != report.matches("xtask corpus --check-report").count()
    {
        out.push(
            "the report job runs the corpus or its tools (`xtask corpus` other than `--check-report`)"
                .to_owned(),
        );
    }
    if report.matches("echo \"counts=true\"").count() != 1
        || report.matches("echo \"counts=false\"").count() != 1
    {
        out.push(
            "the report job says whether the week counts whatever the report says (one `counts=true` and one `counts=false`)"
                .to_owned(),
        );
    }
    out
}

/// The steps of a job: the code of each (its lines without comments), in order.
fn steps_of(lines: &[&str]) -> Vec<String> {
    let mut steps: Vec<String> = Vec::new();
    for line in lines {
        if quiet(line) {
            continue;
        }
        let code = without_comment(line);
        if indent(code) == 6 && code.trim_start().starts_with("- ") {
            steps.push(String::new());
        }
        if let Some(step) = steps.last_mut() {
            step.push_str(code);
            step.push('\n');
        }
    }
    steps
}

/// The `if:` conditions a step or a job of this workflow may have: each of them can be true. A
/// step or a job that never runs (`if: false`) passes every other line check.
const CONDITIONS: &[&str] = &[
    "${{ always() }}",
    "${{ always() && steps.seal.outputs.sha256 != '' }}",
    "${{ always() && needs.replay.outputs.sha256 != '' }}",
];

/// How the harness is started in the replay step: as the corpus user, with an empty
/// environment (no `GITHUB_*` file-command variable reaches it).
const CORPUS_USER: &str = "sudo -u corpus -H /usr/bin/env -i";

/// The permission changes the committed `replay` job makes after the proof step: the sealed
/// directory and the sealed copy of the report, which the runner owns.
const COMMITTED_AFTER_PROOF: &[&str] = &[
    "install -d -m 0700 \"$RUNNER_TEMP/corpus-sealed\"",
    "chmod 0400 \"$RUNNER_TEMP/corpus-sealed/corpus.json\"",
];

/// Whether a line runs `chmod`, `chown`, `chgrp`, `setfacl`, or `install` with a mode, under any
/// path (`/usr/bin/chmod`) or after `sudo`.
fn permission_change(line: &str) -> bool {
    let words: Vec<&str> = line
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .filter(|w| !w.is_empty())
        .collect();
    let install = words.iter().position(|w| *w == "install");
    words
        .iter()
        .any(|w| ["chmod", "chown", "chgrp", "setfacl"].contains(w))
        || install.is_some_and(|at| {
            words.iter().skip(at + 1).any(|w| {
                *w == "--mode" || (w.starts_with('-') && !w.starts_with("--") && w.contains('m'))
            })
        })
}

/// MIS-0058 fix round 1 (review B2): the corpus runs as the user `corpus`, with no sudo and no
/// group but its own, never as the runner, which writes the file commands of the later steps.
/// A step before the replay proves it cannot use sudo nor write those files or their directory;
/// a step after it ends every process of that user before the seal; the seal is taken by the
/// runner from its own copy. No step can ignore a failure or be switched off.
fn isolation_problems(text: &str, jobs: &[(String, Vec<&str>)]) -> Vec<String> {
    let mut out = Vec::new();
    let code: String = text
        .lines()
        .filter(|l| !quiet(l))
        .map(|l| format!("{}\n", without_comment(l)))
        .collect();
    for ignored in ["|| true", "||true", "|| :", "||:", "set +e"] {
        if code.contains(ignored) {
            out.push(format!("a command that cannot fail (`{ignored}`)"));
        }
    }
    for line in code.lines() {
        let content = line.trim_start().trim_start_matches("- ");
        let Some((key, value)) = key_value(content) else {
            continue;
        };
        if key == "continue-on-error" {
            out.push(format!("a step or a job with `continue-on-error: {value}`"));
        }
        if key == "if" && !CONDITIONS.contains(&value) {
            out.push(format!(
                "an `if:` other than those of the layout (`{value}`): a step or a job that may never run"
            ));
        }
    }
    if code.matches("xtask corpus --report").count() != 1 {
        out.push("the corpus is replayed more than once, or never".to_owned());
    }
    let Some((_, lines)) = jobs.iter().find(|(name, _)| name == "replay") else {
        return out;
    };
    let steps = steps_of(lines);
    let replay = steps
        .iter()
        .position(|s| s.contains("xtask corpus --report"));
    let isolated = replay
        .and_then(|at| steps.get(at))
        .and_then(|step| Some((step.find(CORPUS_USER)?, step.find("xtask corpus --report")?)))
        .is_some_and(|(user, harness)| user < harness);
    if !isolated {
        out.push(format!(
            "the replay is not run as the corpus user (`{CORPUS_USER} ... xtask corpus --report`)"
        ));
    }
    let replay = replay.unwrap_or(usize::MAX);
    let proof = steps.iter().position(|s| {
        [
            "as_corpus sudo -n true",
            "id -nG corpus",
            "commands=\"$(dirname \"$GITHUB_ENV\")\"",
            "\"$GITHUB_ENV\" \"$GITHUB_PATH\"",
            "for dir in \"$commands\"",
            CORPUS_USER,
        ]
        .iter()
        .all(|wanted| s.contains(wanted))
    });
    if proof.is_none_or(|at| at >= replay) {
        out.push(
            "the replay job has no step, before the replay, with the proof that the corpus user cannot reach the runner (no sudo, no group, the file commands closed)"
                .to_owned(),
        );
    }
    // MIS-0063 J2 (NB-0112 N1): from the proof on, no step changes a mode, an owner, a group or
    // an ACL but the committed ones: a late `chmod` could reopen the file commands or
    // `$RUNNER_TEMP` to the corpus user after the proof.
    if let Some(proof) = proof {
        for line in steps.iter().skip(proof).flat_map(|step| step.lines()) {
            if permission_change(line) && !COMMITTED_AFTER_PROOF.contains(&line.trim()) {
                out.push(format!(
                    "the replay job changes a mode, an owner, a group or an ACL after the proof (`{}`)",
                    line.trim()
                ));
            }
        }
    }
    let seal = steps.iter().position(|s| s.contains("        id: seal\n"));
    let kill = steps
        .iter()
        .position(|s| s.contains("sudo pkill -KILL -u corpus") && s.contains("pgrep -u corpus"));
    if !matches!((kill, seal), (Some(kill), Some(seal)) if replay < kill && kill < seal) {
        out.push(
            "the replay job does not end the corpus user's processes (`sudo pkill -KILL -u corpus`, checked with `pgrep`) between the replay and the seal"
                .to_owned(),
        );
    }
    let sealed = seal.and_then(|at| steps.get(at)).is_some_and(|step| {
        step.contains("report=\"$RUNNER_TEMP/corpus-sealed/corpus.json\"")
            && !step.contains("sudo")
            && !step.contains("/home/corpus")
    });
    if !sealed {
        out.push(
            "the seal is not taken by the runner from its own copy (`$RUNNER_TEMP/corpus-sealed/`)"
                .to_owned(),
        );
    }
    for given in [
        "sudoers", "usermod", "gpasswd", "adduser", "--groups", " -G ",
    ] {
        if lines.iter().any(|l| without_comment(l).contains(given)) {
            out.push(format!(
                "the replay job gives the corpus user sudo or a group (`{}`)",
                given.trim()
            ));
        }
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

// MIS-0058 C3 (NB-0109 N8, N9): a block scalar as the value of `uses:` or `permissions:`, and
// keys whose case differs from the spelling of the workflow syntax, passed the checks.

#[test]
fn a_block_scalar_as_the_value_of_uses_or_permissions_fails() {
    for opener in [">-", "|", "|-", ">2", "|+"] {
        let step = with_lines(&format!(
            "      - name: Check out\n        uses: {opener}\n          actions/checkout@v4\n"
        ));
        fails_with(&step, "a block scalar as the value of `uses`");
        let text = committed();
        let bound = "    timeout-minutes: 360\n";
        assert!(text.contains(bound));
        let job = text.replacen(
            bound,
            &format!("{bound}    permissions: {opener}\n      write-all\n"),
            1,
        );
        fails_with(&job, "a block scalar as the value of `permissions`");
        let top = text.replacen(
            "permissions:\n  contents: read\n",
            &format!("permissions: {opener}\n  write-all\n"),
            1,
        );
        assert_ne!(top, text);
        fails_with(&top, "a block scalar as the value of `permissions`");
    }
}

#[test]
fn a_key_spelled_with_another_case_fails() {
    let needle = "is spelled with another case";
    fails_with(&with_step("- Uses: actions/checkout@v4"), needle);
    fails_with(&with_step("- USES: actions/checkout@v4"), needle);
    let text = committed();
    let bound = "    timeout-minutes: 360\n";
    assert!(text.contains(bound));
    for key in ["Permissions", "PERMISSIONS", "permissionS"] {
        let job = text.replacen(bound, &format!("{bound}    {key}: write-all\n"), 1);
        fails_with(&job, needle);
    }
    let top = text.replacen(
        "permissions:\n  contents: read\n",
        "Permissions:\n  Contents: write\n",
        1,
    );
    assert_ne!(top, text);
    fails_with(&top, needle);
    // The names of variables are the job's own, in any case.
    assert!(problems(&with_env("SOME_NAME: value")).is_empty());
}

/// MIS-0058 C3 (NB-0109 N5): the corpus is replayed in one job, which writes its report outside
/// the checkout and seals it with its SHA-256 in a step output; a second job, which runs no
/// code of the corpus, checks the seal and the schema and keeps the report.
#[test]
fn the_report_is_sealed_by_the_replay_job_and_kept_by_a_job_that_replays_nothing() {
    let text = committed();
    let jobs = job_bodies(&text);
    let names: Vec<&str> = jobs.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["replay", "report"], "{jobs:#?}");
    let body = |name: &str| -> String {
        jobs.iter()
            .find(|(n, _)| n == name)
            .map(|(_, lines)| lines.join("\n"))
            .unwrap_or_default()
    };
    let replay = body("replay");
    let report = body("report");
    assert!(
        replay.contains("xtask corpus --report /home/corpus/out/corpus.json"),
        "{replay}"
    );
    assert!(
        replay.contains("sha256: ${{ steps.seal.outputs.sha256 }}"),
        "{replay}"
    );
    assert!(!replay.contains("name: corpus-report\n"), "{replay}");
    assert!(report.contains("needs: replay"), "{report}");
    assert!(report.contains("sha256sum --check --strict"), "{report}");
    assert!(report.contains("xtask corpus --check-report"), "{report}");
    assert!(report.contains("name: corpus-report\n"), "{report}");
    assert!(report.contains("retention-days: 90"), "{report}");
    assert!(report.contains("counts="), "{report}");
    assert!(report.contains("GITHUB_STEP_SUMMARY"), "{report}");
    for forbidden in [
        "xtask corpus --report",
        "codebase run",
        "CODEBASE_BIN",
        "setup-node",
    ] {
        assert!(!report.contains(forbidden), "{forbidden}: {report}");
    }
    for (name, lines) in &jobs {
        let has = |wanted: &str| lines.iter().any(|l| l.trim() == wanted);
        assert!(has("runs-on: ubuntu-24.04"), "{name}");
        assert!(has("permissions:") && has("contents: read"), "{name}");
        assert!(
            lines
                .iter()
                .any(|l| l.trim_start().starts_with("timeout-minutes: ")),
            "{name}"
        );
    }
}

#[test]
fn a_layout_where_the_corpus_could_rewrite_its_report_fails() {
    let text = committed();
    let edit = |from: &str, to: &str| -> String {
        assert!(text.contains(from), "{from}");
        text.replacen(from, to, 1)
    };
    // The report job does not wait for the replay, or checks no seal or no schema.
    fails_with(&edit("    needs: replay\n", ""), "the report job");
    fails_with(
        &edit("sha256sum --check --strict", "sha256sum"),
        "the report job",
    );
    fails_with(
        &edit("xtask corpus --check-report", "xtask corpus --schema"),
        "the report job",
    );
    // The report job replays.
    fails_with(
        &edit(
            "xtask corpus --check-report",
            "xtask corpus --report \"$RUNNER_TEMP/x.json\" && target/release/xtask corpus --check-report",
        ),
        "the report job",
    );
    // The report is written in the checkout, or the replay job keeps it itself.
    fails_with(
        &edit(
            "--report /home/corpus/out/corpus.json",
            "--report corpus.json",
        ),
        "outside the checkout",
    );
    fails_with(
        &edit("name: corpus-report-unchecked\n", "name: corpus-report\n"),
        "the replay job",
    );
    // A third job, or the report job with no bound, no runner or no permissions of its own.
    let mut third = text.clone();
    third.push_str("\n  other:\n    runs-on: ubuntu-24.04\n    timeout-minutes: 5\n    permissions:\n      contents: read\n    steps:\n      - run: echo hi\n");
    fails_with(&third, "the jobs are");
    fails_with(&edit("    timeout-minutes: 30\n", ""), "job `report`");
    let unpermitted = {
        let (head, tail) = text.split_at(text.find("\n  report:\n").unwrap_or(0));
        format!(
            "{head}{}",
            tail.replacen("    permissions:\n      contents: read\n", "", 1)
        )
    };
    assert_ne!(unpermitted, text);
    fails_with(&unpermitted, "job `report`");
}

/// The report job is held to every rule of the replay job.
#[test]
fn the_report_job_is_held_to_the_same_rules() {
    let text = committed();
    let at = text.find("\n  report:\n").unwrap_or(0);
    let (head, tail) = text.split_at(at);
    let edit = |from: &str, to: &str| -> String {
        assert!(tail.contains(from), "{from}");
        format!("{head}{}", tail.replacen(from, to, 1))
    };
    fails_with(
        &edit(
            "actions/download-artifact@d3f86a106a0bac45b974a628896c90dbdf5c8093",
            "actions/download-artifact@v4",
        ),
        "is not pinned by a 40-hex commit",
    );
    fails_with(
        &edit("      contents: read\n", "      contents: write\n"),
        "are not exactly `contents: read`",
    );
    fails_with(
        &edit(
            "    permissions:\n      contents: read\n",
            "    Permissions: write-all\n",
        ),
        "is spelled with another case",
    );
    fails_with(
        &edit(
            "    permissions:\n      contents: read\n",
            "    permissions: >-\n      write-all\n",
        ),
        "a block scalar as the value of `permissions`",
    );
    fails_with(
        &edit(
            "          SEALED: ",
            &format!(
                "          T: ${{{{ {}.T }}}}\n          SEALED: ",
                "secrets"
            ),
        ),
        "names the `secrets` context",
    );
    fails_with(
        &edit("persist-credentials: false", "persist-credentials: true"),
        "keeps its credential",
    );
}

// MIS-0058 fix round 1 (review B2): the corpus ran as the runner's own user, so it could append
// to the runner's file-command files and take over the later steps, the seal included. It now
// runs as `corpus`, a user made for it with no sudo, after a step that proves it cannot reach
// the runner; every process of that user is ended before the runner copies and seals the
// report. And the review's cheap bypasses of the layout check: `|| true`, `continue-on-error`,
// `if: false`, and `xtask corpus` run in the report job for anything but checking the report.

/// How the replay step starts the harness, as the committed file writes it.
const AS_CORPUS: &str = "sudo -u corpus -H /usr/bin/env -i \\\n            HOME=/home/corpus";

/// Where `needle` is in the committed file, asserting it is there.
fn position(text: &str, needle: &str) -> usize {
    let found = text.find(needle);
    assert!(found.is_some(), "`{needle}` is not in the workflow");
    found.unwrap_or_default()
}

#[test]
fn the_corpus_runs_as_its_own_user_after_a_proof_and_is_sealed_once_its_processes_are_gone() {
    let text = committed();
    let proof = position(
        &text,
        "      - name: Prove the corpus user cannot reach the runner\n",
    );
    let replay = position(&text, AS_CORPUS);
    let harness = position(&text, "xtask corpus --report");
    let kill = position(&text, "sudo pkill -KILL -u corpus");
    let seal = position(&text, "        id: seal\n");
    let report = position(&text, "\n  report:\n");
    assert!(proof < replay, "the proof must run before the replay");
    assert!(replay < harness, "the harness must run as the corpus user");
    assert!(
        harness < kill && kill < seal,
        "the processes must end before the seal"
    );
    assert!(seal < report, "the seal is the replay job's");
    let proof_step = text.get(proof..replay).unwrap_or_default();
    for wanted in [
        "sudo -n true",
        "id -nG corpus",
        "dirname \"$GITHUB_ENV\"",
        "\"$GITHUB_ENV\" \"$GITHUB_PATH\"",
    ] {
        assert!(proof_step.contains(wanted), "{wanted}: {proof_step}");
    }
    assert!(
        text.contains("pgrep -u corpus"),
        "the end of the processes is not checked"
    );
    assert_eq!(text.matches("xtask corpus --report").count(), 1);
    assert!(!text.contains("continue-on-error"));
    assert!(!text.contains("|| true"));
    // The user is never given sudo or another group.
    for refused in ["sudoers", "usermod", "gpasswd", "--groups", " -G "] {
        assert!(!text.contains(refused), "{refused}");
    }
    assert!(problems(&text).is_empty(), "{:#?}", problems(&text));
}

#[test]
fn a_replay_that_is_not_isolated_from_the_runner_fails() {
    let text = committed();
    let edit = |from: &str, to: &str| -> String {
        assert!(text.contains(from), "{from}");
        text.replacen(from, to, 1)
    };
    // The harness as the runner, or with the runner's environment.
    let needle = "is not run as the corpus user";
    fails_with(
        &edit(AS_CORPUS, "/usr/bin/env \\\n            HOME=/home/corpus"),
        needle,
    );
    fails_with(
        &edit(
            AS_CORPUS,
            "sudo -u corpus -H /usr/bin/env \\\n            HOME=/home/corpus",
        ),
        needle,
    );
    fails_with(
        &edit(
            AS_CORPUS,
            "sudo -E -u corpus -H /usr/bin/env -i \\\n            HOME=/home/corpus",
        ),
        needle,
    );
    // A second replay as the runner.
    fails_with(
        &edit(
            "      # Whatever the replay's result",
            "      - run: target/release/xtask corpus --report \"$RUNNER_TEMP/x.json\"\n\n      # Whatever the replay's result",
        ),
        "more than once",
    );
    // No proof, a proof after the replay, or a proof that does not try sudo or the file commands.
    let proof_start = position(&text, "      # Run before the corpus");
    let proof_end = position(
        &text,
        "      - name: Replay the corpus as the corpus user\n",
    );
    let proof = text
        .get(proof_start..proof_end)
        .unwrap_or_default()
        .to_owned();
    let without = text.replacen(&proof, "", 1);
    let needle = "the proof that the corpus user cannot reach the runner";
    fails_with(&without, needle);
    let late = without.replacen(
        "      # Whatever the replay's result",
        &format!("{proof}      # Whatever the replay's result"),
        1,
    );
    fails_with(&late, needle);
    fails_with(&edit("as_corpus sudo -n true", "as_corpus true"), needle);
    fails_with(
        &edit("commands=\"$(dirname \"$GITHUB_ENV\")\"", "commands=/tmp"),
        needle,
    );
    fails_with(
        &edit("\"$GITHUB_ENV\" \"$GITHUB_PATH\" ", "\"$GITHUB_OUTPUT\" "),
        needle,
    );
    // The corpus user's processes are not ended before the seal.
    let unkilled = text.replace("pkill -KILL -u corpus", "pgrep -u corpus");
    fails_with(&unkilled, "does not end the corpus user's processes");
    // The seal taken as the corpus user, or from the corpus user's own file.
    fails_with(
        &edit(
            "$(sha256sum \"$report\"",
            "$(sudo -u corpus sha256sum \"$report\"",
        ),
        "the seal",
    );
    fails_with(
        &edit(
            "          report=\"$RUNNER_TEMP/corpus-sealed/corpus.json\"",
            "          report=/home/corpus/out/corpus.json",
        ),
        "the seal",
    );
    // The user given sudo or a group.
    fails_with(
        &edit(
            "--shell /bin/bash --user-group corpus",
            "--shell /bin/bash --user-group --groups sudo corpus",
        ),
        "gives the corpus user",
    );
    fails_with(
        &edit(
            "          echo corpus | sudo tee",
            "          echo 'corpus ALL=(ALL) NOPASSWD: ALL' | sudo tee /etc/sudoers.d/corpus\n          echo corpus | sudo tee",
        ),
        "gives the corpus user",
    );
}

#[test]
fn a_step_that_cannot_fail_or_never_runs_fails() {
    let text = committed();
    let edit = |from: &str, to: &str| -> String {
        assert!(text.contains(from), "{from}");
        text.replacen(from, to, 1)
    };
    for ignored in ["|| true", "|| :", "||true"] {
        fails_with(
            &edit(
                "sha256sum --check --strict",
                &format!("sha256sum --check --strict {ignored}"),
            ),
            "cannot fail",
        );
    }
    for (step, anchor) in [
        (
            "replay",
            "      - name: Replay the corpus as the corpus user\n",
        ),
        (
            "proof",
            "      - name: Prove the corpus user cannot reach the runner\n",
        ),
        ("check", "        id: check\n"),
        ("seal", "        id: seal\n"),
    ] {
        fails_with(
            &edit(
                anchor,
                &format!("{anchor}        continue-on-error: true\n"),
            ),
            "continue-on-error",
        );
        for never in [
            "false",
            "${{ false }}",
            "${{ 0 }}",
            "github.event_name == 'never'",
        ] {
            let edited = if step == "seal" {
                edit(
                    "        id: seal\n        if: ${{ always() }}\n",
                    &format!("        id: seal\n        if: {never}\n"),
                )
            } else {
                edit(anchor, &format!("{anchor}        if: {never}\n"))
            };
            fails_with(&edited, "an `if:`");
        }
    }
    // The week said to count whatever the report says.
    fails_with(
        &edit("echo \"counts=false\"", "echo \"counts=true\""),
        "whatever the report says",
    );
}

#[test]
fn the_report_job_runs_the_harness_only_to_check_the_report() {
    let text = committed();
    let at = text.find("\n  report:\n").unwrap_or(0);
    let (head, tail) = text.split_at(at);
    for extra in [
        "--only x",
        "--commits 1",
        "--work /tmp/w",
        "--check-manifests",
    ] {
        let from = "target/release/xtask corpus --check-report";
        assert!(tail.contains(from));
        let edited = format!(
            "{head}{}",
            tail.replacen(
                from,
                &format!("target/release/xtask corpus {extra}\n          {from}"),
                1
            )
        );
        fails_with(&edited, "the report job runs the corpus or its tools");
    }
}

/// MIS-0063 J2 (NB-0112 N8): the names of variables under `env:` are the file's own, whatever
/// they are called; the case rule still holds for every key outside `env:`.
#[test]
fn an_env_variable_named_like_a_keyword_is_accepted_but_a_key_is_not() {
    for name in ["PATH", "NAME", "ID", "RUN"] {
        let found = problems(&with_env(&format!("{name}: value")));
        assert!(found.is_empty(), "{name}: {found:#?}");
    }
    let text = committed();
    let bound = "    timeout-minutes: 360\n";
    assert!(text.contains(bound));
    for key in ["PATH", "NAME", "ID", "RUN"] {
        let job = text.replacen(bound, &format!("{bound}    {key}: value\n"), 1);
        fails_with(&job, "is spelled with another case");
    }
    // A step key after an `env:` block is a step key again.
    let after = text.replacen(
        "          CODEBASE_BIN: /opt/corpus/bin/codebase\n        run: |",
        "          CODEBASE_BIN: /opt/corpus/bin/codebase\n        RUN: |",
        1,
    );
    assert_ne!(after, text);
    fails_with(&after, "is spelled with another case");
}

/// MIS-0063 J2 (NB-0112 N1): after the proof, a step of `replay` that changes a mode, an owner,
/// a group or an ACL could reopen the file commands or `$RUNNER_TEMP`; only the committed ones
/// pass.
#[test]
fn a_permission_change_after_the_proof_fails() {
    let text = committed();
    for wanted in COMMITTED_AFTER_PROOF {
        assert!(text.contains(wanted), "the committed file lacks `{wanted}`");
    }
    let anchor = "      # The seal is taken by the runner from its own copy";
    assert!(text.contains(anchor));
    for command in [
        "sudo chmod -R a+w \"$RUNNER_TEMP\"",
        "chmod 0666 \"$GITHUB_ENV\"",
        "/usr/bin/chmod o+w \"$GITHUB_PATH\"",
        "sudo chown corpus \"$RUNNER_TEMP\"",
        "sudo chgrp corpus \"$GITHUB_ENV\"",
        "sudo setfacl -m u:corpus:rw \"$GITHUB_ENV\"",
        "sudo install -m 0666 /dev/null \"$GITHUB_ENV\"",
        "sudo install -dm 0777 \"$RUNNER_TEMP\"",
        "sudo install --mode=0777 /dev/null \"$GITHUB_ENV\"",
    ] {
        let step = format!(
            "      - name: Reopen\n        shell: bash\n        run: {command}\n\n{anchor}"
        );
        let edited = text.replacen(anchor, &step, 1);
        fails_with(&edited, "after the proof");
    }
    // A committed command with other arguments is not the committed command.
    let widened = text.replacen(
        "chmod 0400 \"$RUNNER_TEMP/corpus-sealed/corpus.json\"",
        "chmod 0666 \"$RUNNER_TEMP/corpus-sealed/corpus.json\"",
        1,
    );
    assert_ne!(widened, text);
    fails_with(&widened, "after the proof");
    // Before the proof the job sets up the corpus user's tools: not refused.
    assert!(problems(&text).is_empty());
}
