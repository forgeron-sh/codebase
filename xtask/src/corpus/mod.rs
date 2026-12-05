//! `cargo xtask corpus`: the differential corpus (MIS-0057, `design/06` §15 test strategy 3).
//!
//! Each repository of `tests/corpus/` is fetched at its pinned commits, then replayed: at each
//! commit, the workflow of its overlay runs once without the cache and once with it (a store
//! fresh for the repository at its first commit, kept across its commits), from a clean
//! checkout each time, and the output trees, exit statuses and tasks of the two runs are
//! compared. `docs/corpus.md` is the manual.
//!
//! The overlay is committed on top of each pinned commit as a local commit, the commit of the
//! previous replayed commit as its parent: the replayed history is the repository's own, with
//! the overlay in every commit, so that `codebase plan --affected --base <previous>` sees the
//! repository's changes only. Nothing of it is pushed or kept.

mod manifest;
mod report;
mod snapshot;

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use serde_json::Value;

use manifest::Entry;
use report::{
    Commit, CommitResult, Excluded as ExcludedPath, Finding, Kind, NonReproducible, Report,
    Repository, Source, Totals,
};
use snapshot::Tree;

pub(crate) type Result<T> = std::result::Result<T, Box<dyn Error>>;

const USAGE: &str = "usage: cargo xtask corpus [--only <name>] [--commits <n>] [--report <file>] \
[--corpus <dir>] [--work <dir>] [--keep] | --check-manifests [--corpus <dir>] | --schema \
| --check-report <file>";

/// The exit codes.
const CLEAN: u8 = 0;
const FOUND: u8 = 1;
const ERROR: u8 = 2;

struct Options {
    only: Option<String>,
    commits: Option<usize>,
    report: Option<PathBuf>,
    corpus: PathBuf,
    work: PathBuf,
    keep: bool,
    check_manifests: bool,
    schema: bool,
    check_report: Option<PathBuf>,
}

fn parse(args: &[String]) -> Result<Options> {
    let root = crate::shop::repo_root()?;
    let mut options = Options {
        only: None,
        commits: None,
        report: None,
        corpus: root.join("tests").join("corpus"),
        work: std::env::temp_dir().join("codebase-corpus"),
        keep: false,
        check_manifests: false,
        schema: false,
        check_report: None,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .cloned()
                .ok_or_else(|| format!("{arg} needs a value\n{USAGE}"))
        };
        match arg.as_str() {
            "--only" => options.only = Some(value()?),
            "--commits" => {
                let text = value()?;
                options.commits = Some(
                    text.parse()
                        .map_err(|_| format!("--commits `{text}` is not a number\n{USAGE}"))?,
                );
            }
            "--report" => options.report = Some(PathBuf::from(value()?)),
            "--corpus" => options.corpus = PathBuf::from(value()?),
            "--work" => options.work = PathBuf::from(value()?),
            "--keep" => options.keep = true,
            "--check-manifests" => options.check_manifests = true,
            "--schema" => options.schema = true,
            "--check-report" => options.check_report = Some(PathBuf::from(value()?)),
            other => return Err(format!("unknown argument `{other}`\n{USAGE}").into()),
        }
    }
    Ok(options)
}

/// Runs `cargo xtask corpus` and returns its exit code.
pub(crate) fn run(args: &[String]) -> u8 {
    let options = match parse(args) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("corpus: {error}");
            return ERROR;
        }
    };
    if options.schema {
        match serde_json::to_string_pretty(&report::schema()) {
            Ok(text) => {
                println!("{text}");
                return CLEAN;
            }
            Err(error) => {
                eprintln!("corpus: {error}");
                return ERROR;
            }
        }
    }
    if let Some(path) = &options.check_report {
        return match check_report(path) {
            Ok(code) => code,
            Err(error) => {
                eprintln!("corpus: {}: {error}", path.display());
                ERROR
            }
        };
    }
    let result = if options.check_manifests {
        check_manifests(&options)
    } else {
        replay_all(&options)
    };
    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("corpus: {error}");
            ERROR
        }
    }
}

/// `--check-report <file>` (MIS-0058 C3): reads a report written by another job, refuses it
/// unless it is a `codebase-corpus/1` document the harness's own types read (every field known,
/// every required field there, as the committed schema says), and prints its text summary with
/// the line of the soak, worked out again from the report's records (a stated `soak` that
/// differs is refused). Exit 0 for a report that reads, 2 otherwise; what the report found does
/// not change the exit (the job that replayed has the corpus's own exit).
fn check_report(path: &Path) -> Result<u8> {
    let bytes = fs::read(path)?;
    let mut report: Report = serde_json::from_slice(&bytes)
        .map_err(|error| format!("not a codebase-corpus/1 report: {error}"))?;
    if report.schema != report::SCHEMA {
        return Err(format!(
            "the schema is `{}`, not `{}`",
            report.schema,
            report::SCHEMA
        )
        .into());
    }
    // The soak is worked out again from the report's records, never trusted (NB-0112 N6): a
    // report that says otherwise is refused. A report written before MIS-0058 has none.
    let computed = report::soak(&report);
    match &report.soak {
        Some(stated) if *stated != computed => {
            return Err(format!(
                "the `soak` of the report (counts {}, {} reasons) is not the one its records give (counts {}, {} reasons)",
                stated.counts,
                stated.reasons.len(),
                computed.counts,
                computed.reasons.len()
            )
            .into());
        }
        Some(_) => {}
        None => report.soak = Some(computed),
    }
    print!("{}", report::text(&report));
    Ok(CLEAN)
}

/// Whether a variable of the harness's environment may hold a credential: it is never passed
/// to `git`, `codebase` or anything they start (C4: no secret reaches third-party code).
fn secret_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    [
        "TOKEN",
        "SECRET",
        "PASSWORD",
        "PASSWD",
        "CREDENTIAL",
        "PRIVATE",
    ]
    .iter()
    .any(|word| upper.contains(word))
        || upper.ends_with("_KEY")
        || upper.ends_with("_KEY_ID")
}

/// A command with every variable [`secret_name`] names removed from its environment.
fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        if secret_name(&name.to_string_lossy()) {
            command.env_remove(&name);
        }
    }
    command.stdin(Stdio::null());
    command
}

fn git_command(dir: &Path) -> Command {
    let mut command = command(Path::new("git"));
    command
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "advice.detachedHead=false",
            "-c",
            "core.autocrlf=false",
        ]);
    command
}

/// Runs git in `dir`, returns its standard output, trimmed.
fn git(dir: &Path, args: &[&str]) -> Result<String> {
    git_env(dir, args, &[])
}

fn git_env(dir: &Path, args: &[&str], env: &[(&str, &Path)]) -> Result<String> {
    let mut command = git_command(dir);
    command.args(args);
    for (name, value) in env {
        command.env(name, value);
    }
    let output = command
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn check_manifests(options: &Options) -> Result<u8> {
    let root = crate::shop::repo_root()?;
    let binary = binary(&root)?;
    let mut entries = Vec::new();
    let mut failed = false;
    for dir in manifest::list(&options.corpus)? {
        let name = dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let entry = match manifest::read(&dir) {
            Ok(entry) => entry,
            Err(error) => {
                eprintln!("{name}: {error}");
                failed = true;
                continue;
            }
        };
        let mut problems = manifest::problems(&dir, &entry);
        if !entry.manifest.url.starts_with("https://") {
            problems.push(format!(
                "`url` is not an https:// clone URL: `{}`",
                entry.manifest.url
            ));
        }
        if entry.overlay.join("codebase.toml").is_file() {
            let output = command(&binary)
                .args(["check", "--contract"])
                .current_dir(&entry.overlay)
                .output()?;
            if !output.status.success() {
                problems.push(format!(
                    "the overlay's contract fails `codebase check --contract`:\n{}{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
        }
        for problem in &problems {
            eprintln!("{name}: {problem}");
        }
        failed |= !problems.is_empty();
        if problems.is_empty() {
            println!(
                "{name}: ok ({}, {}, {} commits)",
                entry.manifest.licence,
                entry.manifest.ecosystems.join("+"),
                entry.manifest.replay
            );
        }
        entries.push(entry);
    }
    for problem in manifest::corpus_problems(&entries) {
        eprintln!("corpus: {problem}");
        failed = true;
    }
    Ok(if failed { FOUND } else { CLEAN })
}

/// The `codebase` binary under test (`CODEBASE_BIN`, or built from the sources), absolute.
fn binary(root: &Path) -> Result<PathBuf> {
    let path = crate::shop::codebase_binary(root)?;
    fs::canonicalize(&path)
        .map_err(|error| format!("the codebase binary {}: {error}", path.display()).into())
}

fn tools() -> String {
    let mut lines = Vec::new();
    for (program, args) in [
        ("node", &["--version"][..]),
        ("npm", &["--version"][..]),
        ("bun", &["--version"][..]),
        ("rustc", &["--version"][..]),
        ("cargo", &["--version"][..]),
    ] {
        if let Ok(output) = command(Path::new(program)).args(args).output()
            && output.status.success()
        {
            lines.push(format!(
                "{program} {}",
                String::from_utf8_lossy(&output.stdout).trim()
            ));
        }
    }
    lines.join("; ")
}

fn replay_all(options: &Options) -> Result<u8> {
    let root = crate::shop::repo_root()?;
    let binary = binary(&root)?;
    let version = command(&binary)
        .arg("--version")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default();
    fs::create_dir_all(&options.work)?;
    let tools = tools();
    let mut entries = Vec::new();
    for dir in manifest::list(&options.corpus)? {
        let entry = manifest::read(&dir)?;
        if options
            .only
            .as_deref()
            .is_some_and(|only| only != entry.manifest.name)
        {
            continue;
        }
        let problems = manifest::problems(&dir, &entry);
        if !problems.is_empty() {
            return Err(format!("{}: {}", entry.manifest.name, problems.join("; ")).into());
        }
        entries.push(entry);
    }
    if entries.is_empty() {
        return Err(format!(
            "no repository to replay in {}{}",
            options.corpus.display(),
            options
                .only
                .as_deref()
                .map(|only| format!(" named `{only}`"))
                .unwrap_or_default()
        )
        .into());
    }
    let started = Instant::now();
    let mut report = Report {
        schema: report::SCHEMA.to_owned(),
        codebase: version,
        tools: tools.clone(),
        repositories: Vec::new(),
        findings: Vec::new(),
        totals: Totals::default(),
        soak: None,
    };
    for entry in &entries {
        eprintln!("corpus: {}", entry.manifest.name);
        let context = Context {
            binary: &binary,
            tools: &tools,
            work: options.work.join(&entry.manifest.name),
            commits: options.commits,
        };
        let (repository, findings) = replay(&context, entry);
        let size = disk_usage(&context.work);
        if !options.keep {
            fs::remove_dir_all(&context.work).ok();
        }
        let mut repository = repository;
        repository.disk_bytes = size;
        report.findings.extend(findings);
        report.repositories.push(repository);
    }
    let totals = &mut report.totals;
    totals.repositories = report.repositories.len();
    totals.commits = report.repositories.iter().map(|r| r.commits.len()).sum();
    totals.false_hits = report
        .findings
        .iter()
        .filter(|f| f.kind == Kind::FalseHit)
        .count();
    totals.missed_affected = report
        .findings
        .iter()
        .filter(|f| f.kind == Kind::MissedAffected)
        .count();
    totals.errors = report
        .repositories
        .iter()
        .filter(|r| r.error.is_some())
        .count();
    totals.hits = report.repositories.iter().map(|r| r.hits).sum();
    totals.misses = report.repositories.iter().map(|r| r.misses).sum();
    totals.duration_ms = millis(started);
    totals.blind = report
        .repositories
        .iter()
        .flat_map(|r| &r.commits)
        .filter(|c| !c.blind.is_empty())
        .count();
    totals.non_reproducible_late = report
        .repositories
        .iter()
        .flat_map(|r| &r.non_reproducible)
        .filter(|n| n.source == Source::Late)
        .count();
    report.soak = Some(report::soak(&report));
    print!("{}", report::text(&report));
    if let Some(path) = &options.report {
        let text = serde_json::to_string_pretty(&report)?;
        fs::write(path, format!("{text}\n"))
            .map_err(|error| format!("{}: cannot be written: {error}", path.display()))?;
    }
    Ok(if !report.findings.is_empty() {
        FOUND
    } else if report.totals.errors > 0 {
        ERROR
    } else {
        CLEAN
    })
}

fn millis(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn disk_usage(path: &Path) -> u64 {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return 0;
    };
    if metadata.is_dir() {
        fs::read_dir(path)
            .map(|entries| {
                entries
                    .filter_map(std::result::Result::ok)
                    .map(|entry| disk_usage(&entry.path()))
                    .sum()
            })
            .unwrap_or(0)
    } else {
        metadata.len()
    }
}

struct Context<'a> {
    binary: &'a Path,
    tools: &'a str,
    /// The work directory of the repository: `clone/`, `home/`, `cargo-target/`, `logs/`.
    work: PathBuf,
    commits: Option<usize>,
}

impl Context<'_> {
    fn clone_dir(&self) -> PathBuf {
        self.work.join("clone")
    }

    fn logs(&self) -> PathBuf {
        self.work.join("logs")
    }

    /// `codebase` with the environment of the corpus.
    fn codebase(&self, args: &[&str]) -> Command {
        let mut command = command(self.binary);
        command
            .args(args)
            .current_dir(self.clone_dir())
            .env("CODEBASE_HOME", self.work.join("home"))
            .env("CARGO_TARGET_DIR", self.work.join("cargo-target"))
            .env("CORPUS_PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("CORPUS_TOOLS", self.tools)
            .env("GIT_TERMINAL_PROMPT", "0");
        command
    }

    /// Runs `codebase` and parses its standard output as JSON.
    fn json(&self, args: &[&str]) -> Result<Value> {
        let output = self.codebase(args).output()?;
        if !output.status.success() {
            return Err(format!(
                "codebase {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            )
            .into());
        }
        Ok(serde_json::from_slice(&output.stdout)?)
    }
}

/// Fetches the pinned commits and checks them (C2): every listed id is a commit, each is the
/// first parent of the next, and the licence files are there at `start`.
fn fetch(context: &Context<'_>, entry: &Entry) -> Result<()> {
    let manifest = &entry.manifest;
    let clone = context.clone_dir();
    if !clone.join(".git").is_dir() {
        fs::create_dir_all(&context.work)?;
        let target = clone.to_string_lossy().into_owned();
        git(
            &context.work,
            &[
                "clone",
                "--quiet",
                "--filter=blob:none",
                "--no-checkout",
                "--",
                &manifest.url,
                &target,
            ],
        )?;
    }
    let ids: Vec<&str> = std::iter::once(manifest.start.as_str())
        .chain(manifest.commits.iter().map(String::as_str))
        .collect();
    let missing: Vec<&str> = ids
        .iter()
        .copied()
        .filter(|id| git(&clone, &["cat-file", "-e", &format!("{id}^{{commit}}")]).is_err())
        .collect();
    if !missing.is_empty() {
        let mut args = vec!["fetch", "--quiet", "--filter=blob:none", "origin"];
        args.extend(missing.iter().copied());
        git(&clone, &args)?;
    }
    for id in &ids {
        let found = git(
            &clone,
            &["rev-parse", "--verify", &format!("{id}^{{commit}}")],
        )?;
        if found != *id {
            return Err(format!("{id} resolves to {found}").into());
        }
    }
    for pair in ids.windows(2) {
        if let [previous, next] = pair {
            let parent = git(&clone, &["rev-parse", "--verify", &format!("{next}^1")])?;
            if parent != *previous {
                return Err(format!(
                    "{next} is not the next commit after {previous} on the first-parent history (its first parent is {parent})"
                )
                .into());
            }
        }
    }
    for file in &manifest.licence_files {
        git(
            &clone,
            &["cat-file", "-e", &format!("{}:{file}", manifest.start)],
        )
        .map_err(|_| format!("the licence file `{file}` is not in {}", manifest.start))?;
    }
    Ok(())
}

/// The files of the overlay: path relative to the overlay, with `/`, absolute path and
/// executable bit.
fn overlay_files(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf, bool)>) -> Result<()> {
    let mut children: Vec<_> = fs::read_dir(dir.join(rel))?
        .filter_map(std::result::Result::ok)
        .collect();
    children.sort_by_key(fs::DirEntry::file_name);
    for child in children {
        let name = child.file_name().to_string_lossy().into_owned();
        let path = if rel.is_empty() {
            name
        } else {
            format!("{rel}/{name}")
        };
        let metadata = fs::symlink_metadata(child.path())?;
        if metadata.is_dir() {
            overlay_files(dir, &path, out)?;
        } else if metadata.is_file() {
            #[cfg(unix)]
            let executable = {
                use std::os::unix::fs::PermissionsExt;
                metadata.permissions().mode() & 0o111 != 0
            };
            #[cfg(not(unix))]
            let executable = false;
            out.push((path, child.path(), executable));
        }
    }
    Ok(())
}

const AUTHOR: &[(&str, &str)] = &[
    ("GIT_AUTHOR_NAME", "codebase corpus"),
    ("GIT_AUTHOR_EMAIL", "corpus@example.invalid"),
    ("GIT_AUTHOR_DATE", "2000-01-01T00:00:00Z"),
    ("GIT_COMMITTER_NAME", "codebase corpus"),
    ("GIT_COMMITTER_EMAIL", "corpus@example.invalid"),
    ("GIT_COMMITTER_DATE", "2000-01-01T00:00:00Z"),
];

/// The local commit that replays `commit`: its tree with the overlay over it, `parent` (the
/// replay of the commit before) as its only parent.
fn replay_commit(
    context: &Context<'_>,
    name: &str,
    commit: &str,
    parent: Option<&str>,
    overlay: &[(String, PathBuf, bool)],
) -> Result<String> {
    let clone = context.clone_dir();
    let index = context.work.join("replay-index");
    fs::remove_file(&index).ok();
    let env = [("GIT_INDEX_FILE", index.as_path())];
    git_env(&clone, &["read-tree", commit], &env)?;
    for (rel, path, executable) in overlay {
        let blob = git(
            &clone,
            &["hash-object", "-w", "--", &path.to_string_lossy()],
        )?;
        let mode = if *executable { "100755" } else { "100644" };
        git_env(
            &clone,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("{mode},{blob},{rel}"),
            ],
            &env,
        )?;
    }
    let tree = git_env(&clone, &["write-tree"], &env)?;
    fs::remove_file(&index).ok();
    let message = format!("corpus: {commit} with the overlay of tests/corpus/{name}");
    let mut command = git_command(&clone);
    command.args(["commit-tree", &tree, "-m", &message]);
    if let Some(parent) = parent {
        command.args(["-p", parent]);
    }
    for (key, value) in AUTHOR {
        command.env(key, value);
    }
    let output = command.output()?;
    if !output.status.success() {
        return Err(format!(
            "git commit-tree failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// A clean checkout of a replayed commit: every file of the commit as committed, nothing else.
fn clean_checkout(context: &Context<'_>, id: &str) -> Result<()> {
    let clone = context.clone_dir();
    git(&clone, &["checkout", "--quiet", "--force", "--detach", id])?;
    git(&clone, &["clean", "-ffdxq"])?;
    Ok(())
}

/// A task of a run, as the harness compares it.
#[derive(Debug, Clone)]
struct Task {
    state: String,
    cache: Option<String>,
    key: Option<String>,
    tree: Tree,
}

/// A run: its exit code, its duration and its tasks by id.
struct Run {
    exit: i32,
    millis: u64,
    tasks: BTreeMap<String, Task>,
}

/// The tasks of the plan of the workflow: id, project and `outputs`.
fn plan_outputs(plan: &Value) -> BTreeMap<String, (String, Vec<String>)> {
    let mut out = BTreeMap::new();
    for task in plan
        .get("tasks")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        let Some(id) = task.get("id").and_then(Value::as_str) else {
            continue;
        };
        let project = task
            .get("project")
            .and_then(Value::as_str)
            .unwrap_or(".")
            .to_owned();
        let outputs = task
            .get("outputs")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        out.insert(id.to_owned(), (project, outputs));
    }
    out
}

fn run_workflow(
    context: &Context<'_>,
    workflow: &str,
    cache: bool,
    label: &str,
    outputs: &BTreeMap<String, (String, Vec<String>)>,
) -> Result<Run> {
    let logs = context.logs();
    fs::create_dir_all(&logs)?;
    let json = logs.join(format!("{label}.json"));
    fs::remove_file(&json).ok();
    let log = fs::File::create(logs.join(format!("{label}.log")))?;
    let json_arg = json.to_string_lossy().into_owned();
    let mode = if cache { "--cache" } else { "--no-cache" };
    let started = Instant::now();
    let status = context
        .codebase(&[
            "run",
            workflow,
            "--continue",
            "--plain",
            "--json",
            &json_arg,
            mode,
        ])
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()?;
    let millis = millis(started);
    let exit = status.code().unwrap_or(-1);
    let document: Value = match fs::read(&json) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(_) => {
            let text = fs::read_to_string(logs.join(format!("{label}.log"))).unwrap_or_default();
            let tail: Vec<&str> = text.lines().rev().take(20).collect();
            let tail: Vec<&str> = tail.into_iter().rev().collect();
            return Err(format!(
                "`codebase run {workflow} {mode}` wrote no run document (exit {exit}):\n{}",
                tail.join("\n")
            )
            .into());
        }
    };
    let root = context.clone_dir();
    let mut tasks = BTreeMap::new();
    for task in document
        .get("tasks")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        let Some(id) = task.get("id").and_then(Value::as_str) else {
            continue;
        };
        let cache = task.get("cache");
        let tree = match outputs.get(id) {
            Some((project, patterns)) => snapshot::outputs(&root, project, patterns)?,
            None => Tree::new(),
        };
        tasks.insert(
            id.to_owned(),
            Task {
                state: task
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                cache: cache
                    .and_then(|c| c.get("status"))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                key: cache
                    .and_then(|c| c.get("key"))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                tree,
            },
        );
    }
    Ok(Run {
        exit,
        millis,
        tasks,
    })
}

/// What is left out of the comparisons of a repository.
struct Excluded {
    declared: Vec<Vec<String>>,
    /// Paths two runs without the cache wrote differently at `start`.
    measured: BTreeSet<String>,
    /// Tasks whose exit status differed between those two runs.
    unstable: BTreeSet<String>,
}

impl Excluded {
    fn path(&self, path: &str) -> bool {
        self.measured.contains(path)
            || self
                .declared
                .iter()
                .any(|pattern| snapshot::covers(pattern, path))
    }
}

fn replay(context: &Context<'_>, entry: &Entry) -> (Repository, Vec<Finding>) {
    let manifest = &entry.manifest;
    let started = Instant::now();
    let mut repository = Repository {
        name: manifest.name.clone(),
        url: manifest.url.clone(),
        start: manifest.start.clone(),
        workflow: manifest.workflow.clone(),
        projects: 0,
        edges: 0,
        commits: Vec::new(),
        hits: 0,
        misses: 0,
        uncacheable: 0,
        hit_rate: 0.0,
        non_reproducible: Vec::new(),
        duration_ms: 0,
        disk_bytes: 0,
        error: None,
    };
    let mut findings = Vec::new();
    if let Err(error) = replay_commits(context, entry, &mut repository, &mut findings) {
        repository.error = Some(error.to_string());
    }
    repository.duration_ms = millis(started);
    let looked_up = repository.hits + repository.misses;
    if looked_up > 0 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a rate for people to read, over counts far below 2^52"
        )]
        let rate = repository.hits as f64 / looked_up as f64;
        repository.hit_rate = rate;
    }
    (repository, findings)
}

fn replay_commits(
    context: &Context<'_>,
    entry: &Entry,
    repository: &mut Repository,
    findings: &mut Vec<Finding>,
) -> Result<()> {
    let manifest = &entry.manifest;
    let home = context.work.join("home");
    if home.exists() {
        fs::remove_dir_all(&home)?;
    }
    fetch(context, entry)?;
    let mut overlay = Vec::new();
    overlay_files(&entry.overlay, "", &mut overlay)?;
    let count = context
        .commits
        .unwrap_or(manifest.replay)
        .min(manifest.replay);
    let commits: Vec<&String> = std::iter::once(&manifest.start)
        .chain(manifest.commits.iter().take(count))
        .collect();
    let declared: Vec<Vec<String>> = manifest
        .non_reproducible
        .iter()
        .filter_map(|glob| snapshot::resolve(".", glob))
        .collect();
    let mut excluded = Excluded {
        declared,
        measured: BTreeSet::new(),
        unstable: BTreeSet::new(),
    };
    let mut previous: Option<(String, Run)> = None;
    for (index, commit) in commits.iter().enumerate() {
        let short = commit.get(..12).unwrap_or(commit);
        let parent = previous.as_ref().map(|(id, _)| id.as_str());
        let replayed = replay_commit(context, &manifest.name, commit, parent, &overlay)?;
        clean_checkout(context, &replayed)?;
        if index == 0 {
            let workspace = context.json(&["workspace", "--json"])?;
            repository.projects = workspace
                .get("projects")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            repository.edges = workspace
                .get("edges")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            if manifest.several_projects && repository.edges == 0 {
                return Err("`several_projects = true` but the workspace model has no edge".into());
            }
        }
        let plan = context.json(&["plan", &manifest.workflow, "--format", "json"])?;
        let outputs = plan_outputs(&plan);
        let affected: Option<BTreeSet<String>> = match parent {
            Some(base) => {
                let plan = context.json(&[
                    "plan",
                    &manifest.workflow,
                    "--affected",
                    "--base",
                    base,
                    "--format",
                    "json",
                ])?;
                Some(
                    plan.get("tasks")
                        .and_then(Value::as_array)
                        .map(Vec::as_slice)
                        .unwrap_or_default()
                        .iter()
                        .filter(|task| task.get("affected_by").is_some_and(|by| !by.is_null()))
                        .filter_map(|task| task.get("id").and_then(Value::as_str))
                        .map(str::to_owned)
                        .collect(),
                )
            }
            None => None,
        };
        eprintln!("corpus: {} {short}: without the cache", manifest.name);
        let uncached = run_workflow(
            context,
            &manifest.workflow,
            false,
            &format!("{index:02}-{short}-uncached"),
            &outputs,
        )?;
        if index == 0 {
            clean_checkout(context, &replayed)?;
            eprintln!(
                "corpus: {} {short}: without the cache, again (reproducibility)",
                manifest.name
            );
            let again = run_workflow(
                context,
                &manifest.workflow,
                false,
                &format!("{index:02}-{short}-uncached-again"),
                &outputs,
            )?;
            for (id, task) in &uncached.tasks {
                let Some(other) = again.tasks.get(id) else {
                    continue;
                };
                if task.state != other.state {
                    excluded.unstable.insert(id.clone());
                    repository.non_reproducible.push(NonReproducible {
                        task: id.clone(),
                        path: "(exit status)".to_owned(),
                        source: Source::Measured,
                        commit: None,
                    });
                }
                for path in snapshot::differences(&task.tree, &other.tree) {
                    let declared = excluded
                        .declared
                        .iter()
                        .any(|pattern| snapshot::covers(pattern, &path));
                    if !declared {
                        excluded.measured.insert(path.clone());
                    }
                    repository.non_reproducible.push(NonReproducible {
                        task: id.clone(),
                        path,
                        source: if declared {
                            Source::Declared
                        } else {
                            Source::Measured
                        },
                        commit: None,
                    });
                }
            }
        }
        // MIS-0058 C2 (NB-0108 N1, NB-0109 N4): the measure at `start` cannot see what drifts
        // only after a first change (an incremental state, a build directory kept across
        // runs). One more run without the cache at the last commit, compared with the first:
        // a difference is reported, never excluded, and the week does not count.
        let mut late = Vec::new();
        if index > 0 && index + 1 == commits.len() {
            clean_checkout(context, &replayed)?;
            eprintln!(
                "corpus: {} {short}: without the cache, again (late reproducibility)",
                manifest.name
            );
            let again = run_workflow(
                context,
                &manifest.workflow,
                false,
                &format!("{index:02}-{short}-uncached-late"),
                &outputs,
            )?;
            late = late_differences(&uncached, &again, &excluded, commit);
        }
        clean_checkout(context, &replayed)?;
        eprintln!("corpus: {} {short}: with the cache", manifest.name);
        let cached = run_workflow(
            context,
            &manifest.workflow,
            true,
            &format!("{index:02}-{short}-cached"),
            &outputs,
        )?;
        let found_before = findings.len();
        let mut record = compare(
            &manifest.name,
            commit,
            &uncached,
            &cached,
            previous.as_ref().map(|(_, run)| run),
            affected.as_ref(),
            &excluded,
            findings,
        );
        record.result = Some(if findings.len() > found_before {
            CommitResult::Finding
        } else if !late.is_empty() {
            CommitResult::NonReproducibleLate
        } else if !record.blind.is_empty() {
            CommitResult::Blind
        } else {
            CommitResult::Clean
        });
        repository.non_reproducible.extend(late);
        repository.hits += record.hits;
        repository.misses += record.misses;
        repository.uncacheable += record.uncacheable;
        repository.commits.push(record);
        previous = Some((replayed, uncached));
    }
    Ok(())
}

/// What the rerun at the last commit wrote or ended differently from the first run there,
/// outside what is already excluded.
fn late_differences(
    first: &Run,
    again: &Run,
    excluded: &Excluded,
    commit: &str,
) -> Vec<NonReproducible> {
    let mut out = Vec::new();
    for (id, task) in &first.tasks {
        let Some(other) = again.tasks.get(id) else {
            continue;
        };
        if task.state != other.state && !excluded.unstable.contains(id) {
            out.push(NonReproducible {
                task: id.clone(),
                path: "(exit status)".to_owned(),
                source: Source::Late,
                commit: Some(commit.to_owned()),
            });
        }
        for path in snapshot::differences(&task.tree, &other.tree) {
            if !excluded.path(&path) {
                out.push(NonReproducible {
                    task: id.clone(),
                    path,
                    source: Source::Late,
                    commit: Some(commit.to_owned()),
                });
            }
        }
    }
    out
}

/// What one task of one commit left out of its comparisons, and whether nothing of it was
/// compared (MIS-0058 C2, NB-0109 N1): every output path it has, in either run, is excluded
/// (an excluded path is its whole output), or its exit status is excluded and so is every path.
fn exclusions(
    id: &str,
    plain: &Task,
    with: &Task,
    excluded: &Excluded,
) -> (Vec<ExcludedPath>, bool) {
    let paths: BTreeSet<&String> = plain.tree.keys().chain(with.tree.keys()).collect();
    let mut out = Vec::new();
    for path in &paths {
        if excluded.path(path) {
            out.push(ExcludedPath {
                task: id.to_owned(),
                path: (*path).clone(),
                source: if excluded.measured.contains(*path) {
                    Source::Measured
                } else {
                    Source::Declared
                },
            });
        }
    }
    let every = out.len() == paths.len();
    let blind = every && (!paths.is_empty() || excluded.unstable.contains(id));
    (out, blind)
}

fn state_of(task: Option<&Task>) -> String {
    task.map_or_else(|| "absent".to_owned(), |task| task.state.clone())
}

#[expect(
    clippy::too_many_arguments,
    reason = "one comparison of one commit, every input named"
)]
fn compare(
    name: &str,
    commit: &str,
    uncached: &Run,
    cached: &Run,
    previous: Option<&Run>,
    affected: Option<&BTreeSet<String>>,
    excluded: &Excluded,
    findings: &mut Vec<Finding>,
) -> Commit {
    let mut record = Commit {
        commit: commit.to_owned(),
        uncached_ms: uncached.millis,
        cached_ms: cached.millis,
        uncached_exit: uncached.exit,
        cached_exit: cached.exit,
        tasks: uncached.tasks.len(),
        failed: uncached.tasks.values().filter(|t| t.state != "ok").count(),
        failed_tasks: uncached
            .tasks
            .iter()
            .filter(|(_, t)| t.state != "ok")
            .map(|(id, _)| id.clone())
            .collect(),
        hits: 0,
        misses: 0,
        uncacheable: 0,
        affected: affected.map(BTreeSet::len),
        changed: None,
        differ_without_hit: Vec::new(),
        tasks_differ: Vec::new(),
        excluded: Vec::new(),
        blind: Vec::new(),
        result: None,
    };
    let ids: BTreeSet<&String> = uncached.tasks.keys().chain(cached.tasks.keys()).collect();
    let path_excluded = |path: &str| excluded.path(path);
    for id in ids {
        let (Some(plain), Some(with)) = (uncached.tasks.get(id), cached.tasks.get(id)) else {
            record.tasks_differ.push(id.clone());
            continue;
        };
        let (left_out, blind) = exclusions(id, plain, with, excluded);
        record.excluded.extend(left_out);
        if blind {
            record.blind.push(id.clone());
        }
        match with.cache.as_deref() {
            Some("hit") => record.hits += 1,
            Some("miss") => record.misses += 1,
            Some("uncacheable") => record.uncacheable += 1,
            Some(_) | None => {}
        }
        if with.cache.as_deref() == Some("hit") {
            if plain.state != with.state && !excluded.unstable.contains(id) {
                findings.push(Finding {
                    kind: Kind::FalseHit,
                    repository: name.to_owned(),
                    commit: commit.to_owned(),
                    task: id.clone(),
                    key: with.key.clone(),
                    path: "(exit status)".to_owned(),
                    detail: format!(
                        "without the cache the task ended `{}`, the hit `{}`",
                        plain.state, with.state
                    ),
                });
            } else if let Some((path, a, b)) =
                snapshot::first_difference(&plain.tree, &with.tree, &path_excluded)
            {
                findings.push(Finding {
                    kind: Kind::FalseHit,
                    repository: name.to_owned(),
                    commit: commit.to_owned(),
                    task: id.clone(),
                    key: with.key.clone(),
                    path,
                    detail: format!("without the cache: {a}; restored by the hit: {b}"),
                });
            }
        } else if snapshot::first_difference(&plain.tree, &with.tree, &path_excluded).is_some() {
            record.differ_without_hit.push(id.clone());
        }
    }
    if let (Some(previous), Some(affected)) = (previous, affected) {
        let mut changed = 0;
        for (id, now) in &uncached.tasks {
            let Some(before) = previous.tasks.get(id) else {
                continue;
            };
            let difference = if now.state != before.state && !excluded.unstable.contains(id) {
                Some((
                    "(exit status)".to_owned(),
                    state_of(Some(before)),
                    state_of(Some(now)),
                ))
            } else {
                snapshot::first_difference(&before.tree, &now.tree, &path_excluded)
            };
            let Some((path, a, b)) = difference else {
                continue;
            };
            changed += 1;
            if !affected.contains(id) {
                findings.push(Finding {
                    kind: Kind::MissedAffected,
                    repository: name.to_owned(),
                    commit: commit.to_owned(),
                    task: id.clone(),
                    key: cached.tasks.get(id).and_then(|t| t.key.clone()),
                    path,
                    detail: format!(
                        "at the previous commit: {a}; at this one: {b}; `codebase plan --affected` did not report the task"
                    ),
                });
            }
        }
        record.changed = Some(changed);
    }
    record
}
