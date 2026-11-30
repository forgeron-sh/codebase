//! Delegate rules (design/03 section 3.5): an external tool owns the rule. The rule names a task
//! of the contract; the task runs as a subprocess at the root of the repository, with a strict
//! environment, and its output becomes findings. Codebase decides which tool runs with which
//! configuration and proves, through the pass and fail fixtures of the rule ([`certify`]), that
//! the tool still catches what it should.
//!
//! What is fixed here:
//!
//! - The command line of a task (`run`) is split into words by Codebase: single or double quotes
//!   group a word, nothing else is interpreted (no shell, no `&&`, no variables, no globs). A
//!   `script` task needs a shell and is not supported.
//! - The environment of the process is the allow-list: `PATH`, the variables named by `pass` or
//!   `hashed` in `[env]` and in the task, and on Windows the few the system needs to start a
//!   program ([`WINDOWS_SYSTEM_VARIABLES`]). The rest of the environment of Codebase is not inherited.
//! - The program is found on the `PATH` of the host (with the `PATHEXT` extensions on Windows,
//!   so that `.cmd` shims are found). A program that is not there is
//!   [`Failure::Environment`] with the command that installs it, never a pass.
//! - A task that runs longer than its `timeout` (ten minutes without one) is killed.
//! - `parse` says how the output is read: `exit-code` (a failing exit is one finding), `sarif`
//!   (the results of a SARIF document) or `json:depcruise` (the violations of dependency-cruiser).
//!   What a structured output has that a finding has no field for is kept in `detail`.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use codebase_model::Finding;
use codebase_model::contract::{Contract, Date, Diagnostic, Location, Rule, Severity, Task};
use serde_json::Value;

use crate::meta::{Meta, Place};
use crate::selftest::{Expected, compare};
use crate::{Failure, codes};

/// Where a delegate rule runs: the directory of the repository and the environment of the
/// process that asks, from which the allow-list is taken.
#[derive(Clone, Debug)]
pub struct Host {
    /// The root of the repository: the working directory of every task.
    pub root: PathBuf,
    /// The environment of Codebase itself (`std::env::vars_os`).
    pub environment: BTreeMap<OsString, OsString>,
}

impl Host {
    /// A host at `root` with the environment of the current process.
    #[must_use]
    pub fn from_process(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            environment: std::env::vars_os().collect(),
        }
    }
}

/// How the output of a task becomes findings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Parse {
    ExitCode,
    Sarif,
    Depcruise,
}

/// A `delegate = { ... }`, checked.
#[derive(Clone, Debug)]
pub(crate) struct Spec {
    pub(crate) task: String,
    pub(crate) selftest: Option<String>,
    pub(crate) parse: Parse,
}

const PARSE_MODES: &str = "`exit-code`, `sarif` or `json:depcruise`";

impl Spec {
    /// Reads the `delegate` of a rule; the error says what is wrong with `parse`.
    pub(crate) fn of(rule: &Rule) -> Option<Result<Self, String>> {
        let delegate = rule.delegate.as_ref()?;
        let parse = match delegate.parse.as_deref() {
            None | Some("exit-code") => Ok(Parse::ExitCode),
            Some("sarif") => Ok(Parse::Sarif),
            Some("json:depcruise") => Ok(Parse::Depcruise),
            Some(other) => Err(format!(
                "rule `{}` asks to parse the output as `{other}`, which is not one of {PARSE_MODES}",
                rule.id
            )),
        };
        Some(parse.map(|parse| Self {
            task: delegate.task.clone(),
            selftest: delegate.selftest.clone(),
            parse,
        }))
    }
}

const ARGUMENT_WHY: &str = "a delegate rule runs a task of the contract and reads its output";

fn invalid(what: String, fix: &str, location: Option<Location>) -> Failure {
    Failure::Contract(vec![Diagnostic::new(
        codes::ARGUMENT,
        what,
        ARGUMENT_WHY,
        fix,
        location,
    )])
}

/// A command line split into words.
///
/// # Errors
///
/// A quote that is never closed.
pub fn split_command(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') if matches!(chars.peek(), Some('"')) => {
                word.push('"');
                chars.next();
            }
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, c) => {
                word.push(c);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return Err("a quote is never closed".to_owned());
    }
    if started {
        words.push(word);
    }
    Ok(words)
}

/// The command that installs a tool, for the message of a tool that is missing.
#[must_use]
pub fn install_hint(program: &str) -> String {
    let stem = program.strip_suffix(".exe").unwrap_or(program);
    match stem {
        "depcruise" | "dependency-cruise" | "dependency-cruiser" => {
            "npm install --save-dev dependency-cruiser, then put node_modules/.bin on the PATH of the task".to_owned()
        }
        "knip" => "npm install --save-dev knip, then put node_modules/.bin on the PATH of the task".to_owned(),
        "cargo-deny" => "cargo install cargo-deny --locked".to_owned(),
        "gitleaks" => "install gitleaks (https://github.com/gitleaks/gitleaks#installing, for example `brew install gitleaks`) and put it on the PATH".to_owned(),
        other => format!("install `{other}` and make it available on the PATH"),
    }
}

/// The environment variable `name` of `environment`, with the case of the name ignored on
/// Windows, where variables have no case.
fn lookup<'a>(environment: &'a BTreeMap<OsString, OsString>, name: &str) -> Option<&'a OsString> {
    if cfg!(windows) {
        environment
            .iter()
            .find(|(key, _)| key.to_string_lossy().eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    } else {
        environment.get(OsStr::new(name))
    }
}

/// What Windows itself needs to start a program: the one list of the variables kept on Windows
/// besides an allow-list, by the delegate rules, `codebase exec --strict` and the tasks of
/// `codebase run` (MIS-0030, `docs/exec.md`, which gives the evidence for each name). Unused on
/// Unix. Nothing that holds a credential is ever added.
pub const WINDOWS_SYSTEM_VARIABLES: [&str; 5] = [
    // Without it Node, npm and npx abort at start-up (CSPRNG assertion, exit 134).
    "SystemRoot",
    // Kept so the delegate rules keep what they passed before MIS-0030 (owner, 2026-11-30).
    "WINDIR",
    // Kept so the delegate rules keep what they passed before MIS-0030 (owner, 2026-11-30).
    "PATHEXT",
    // Without TMP and TEMP, GetTempPath falls back to USERPROFILE, then the Windows directory.
    "TEMP",
    // Read first by GetTempPath: keeping it keeps the temporary directory the user chose.
    "TMP",
];

/// The environment of the process of a task: the allow-list, taken from `environment`.
fn child_environment(
    contract: &Contract,
    task: &Task,
    environment: &BTreeMap<OsString, OsString>,
) -> Vec<(String, OsString)> {
    let mut names: Vec<String> = vec!["PATH".to_owned()];
    for env in [contract.env.as_ref(), task.env.as_ref()]
        .into_iter()
        .flatten()
    {
        names.extend(env.pass.iter().cloned());
        names.extend(env.hashed.iter().cloned());
    }
    if cfg!(windows) {
        names.extend(
            WINDOWS_SYSTEM_VARIABLES
                .iter()
                .map(|name| (*name).to_owned()),
        );
    }
    names.sort();
    names.dedup();
    names
        .into_iter()
        .filter_map(|name| lookup(environment, &name).map(|value| (name, value.clone())))
        .collect()
}

#[cfg(unix)]
fn is_runnable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_runnable(path: &Path) -> bool {
    path.is_file()
}

/// The file `program` stands for: a path is taken as it is (relative to `root`), a name is
/// looked for in the directories of `PATH`, with the extensions of `PATHEXT` on Windows.
fn find_program(
    program: &str,
    root: &Path,
    environment: &BTreeMap<OsString, OsString>,
) -> Option<PathBuf> {
    let extensions: Vec<String> = if cfg!(windows) {
        let list = lookup(environment, "PATHEXT").map_or_else(
            || ".COM;.EXE;.BAT;.CMD".to_owned(),
            |v| v.to_string_lossy().into_owned(),
        );
        let extensions: Vec<String> = list
            .split(';')
            .filter(|e| !e.is_empty())
            .map(str::to_owned)
            .collect();
        // npm installs `tool` (a shell script, which Windows cannot run), `tool.cmd` and
        // `tool.ps1` side by side: the bare name is only tried when it already carries one of
        // the executable extensions, so that `tool` resolves to `tool.cmd`.
        let lower = program.to_ascii_lowercase();
        let has_extension = extensions
            .iter()
            .any(|e| lower.ends_with(&e.to_ascii_lowercase()));
        let mut all = Vec::new();
        if has_extension {
            all.push(String::new());
        }
        all.extend(extensions);
        all
    } else {
        vec![String::new()]
    };
    let candidates = |dir: &Path| -> Option<PathBuf> {
        extensions.iter().find_map(|extension| {
            let mut name = OsString::from(program);
            name.push(extension);
            let path = dir.join(name);
            is_runnable(&path).then_some(path)
        })
    };
    if program.contains('/') || program.contains('\\') {
        return candidates(root);
    }
    let path = lookup(environment, "PATH")?;
    std::env::split_paths(path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .find_map(|dir| candidates(&dir))
}

/// `30s`, `5m`, `1h`, `500ms`.
fn parse_duration(text: &str) -> Option<Duration> {
    let (digits, unit) = text.split_at(text.find(|c: char| !c.is_ascii_digit())?);
    let n: u64 = digits.parse().ok()?;
    match unit {
        "ms" => Some(Duration::from_millis(n)),
        "s" => Some(Duration::from_secs(n)),
        "m" => Some(Duration::from_secs(n.checked_mul(60)?)),
        "h" => Some(Duration::from_secs(n.checked_mul(3600)?)),
        _ => None,
    }
}

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);

/// How a task ended.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Ended {
    Exited(i32),
    Signal,
    TimedOut(String),
}

/// What a task printed and how it ended.
#[derive(Debug)]
struct Outcome {
    ended: Ended,
    stdout: String,
    stderr: String,
    /// The command line of the task, for the fix of a finding.
    command: String,
}

impl Outcome {
    fn success(&self) -> bool {
        self.ended == Ended::Exited(0)
    }

    fn how(&self) -> String {
        match &self.ended {
            Ended::Exited(code) => format!("exited with status {code}"),
            Ended::Signal => "was stopped by a signal".to_owned(),
            Ended::TimedOut(after) => format!("timed out after {after}"),
        }
    }

    /// Standard output, then standard error.
    fn output(&self) -> Option<String> {
        let joined = match (self.stdout.is_empty(), self.stderr.is_empty()) {
            (true, true) => return None,
            (false, true) => self.stdout.clone(),
            (true, false) => self.stderr.clone(),
            (false, false) => format!("{}\n{}", self.stdout, self.stderr),
        };
        Some(joined)
    }
}

/// Text from a process: lossy UTF-8, one `\n` per line break, no trailing blank space.
fn clean(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim_end()
        .to_owned()
}

fn read_all(mut pipe: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = pipe.read_to_end(&mut bytes);
        sender
            .send(if read.is_ok() { bytes } else { Vec::new() })
            .ok();
    });
    receiver
}

/// Finds the task `name` and its parts, or says what is wrong with it.
fn task_of<'a>(
    contract: &'a Contract,
    rule: &str,
    name: &str,
    location: Option<Location>,
) -> Result<(&'a Task, Vec<String>, String), Failure> {
    let Some(task) = contract.tasks.get(name) else {
        return Err(invalid(
            format!(
                "rule `{rule}` delegates to the task `{name}`, which the contract does not define"
            ),
            &format!("define `[tasks.{name}]` with a `run` command, or name another task"),
            location,
        ));
    };
    let line = match (&task.run, &task.script) {
        (Some(run), None) => run.as_str(),
        (None, Some(_)) | (Some(_), Some(_)) => {
            return Err(invalid(
                format!("the task `{name}` of rule `{rule}` is a `script`, which needs a shell"),
                &format!(
                    "give `[tasks.{name}]` a `run` command line instead: delegate tasks run without a shell"
                ),
                location,
            ));
        }
        (None, None) => {
            return Err(invalid(
                format!("the task `{name}` of rule `{rule}` has no `run` command"),
                &format!("add `run = \"<the tool> <its arguments>\"` to `[tasks.{name}]`"),
                location,
            ));
        }
    };
    let words = split_command(line).map_err(|problem| {
        invalid(
            format!("the `run` of the task `{name}` is not a command line: {problem}"),
            "close the quote, or remove it",
            location,
        )
    })?;
    if words.is_empty() {
        return Err(invalid(
            format!("the `run` of the task `{name}` is empty"),
            &format!("write the command in `[tasks.{name}]`"),
            location,
        ));
    }
    Ok((task, words, line.to_owned()))
}

/// Runs a task and waits for it.
fn execute(
    contract: &Contract,
    rule: &str,
    name: &str,
    host: &Host,
    location: Option<Location>,
) -> Result<Outcome, Failure> {
    let (task, words, line) = task_of(contract, rule, name, location)?;
    let timeout = match task.timeout.as_deref() {
        None => DEFAULT_TIMEOUT,
        Some(text) => parse_duration(text).ok_or_else(|| {
            invalid(
                format!("the timeout `{text}` of the task `{name}` is not a duration"),
                "write a duration such as `500ms`, `30s`, `5m` or `1h`",
                location,
            )
        })?,
    };
    let mut words = words.into_iter();
    let program = words.next().unwrap_or_default();
    let missing = || Failure::Environment {
        rule: rule.to_owned(),
        install: install_hint(&program),
        program: program.clone(),
    };
    let resolved = find_program(&program, &host.root, &host.environment).ok_or_else(missing)?;
    let mut command = Command::new(resolved);
    command
        .args(words)
        .current_dir(&host.root)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in child_environment(contract, task, &host.environment) {
        command.env(key, value);
    }
    let mut child = command.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            missing()
        } else {
            Failure::Source {
                path: String::new(),
                message: format!("cannot start `{program}` for rule `{rule}`: {error}"),
            }
        }
    })?;
    let stdout = child.stdout.take().map(read_all);
    let stderr = child.stderr.take().map(read_all);
    let started = Instant::now();
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                break status.code().map_or(Ended::Signal, Ended::Exited);
            }
            Ok(None) if started.elapsed() >= timeout => {
                child.kill().ok();
                child.wait().ok();
                break Ended::TimedOut(
                    task.timeout
                        .clone()
                        .unwrap_or_else(|| format!("{}s", DEFAULT_TIMEOUT.as_secs())),
                );
            }
            Ok(None) => thread::sleep(Duration::from_millis(5)),
            Err(error) => {
                return Err(Failure::Source {
                    path: String::new(),
                    message: format!("cannot wait for `{program}`: {error}"),
                });
            }
        }
    };
    // A tool that left a process behind may hold the pipes open: wait for the output a little,
    // not for ever.
    let collect = |receiver: Option<mpsc::Receiver<Vec<u8>>>| {
        receiver
            .and_then(|r| r.recv_timeout(Duration::from_secs(5)).ok())
            .unwrap_or_default()
    };
    Ok(Outcome {
        ended,
        stdout: clean(&collect(stdout)),
        stderr: clean(&collect(stderr)),
        command: line,
    })
}

/// The less serious of two severities.
fn lower(a: Severity, b: Severity) -> Severity {
    let rank = |severity: Severity| match severity {
        Severity::Error => 2,
        Severity::Warning => 1,
        Severity::Info => 0,
    };
    if rank(a) <= rank(b) { a } else { b }
}

fn failed(meta: &Meta, outcome: &Outcome, task: &str) -> Finding {
    let mut finding = meta.finding(
        codes::DELEGATE_FAILED,
        format!("task `{task}` of rule `{}` {}", meta.id, outcome.how()),
        "the tool that owns this rule says the repository does not conform",
        format!("run `{}` and fix what it reports", outcome.command),
        Place::default(),
    );
    finding.detail = outcome.output();
    finding
}

fn unreadable(meta: &Meta, outcome: &Outcome, task: &str, problem: &str) -> Finding {
    let mut finding = meta.finding(
        codes::DELEGATE_OUTPUT,
        format!(
            "the output of task `{task}` of rule `{}` is not what `parse` expects: {problem}",
            meta.id
        ),
        "a tool whose output cannot be read cannot be trusted to have found nothing",
        format!(
            "run `{}` and check that its output matches the `parse` of the rule",
            outcome.command
        ),
        Place::default(),
    );
    finding.detail = outcome.output();
    finding
}

/// A path from a tool, as a repository path: no `file://`, percent-decoded, `/` separators,
/// relative to `root` when it is inside it.
fn repo_path(uri: &str, root: &Path) -> String {
    let stripped = uri.strip_prefix("file:///").map_or(uri, |rest| {
        if rest.contains(':') {
            rest
        } else {
            uri.strip_prefix("file://").unwrap_or(uri)
        }
    });
    let mut bytes = Vec::new();
    let raw = stripped.as_bytes();
    let mut index = 0;
    while let Some(&byte) = raw.get(index) {
        let hex = |offset: usize| {
            raw.get(index + offset)
                .and_then(|b| char::from(*b).to_digit(16))
        };
        match (byte, hex(1), hex(2)) {
            (b'%', Some(high), Some(low)) => {
                bytes.push(u8::try_from(high * 16 + low).unwrap_or(b'?'));
                index += 3;
            }
            _ => {
                bytes.push(byte);
                index += 1;
            }
        }
    }
    let decoded = String::from_utf8_lossy(&bytes).replace('\\', "/");
    let root = root.to_string_lossy().replace('\\', "/");
    let root = root.trim_end_matches('/');
    let relative = decoded
        .strip_prefix(&format!("{root}/"))
        .unwrap_or(&decoded);
    relative.strip_prefix("./").unwrap_or(relative).to_owned()
}

fn text_of<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value.pointer(pointer).and_then(Value::as_str)
}

fn sarif_findings(
    meta: &Meta,
    outcome: &Outcome,
    root: &Path,
    document: &Value,
) -> Result<Vec<Finding>, String> {
    let runs = document
        .get("runs")
        .and_then(Value::as_array)
        .ok_or("the document has no `runs`")?;
    let mut found = Vec::new();
    for run in runs {
        let tool = text_of(run, "/tool/driver/name").unwrap_or("the tool");
        let Some(results) = run.get("results").and_then(Value::as_array) else {
            continue;
        };
        for result in results {
            let rule_id = result.get("ruleId").and_then(Value::as_str);
            let text = text_of(result, "/message/text")
                .or_else(|| text_of(result, "/message/markdown"))
                .map_or_else(|| format!("reported by {tool}"), str::to_owned);
            let message = rule_id.map_or_else(|| text.clone(), |id| format!("{text} ({id})"));
            let level = result.get("level").and_then(Value::as_str);
            let severity = match level {
                Some("warning") => lower(meta.severity, Severity::Warning),
                Some("note" | "none") => lower(meta.severity, Severity::Info),
                Some(_) | None => meta.severity,
            };
            let path = text_of(result, "/locations/0/physicalLocation/artifactLocation/uri")
                .map(|uri| repo_path(uri, root));
            let line = result
                .pointer("/locations/0/physicalLocation/region/startLine")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok());
            let place = Place {
                project: None,
                path: path.as_deref(),
                line,
            };
            let mut finding = meta.finding(
                codes::DELEGATE_FINDING,
                message,
                "the tool that owns this rule reports it",
                format!("see the output of `{}`", outcome.command),
                place,
            );
            finding.severity = severity;
            let mut detail = vec![format!("tool: {tool}")];
            if let Some(id) = rule_id {
                detail.push(format!("rule: {id}"));
            }
            if let Some(level) = level {
                detail.push(format!("level: {level}"));
            }
            finding.detail = Some(detail.join("\n"));
            found.push(finding);
        }
    }
    Ok(found)
}

fn depcruise_findings(
    meta: &Meta,
    outcome: &Outcome,
    document: &Value,
) -> Result<Vec<Finding>, String> {
    let violations = document
        .pointer("/summary/violations")
        .and_then(Value::as_array)
        .ok_or("the document has no `summary.violations`")?;
    let mut found = Vec::new();
    for violation in violations {
        let name = text_of(violation, "/rule/name").unwrap_or("unnamed");
        let severity = match text_of(violation, "/rule/severity") {
            Some("ignore") => continue,
            Some("warn") => lower(meta.severity, Severity::Warning),
            Some("info") => lower(meta.severity, Severity::Info),
            Some(_) | None => meta.severity,
        };
        let kind = text_of(violation, "/type").unwrap_or("dependency");
        let from = text_of(violation, "/from").unwrap_or("");
        let to = text_of(violation, "/to").filter(|to| *to != from);
        let message = match (kind, to) {
            ("dependency", Some(to)) => {
                format!("`{from}` imports `{to}`, which rule `{name}` forbids")
            }
            ("cycle", _) => format!("`{from}` is part of a dependency cycle (rule `{name}`)"),
            (_, Some(to)) => format!("`{from}` breaks rule `{name}` towards `{to}`"),
            (_, None) => format!("`{from}` breaks rule `{name}`"),
        };
        let mut detail = vec![
            "tool: dependency-cruiser".to_owned(),
            format!("rule: {name}"),
            format!("type: {kind}"),
        ];
        if let Some(to) = to {
            detail.push(format!("to: {to}"));
        }
        if let Some(cycle) = violation.get("cycle").and_then(Value::as_array) {
            let mut names = vec![from.to_owned()];
            names.extend(
                cycle
                    .iter()
                    .filter_map(|step| text_of(step, "/name").map(str::to_owned)),
            );
            detail.push(format!("cycle: {}", names.join(" -> ")));
        }
        let mut finding = meta.finding(
            codes::DELEGATE_FINDING,
            message,
            "the rule `{name}` of dependency-cruiser says so"
                .replace("{name}", name)
                .as_str(),
            format!("see the output of `{}`", outcome.command),
            Place {
                project: None,
                path: (!from.is_empty()).then_some(from),
                line: None,
            },
        );
        finding.severity = severity;
        finding.detail = Some(detail.join("\n"));
        found.push(finding);
    }
    Ok(found)
}

/// Runs the task of a delegate rule and reads its output; the self-test is not run.
fn task_findings(
    contract: &Contract,
    meta: &Meta,
    spec: &Spec,
    host: &Host,
    location: Option<Location>,
) -> Result<Vec<Finding>, Failure> {
    let outcome = execute(contract, &meta.id, &spec.task, host, location)?;
    if matches!(outcome.ended, Ended::TimedOut(_) | Ended::Signal) {
        return Ok(vec![failed(meta, &outcome, &spec.task)]);
    }
    let parsed: Option<Result<Vec<Finding>, String>> = match spec.parse {
        Parse::ExitCode => None,
        Parse::Sarif | Parse::Depcruise if outcome.stdout.is_empty() && outcome.success() => {
            return Ok(Vec::new());
        }
        Parse::Sarif | Parse::Depcruise => Some(
            serde_json::from_str::<Value>(&outcome.stdout)
                .map_err(|error| format!("it is not JSON ({error})"))
                .and_then(|document| match spec.parse {
                    Parse::Sarif => sarif_findings(meta, &outcome, &host.root, &document),
                    Parse::Depcruise | Parse::ExitCode => {
                        depcruise_findings(meta, &outcome, &document)
                    }
                }),
        ),
    };
    match parsed {
        None if outcome.success() => Ok(Vec::new()),
        None => Ok(vec![failed(meta, &outcome, &spec.task)]),
        Some(Ok(found)) if found.is_empty() && !outcome.success() => {
            Ok(vec![failed(meta, &outcome, &spec.task)])
        }
        Some(Ok(found)) => Ok(found),
        Some(Err(_)) if !outcome.success() => Ok(vec![failed(meta, &outcome, &spec.task)]),
        Some(Err(problem)) => Ok(vec![unreadable(meta, &outcome, &spec.task, &problem)]),
    }
}

/// The self-test task of a delegate rule, when it fails.
fn selftest_findings(
    contract: &Contract,
    meta: &Meta,
    spec: &Spec,
    host: &Host,
    location: Option<Location>,
) -> Result<Vec<Finding>, Failure> {
    let Some(name) = &spec.selftest else {
        return Ok(Vec::new());
    };
    let outcome = execute(contract, &meta.id, name, host, location)?;
    if outcome.success() {
        return Ok(Vec::new());
    }
    let mut finding = meta.finding(
        codes::DELEGATE_SELFTEST,
        format!(
            "the self-test `{name}` of rule `{}` {}: the rule is not certified",
            meta.id,
            outcome.how()
        ),
        "a delegated rule counts only while its self-test proves the tool still catches what it should",
        format!("run `{}` and fix what it reports", outcome.command),
        Place::default(),
    );
    finding.detail = outcome.output();
    Ok(vec![finding])
}

/// Runs a delegate rule: its task, then its self-test.
pub(crate) fn run(
    contract: &Contract,
    meta: &Meta,
    spec: &Spec,
    host: &Host,
    location: Option<Location>,
) -> Result<Vec<Finding>, Failure> {
    let mut found = task_findings(contract, meta, spec, host, location)?;
    found.extend(selftest_findings(contract, meta, spec, host, location)?);
    Ok(found)
}

/// The delegate rule `id` of `contract`, ready to run.
fn rule_of(contract: &Contract, id: &str, now: Date) -> Result<(Meta, Spec), Failure> {
    let Some(rule) = contract.rule.iter().find(|rule| rule.id == id) else {
        return Err(invalid(
            format!("the contract has no rule `{id}`"),
            "name a `[[rule]]` of the contract",
            None,
        ));
    };
    let policy = contract.policy.as_ref().and_then(|p| p.severity_default);
    match Spec::of(rule) {
        Some(Ok(spec)) => Ok((Meta::of_rule(rule, policy, now), spec)),
        Some(Err(problem)) => Err(invalid(problem, &format!("use one of {PARSE_MODES}"), None)),
        None => Err(invalid(
            format!("rule `{id}` is not a delegate rule"),
            "a delegate rule has `delegate = { task = \"...\" }`",
            None,
        )),
    }
}

/// Runs the task of the delegate rule `rule` in `host.root` and returns its findings, in the
/// order of the report. The self-test task of the rule is not run: certification
/// ([`certify`]) works from the pass and fail fixtures instead.
///
/// # Errors
///
/// [`Failure::Contract`] when the rule or its task is wrong, [`Failure::Environment`] when the
/// tool is not on the `PATH`.
pub fn run_rule(
    contract: &Contract,
    rule: &str,
    host: &Host,
    now: Date,
) -> Result<Vec<Finding>, Failure> {
    let (meta, spec) = rule_of(contract, rule, now)?;
    let mut found = task_findings(contract, &meta, &spec, host, None)?;
    found.sort_by(|a, b| a.order().cmp(&b.order()));
    found.dedup();
    Ok(found)
}

/// Certifies the delegate rule `rule`: the tool must give no finding on the `pass` tree and
/// exactly the `expected` findings on the `fail` tree. Returns what is wrong, one line each,
/// empty when the rule is certified.
///
/// # Errors
///
/// As [`run_rule`]: a tool that is missing is not a failed certification but a failure of the
/// environment.
pub fn certify(
    contract: &Contract,
    rule: &str,
    pass: &Path,
    fail: &Path,
    expected: &[Expected],
    environment: &BTreeMap<OsString, OsString>,
    now: Date,
) -> Result<Vec<String>, Failure> {
    let on = |root: &Path| Host {
        root: std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf()),
        environment: environment.clone(),
    };
    let mut problems = Vec::new();
    for finding in run_rule(contract, rule, &on(pass), now)? {
        let place = match (&finding.path, finding.line) {
            (Some(path), Some(line)) => format!(" ({path}:{line})"),
            (Some(path), None) => format!(" ({path})"),
            (None, _) => String::new(),
        };
        problems.push(format!(
            "pass: the rule fires on the conform fixture: {}{place}",
            finding.message
        ));
    }
    let found = run_rule(contract, rule, &on(fail), now)?;
    let refs: Vec<&Finding> = found.iter().collect();
    if let Err(differences) = compare(expected, &refs) {
        problems.extend(differences.into_iter().map(|d| format!("fail: {d}")));
    }
    Ok(problems)
}
