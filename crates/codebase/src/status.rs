//! `codebase status [--json] [--latest] [--today <date>]`: the status report of the
//! repository in the current directory, `codebase-status/1` (design/09 section 2, MIS-0062).
//!
//! It reads and never writes: not in the repository, not in `.codebase/`. It needs no network
//! unless `--latest` asks the sources of the layers for their latest version, with the logic
//! of `codebase check-update`. The report is data: the exit code is 0 whatever the
//! conformance (gating is `codebase check`'s job); 2 when `codebase.toml` is missing (CBK-0707),
//! 4 when `git` is missing or this is no git repository (CBK-0708). A contract or a lock that
//! exists but cannot be loaded is `conformance.status = "error"`, so that a fleet can list the
//! repository as broken.
//!
//! The conformance is the evaluation of `codebase check` itself, run as a child process of
//! this binary with the same date: the same rules, waivers and clock, and a failure that
//! becomes the one-line reason of the report instead of a diagnostic on standard error. The
//! strict mode and the delegate rules are not run.

use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

use codebase_contract::{Contract, Date, Diagnostic, ToolchainEntry};
use codebase_model::CONTRACT_FILE;
use codebase_status::{
    Behind, Ci, CodebaseInfo, Conformance, ENVIRONMENT, FindingInput, Forge, LayerEntry,
    NOT_ENROLLED, ProjectInput, Projects, Repo, STATUS_SCHEMA, Severity, Status, StatusReport,
    ToolchainEntry as Pin, WaiverEntry, WaiverInput, ci_run_url, parse_remote, projects,
    rfc3339_utc, tally, waivers,
};
use codebase_template::{Lock, LockedLayer};
use codebase_vcs::{GitSource, head_commit};
use serde_json::Value;

use crate::check::{clock, load_contract_with_fragments};
use crate::check_update::Latest;
use crate::layers::Failure;
use crate::scaffold::LOCK_FILE;
use crate::workspace::{EXIT_CONTRACT, EXIT_ENVIRONMENT, fail, load_model};

/// The schema number of the contract the report says it reads.
const CONTRACT_SCHEMA: u32 = 1;

/// What the command line asked for.
pub(crate) struct Options {
    pub(crate) json: bool,
    pub(crate) latest: bool,
    /// Today's date; the system clock when absent.
    pub(crate) today: Option<Date>,
}

/// `codebase status`.
pub(crate) fn run(options: &Options) -> ExitCode {
    let report = match build(options) {
        Ok(report) => report,
        Err(code) => return code,
    };
    if options.json {
        print!("{}", report.to_json());
    } else {
        print!("{}", report.to_text());
    }
    ExitCode::SUCCESS
}

/// A non-empty environment variable.
fn var(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.is_empty())
}

/// One line of a `git` command that succeeded, with no machine configuration in the way.
fn git_line(args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

/// Reports a problem of the environment (exit 4) or of the repository (exit 2).
fn problem(code: &'static str, what: String, why: &str, fix: &str, exit: u8) -> ExitCode {
    fail(
        CONTRACT_FILE,
        "",
        &[Diagnostic::new(code, what, why, fix, None)],
        exit,
    )
}

fn environment(what: String) -> ExitCode {
    problem(
        ENVIRONMENT,
        what,
        "the report describes a commit of a git repository",
        "run the command inside a git repository that has a commit (`git init` and `git commit` make one), with `git` installed",
        EXIT_ENVIRONMENT,
    )
}

/// What `codebase check` said, or why it could not say it.
enum Checked {
    Evaluated {
        errors: usize,
        warnings: usize,
        rules: usize,
        findings: Vec<FindingInput>,
    },
    Failed(String),
}

/// The first line of the first diagnostic of `codebase check` on standard error: its `what`.
fn what_of(stderr: &str) -> String {
    let first = stderr.lines().next().unwrap_or("").trim();
    let what = match (first.find("]: "), first.starts_with("error[")) {
        (Some(at), true) => first.get(at + 3..).unwrap_or(first),
        _ => first,
    };
    if what.is_empty() {
        "codebase check failed without a diagnostic".to_owned()
    } else {
        what.to_owned()
    }
}

fn severity(text: &str) -> Severity {
    match text {
        "error" => Severity::Error,
        "warning" => Severity::Warning,
        _ => Severity::Info,
    }
}

/// `codebase check --format json` over this repository, as this binary runs it.
fn check(today: Date) -> Checked {
    let program = match env::current_exe() {
        Ok(program) => program,
        Err(error) => return Checked::Failed(format!("cannot find this program: {error}")),
    };
    let output = Command::new(program)
        .args(["check", "--format", "json", "--today", &today.to_string()])
        .stdin(std::process::Stdio::null())
        .output();
    let output = match output {
        Ok(output) => output,
        Err(error) => return Checked::Failed(format!("cannot run `codebase check`: {error}")),
    };
    // 0 conform, 1 non-conform: a report on standard output. Anything else is a failure.
    if !matches!(output.status.code(), Some(0 | 1)) {
        return Checked::Failed(what_of(&String::from_utf8_lossy(&output.stderr)));
    }
    let Ok(document) = serde_json::from_slice::<Value>(&output.stdout) else {
        return Checked::Failed("`codebase check` printed no report".to_owned());
    };
    let number = |key: &str| {
        document
            .get("summary")
            .and_then(|summary| summary.get(key))
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(0)
    };
    let text =
        |finding: &Value, key: &str| finding.get(key).and_then(Value::as_str).map(str::to_owned);
    let findings = document
        .get("findings")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|finding| FindingInput {
                    rule: text(finding, "rule").unwrap_or_default(),
                    severity: severity(&text(finding, "severity").unwrap_or_default()),
                    project: text(finding, "project"),
                    path: text(finding, "path"),
                    message: text(finding, "message").unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    Checked::Evaluated {
        errors: number("errors"),
        warnings: number("warnings"),
        rules: number("rules"),
        findings,
    }
}

/// The contract and the model of the repository, when they load: waivers, toolchains, projects.
struct Loaded {
    contract: Contract,
    projects: Projects,
}

fn load(today: Date) -> Result<Loaded, String> {
    let (contract, text, _) = load_contract_with_fragments(today)
        .map_err(|_| "the contract cannot be loaded".to_owned())?;
    let (_, workspace) = load_model(&contract, &text)
        .map_err(|_| "the workspace model cannot be built".to_owned())?;
    let inputs: Vec<ProjectInput> = workspace
        .projects
        .iter()
        .map(|project| ProjectInput {
            kind: project.kind.clone(),
            languages: project.languages.clone(),
        })
        .collect();
    Ok(Loaded {
        projects: projects(&inputs),
        contract,
    })
}

/// The runtimes of `[toolchain]` and the tools of `[toolchain.tools]` and of the lock, by name.
fn toolchains(contract: &Contract, lock: Option<&Lock>) -> Vec<Pin> {
    let mut found: std::collections::BTreeMap<String, (String, bool)> =
        std::collections::BTreeMap::new();
    let version = |entry: &Option<ToolchainEntry>| match entry {
        Some(ToolchainEntry::Version(version)) => Some(version.clone()),
        Some(ToolchainEntry::Spec(spec)) => spec.version.clone(),
        None => None,
    };
    if let Some(toolchain) = &contract.toolchain {
        for (name, entry) in [
            ("node", &toolchain.node),
            ("bun", &toolchain.bun),
            ("rust", &toolchain.rust),
            ("go", &toolchain.go),
            ("python", &toolchain.python),
        ] {
            if let Some(version) = version(entry) {
                found.insert(name.to_owned(), (version, false));
            }
        }
    }
    for (name, version) in crate::tool_check::contract_tools(contract) {
        found.insert(name, (version, false));
    }
    for tool in lock.map(|lock| lock.tools.as_slice()).unwrap_or_default() {
        let tofu = tool
            .platforms
            .iter()
            .any(|platform| platform.verified.iter().any(|how| how == "tofu"));
        let entry = found
            .entry(tool.name.clone())
            .or_insert_with(|| (tool.version.clone(), false));
        entry.1 = entry.1 || tofu;
    }
    found
        .into_iter()
        .map(|(name, (version, tofu))| Pin {
            name,
            version,
            tofu,
        })
        .collect()
}

/// The exit code `codebase check-update` gives a failure.
fn exit_of(failure: &Failure) -> u8 {
    match failure {
        Failure::Template(_) | Failure::Message(_) => 1,
        Failure::Invalid(_) => 2,
        Failure::Git(_) => 4,
    }
}

/// The one line on standard error for a layer whose latest version cannot be told.
fn unreachable_line(name: &str, failure: &Failure) -> String {
    let (what, code) = match failure {
        Failure::Template(error) | Failure::Invalid(error) => {
            (error.diagnostic.what.clone(), Some(error.diagnostic.code))
        }
        Failure::Git(error) => (error.message.clone(), None),
        Failure::Message(text) => (text.clone(), None),
    };
    let what = what.lines().next().unwrap_or("").trim().to_owned();
    let code = code.map_or_else(String::new, |code| format!(", {code}"));
    format!(
        "warning: the latest version of layer `{name}` is not known: {what} (`codebase check-update` exits {}{code})",
        exit_of(failure)
    )
}

/// The layers of the lock, with their latest version when `--latest` asks for it.
fn layers(lock: &Lock, latest: bool) -> Vec<LayerEntry> {
    let mut asker = latest
        .then(|| env::current_dir().ok().map(Latest::new))
        .flatten();
    lock.layers
        .iter()
        .map(|layer: &LockedLayer| {
            let mut entry = LayerEntry {
                source: layer.source.clone(),
                version: layer.version.clone(),
                commit: layer.commit.clone(),
                tree: layer.tree.clone(),
                latest: None,
                behind: None,
            };
            if let Some(asker) = asker.as_mut() {
                match asker.status(layer) {
                    Ok(status) => {
                        entry.behind = Some(Behind::of(status.behind, status.breaking));
                        entry.latest = Some(status.latest);
                    }
                    Err(failure) => eprintln!("{}", unreachable_line(&layer.name, &failure)),
                }
            }
            entry
        })
        .collect()
}

/// Who and where: `GITHUB_REPOSITORY` first, then the `origin` remote.
fn repo(commit: String, at: String) -> Repo {
    let from_env = var("GITHUB_REPOSITORY").and_then(|full| {
        let (owner, name) = full.split_once('/')?;
        (!owner.is_empty() && !name.is_empty()).then(|| (owner.to_owned(), name.to_owned()))
    });
    let remote = git_line(&["remote", "get-url", "origin"])
        .as_deref()
        .and_then(parse_remote);
    let github_remote = remote
        .as_ref()
        .is_some_and(|remote| remote.host == "github.com");
    let forge = if from_env.is_some() || github_remote {
        Forge::Github
    } else {
        Forge::Unknown
    };
    let (owner, name) = match (from_env, remote) {
        (Some((owner, name)), _) => (Some(owner), Some(name)),
        (None, Some(remote)) => (Some(remote.owner), Some(remote.name)),
        (None, None) => (None, None),
    };
    let default_branch = git_line(&["symbolic-ref", "-q", "--short", "refs/remotes/origin/HEAD"])
        .map(|name| name.strip_prefix("origin/").unwrap_or(&name).to_owned())
        .filter(|name| !name.is_empty());
    Repo {
        forge,
        owner,
        name,
        id: var("GITHUB_REPOSITORY_ID"),
        default_branch,
        commit,
        at,
    }
}

fn ci() -> Ci {
    let run_url = match (
        var("GITHUB_SERVER_URL"),
        var("GITHUB_REPOSITORY"),
        var("GITHUB_RUN_ID"),
    ) {
        (Some(server), Some(repository), Some(run)) => Some(ci_run_url(&server, &repository, &run)),
        _ => None,
    };
    Ci { run_url }
}

fn build(options: &Options) -> Result<StatusReport, ExitCode> {
    if let Err(error) = fs::read_to_string(Path::new(CONTRACT_FILE)) {
        return Err(problem(
            NOT_ENROLLED,
            format!("cannot read `{CONTRACT_FILE}`: {error}"),
            "a status report describes a repository that follows a contract",
            "run the command at the root of a repository of Codebase, where codebase.toml is (`codebase new` makes one)",
            EXIT_CONTRACT,
        ));
    }
    if let Err(error) = GitSource::open(Path::new(".")) {
        return Err(environment(error.message));
    }
    let commit = head_commit(Path::new(".")).map_err(|error| environment(error.message))?;
    let at = git_line(&["log", "-1", "--format=%ct", "HEAD"])
        .and_then(|seconds| seconds.parse::<i64>().ok())
        .and_then(rfc3339_utc)
        .ok_or_else(|| environment("cannot read the date of the commit `HEAD`".to_owned()))?;
    let today = clock(options.today)?;

    let lock = if Path::new(LOCK_FILE).exists() {
        match fs::read_to_string(LOCK_FILE)
            .map_err(|error| format!("cannot read `{LOCK_FILE}`: {error}"))
            .and_then(|text| Lock::parse(&text).map_err(|error| error.diagnostic.what))
        {
            Ok(lock) => Some(lock),
            Err(reason) => return Ok(broken(commit, at, reason)),
        }
    } else {
        None
    };
    let (errors, warnings, rules, findings) = match check(today) {
        Checked::Evaluated {
            errors,
            warnings,
            rules,
            findings,
        } => (errors, warnings, rules, findings),
        Checked::Failed(reason) => return Ok(broken(commit, at, reason)),
    };
    let loaded = match load(today) {
        Ok(loaded) => loaded,
        Err(reason) => return Ok(broken(commit, at, reason)),
    };
    let inputs: Vec<WaiverInput> = loaded
        .contract
        .waiver
        .iter()
        .map(|waiver| WaiverInput {
            rule: waiver.rule.clone().unwrap_or_default(),
            project: waiver.project.clone(),
            reason: waiver.reason.clone(),
            expires: waiver.expires.clone().unwrap_or_default(),
            owner: waiver.owner.clone().unwrap_or_default(),
        })
        .collect();
    let waiver_entries: Vec<WaiverEntry> = waivers(&inputs, &today.to_string());
    Ok(StatusReport {
        schema: STATUS_SCHEMA,
        repo: repo(commit, at),
        codebase: codebase_info(),
        layers: lock
            .as_ref()
            .map(|lock| layers(lock, options.latest))
            .unwrap_or_default(),
        conformance: Conformance {
            status: if errors > 0 {
                Status::Nonconform
            } else {
                Status::Conform
            },
            errors,
            warnings,
            rules_evaluated: rules,
            error: None,
        },
        findings: tally(&findings),
        waivers: waiver_entries,
        toolchains: toolchains(&loaded.contract, lock.as_ref()),
        projects: loaded.projects,
        ci: ci(),
    })
}

fn codebase_info() -> CodebaseInfo {
    CodebaseInfo {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        schema: CONTRACT_SCHEMA,
    }
}

/// The report of a repository whose contract or lock cannot be loaded: still written, with the
/// reason as one line.
fn broken(commit: String, at: String, reason: String) -> StatusReport {
    let reason = reason.lines().next().unwrap_or("").trim().to_owned();
    StatusReport {
        schema: STATUS_SCHEMA,
        repo: repo(commit, at),
        codebase: codebase_info(),
        layers: Vec::new(),
        conformance: Conformance {
            status: Status::Error,
            errors: 0,
            warnings: 0,
            rules_evaluated: 0,
            error: Some(reason),
        },
        findings: Vec::new(),
        waivers: Vec::new(),
        toolchains: Vec::new(),
        projects: Projects::default(),
        ci: ci(),
    }
}
