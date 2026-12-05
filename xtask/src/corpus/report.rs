//! The report of `cargo xtask corpus`: `codebase-corpus/1` JSON and a text summary (MIS-0057 C2).
//!
//! MIS-0058 C2 added, compatibly (every new field is optional, so a report written before still
//! validates): what each commit left out of its comparisons (`excluded`), the tasks it could not
//! see at all (`blind`) and its `result`, the late measure of reproducibility (source `late`),
//! and whether the run counts as a clean week of the soak (`soak`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The value of `schema`.
pub(crate) const SCHEMA: &str = "codebase-corpus/1";

/// A run of the corpus.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Report {
    /// Always `codebase-corpus/1`.
    pub schema: String,
    /// `codebase --version` of the binary under test.
    pub codebase: String,
    /// The versions of the tools of the machine the tasks use (`CORPUS_TOOLS`, part of every key).
    pub tools: String,
    /// One per repository, in name order.
    pub repositories: Vec<Repository>,
    /// Every false hit and missed affected, in the order found.
    pub findings: Vec<Finding>,
    /// Counts over the whole run.
    pub totals: Totals,
    /// Whether this run counts as a clean week of the soak (DEC-0064), and why not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soak: Option<Soak>,
}

/// Whether a run counts toward the soak.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Soak {
    /// No finding, no error, no blind commit and no late non-reproducible output.
    pub counts: bool,
    /// Why it does not count, one line each; empty when it does.
    pub reasons: Vec<String>,
}

/// One repository of the corpus.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Repository {
    pub name: String,
    pub url: String,
    /// The pinned commit, the first replayed.
    pub start: String,
    pub workflow: String,
    /// Projects and project edges of the workspace model at `start` (`codebase workspace`).
    pub projects: usize,
    pub edges: usize,
    /// One per replayed commit, `start` first.
    pub commits: Vec<Commit>,
    /// Hits, misses and tasks that cannot be cached, over the runs with the cache.
    pub hits: u64,
    pub misses: u64,
    pub uncacheable: u64,
    /// `hits / (hits + misses)`, 0 when there is neither.
    pub hit_rate: f64,
    /// The output files excluded from every comparison, and why.
    pub non_reproducible: Vec<NonReproducible>,
    /// From the fetch to the last comparison.
    pub duration_ms: u64,
    /// The bytes the repository used in the work directory (its clone, checkout, store and
    /// build directories), measured before they are removed.
    pub disk_bytes: u64,
    /// Why the harness could not replay the repository to its end; absent when it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// One replayed commit.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Commit {
    /// The commit of the repository.
    pub commit: String,
    /// The run without the cache, then the run with it.
    pub uncached_ms: u64,
    pub cached_ms: u64,
    pub uncached_exit: i32,
    pub cached_exit: i32,
    /// Tasks of the plan of the workflow.
    pub tasks: usize,
    /// Tasks that did not end `ok` in the run without the cache.
    pub failed: usize,
    /// Their ids: a repository whose install fails replays nothing, and says so here.
    pub failed_tasks: Vec<String>,
    pub hits: u64,
    pub misses: u64,
    pub uncacheable: u64,
    /// Tasks `codebase plan --affected --base <previous commit>` reports; absent for `start`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affected: Option<usize>,
    /// Tasks whose outputs changed since the previous commit, by the runs without the cache;
    /// absent for `start`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<usize>,
    /// Tasks that ran in both runs (no hit) and whose outputs still differ outside the
    /// non-reproducible files: not a finding (nothing was restored), said for the triage.
    pub differ_without_hit: Vec<String>,
    /// Tasks that are in one run and not in the other.
    pub tasks_differ: Vec<String>,
    /// The output paths of this commit left out of its comparisons, as non-reproducible.
    #[serde(default)]
    pub excluded: Vec<Excluded>,
    /// Tasks nothing of which was compared at this commit: every output path they have is
    /// excluded, or their exit status is (it differed between the two runs at `start`).
    #[serde(default)]
    pub blind: Vec<String>,
    /// What this commit says of the soak; absent in a report written before MIS-0058.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<CommitResult>,
}

/// An output path of one commit left out of its comparisons.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Excluded {
    pub task: String,
    pub path: String,
    pub source: Source,
}

/// The result of one commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CommitResult {
    /// Compared, and no finding.
    Clean,
    /// A false hit or a missed affected at this commit.
    Finding,
    /// No finding, but a task was not compared at all (`blind`): the week does not count.
    Blind,
    /// The rerun without the cache at the last commit wrote an output differently: the week
    /// does not count.
    NonReproducibleLate,
}

/// An output file left out of the comparisons.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NonReproducible {
    pub task: String,
    pub path: String,
    pub source: Source,
    /// The commit where it was seen, for `late`; absent for the others (all of the replay).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}

/// Why a file is not compared.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Source {
    /// `non_reproducible` of `corpus.toml` covers it.
    Declared,
    /// Two runs without the cache at `start` wrote different bytes.
    Measured,
    /// The run without the cache at the last commit and its rerun wrote different bytes (or
    /// ended differently). Reported, not excluded: the week does not count.
    Late,
}

/// A false hit or a missed affected.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Finding {
    pub kind: Kind,
    pub repository: String,
    /// The commit of the repository.
    pub commit: String,
    /// The task id, as `codebase plan` names it.
    pub task: String,
    /// The task key of the run with the cache (lower-case hex), when it had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The first path that differs, or `(exit status)`.
    pub path: String,
    /// What each side holds.
    pub detail: String,
}

/// The kinds of finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    /// A task that hit and whose restored outputs or exit status differ from the run without
    /// the cache at the same commit (`design/06` §15: a release blocker).
    FalseHit,
    /// A task whose outputs or exit status changed since the previous commit, that `codebase
    /// plan --affected --base <previous commit>` did not report (C16).
    MissedAffected,
}

/// Counts over the run.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Totals {
    pub repositories: usize,
    pub commits: usize,
    pub false_hits: usize,
    pub missed_affected: usize,
    /// Repositories the harness could not replay to their end.
    pub errors: usize,
    pub hits: u64,
    pub misses: u64,
    pub duration_ms: u64,
    /// Commits with a `blind` task.
    #[serde(default)]
    pub blind: usize,
    /// Outputs the rerun at the last commit found not reproducible.
    #[serde(default)]
    pub non_reproducible_late: usize,
}

/// The JSON schema of the report, generated from the types.
pub(crate) fn schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Report)).unwrap_or(serde_json::Value::Null)
}

fn put(out: &mut String, line: String) {
    out.push_str(&line);
    out.push('\n');
}

fn seconds(ms: u64) -> String {
    format!("{}.{}s", ms / 1000, (ms % 1000) / 100)
}

/// The text summary.
pub(crate) fn text(report: &Report) -> String {
    let mut out = String::new();
    for repository in &report.repositories {
        let commits = repository.commits.len();
        let uncached: u64 = repository.commits.iter().map(|c| c.uncached_ms).sum();
        let cached: u64 = repository.commits.iter().map(|c| c.cached_ms).sum();
        put(
            &mut out,
            format!(
                "{:<20} {} commits, {} projects, {} edges, hit rate {:.0}% ({} hits, {} misses, {} not cacheable), without cache {}, with cache {}, total {}, disk {} MB",
                repository.name,
                commits,
                repository.projects,
                repository.edges,
                repository.hit_rate * 100.0,
                repository.hits,
                repository.misses,
                repository.uncacheable,
                seconds(uncached),
                seconds(cached),
                seconds(repository.duration_ms),
                repository.disk_bytes / 1_000_000,
            ),
        );
        for file in &repository.non_reproducible {
            let source = match file.source {
                Source::Declared => "declared",
                Source::Measured => "measured",
                Source::Late => "non-reproducible-late",
            };
            let at = file
                .commit
                .as_deref()
                .map(|commit| format!(" at {}", commit.get(..12).unwrap_or(commit)))
                .unwrap_or_default();
            put(
                &mut out,
                format!(
                    "  not reproducible ({source}): {} {}{at}",
                    file.task, file.path
                ),
            );
        }
        for commit in &repository.commits {
            if !commit.blind.is_empty() {
                put(
                    &mut out,
                    format!(
                        "  {}: blind, nothing compared (the week does not count): {}",
                        commit.commit.get(..12).unwrap_or(&commit.commit),
                        commit.blind.join(", ")
                    ),
                );
            }
            if !commit.differ_without_hit.is_empty() {
                put(
                    &mut out,
                    format!(
                        "  {}: outputs differ without a hit (not a finding): {}",
                        commit.commit.get(..12).unwrap_or(&commit.commit),
                        commit.differ_without_hit.join(", ")
                    ),
                );
            }
            if !commit.failed_tasks.is_empty() {
                put(
                    &mut out,
                    format!(
                        "  {}: did not end ok without the cache (not a finding): {}",
                        commit.commit.get(..12).unwrap_or(&commit.commit),
                        commit.failed_tasks.join(", ")
                    ),
                );
            }
            if !commit.tasks_differ.is_empty() {
                put(
                    &mut out,
                    format!(
                        "  {}: tasks in one run only: {}",
                        commit.commit.get(..12).unwrap_or(&commit.commit),
                        commit.tasks_differ.join(", ")
                    ),
                );
            }
        }
        if let Some(error) = &repository.error {
            put(&mut out, format!("  ERROR: {error}"));
        }
    }
    for finding in &report.findings {
        let kind = match finding.kind {
            Kind::FalseHit => "FALSE HIT",
            Kind::MissedAffected => "MISSED AFFECTED",
        };
        put(
            &mut out,
            format!(
                "{kind}: {} {} {} key {} path {}: {}",
                finding.repository,
                finding.commit,
                finding.task,
                finding.key.as_deref().unwrap_or("-"),
                finding.path,
                finding.detail
            ),
        );
    }
    let totals = &report.totals;
    put(
        &mut out,
        format!(
            "corpus: {} repositories, {} commits, {} false hits, {} missed affected, {} errors, {} hits, {} misses, {}",
            totals.repositories,
            totals.commits,
            totals.false_hits,
            totals.missed_affected,
            totals.errors,
            totals.hits,
            totals.misses,
            seconds(totals.duration_ms)
        ),
    );
    match &report.soak {
        Some(soak) if soak.counts => put(&mut out, "soak: week counted".to_owned()),
        Some(soak) => put(
            &mut out,
            format!("soak: week not counted: {}", soak.reasons.join("; ")),
        ),
        None => {}
    }
    out
}

/// Whether a report counts toward the soak, and why not.
pub(crate) fn soak(report: &Report) -> Soak {
    let mut reasons = Vec::new();
    let totals = &report.totals;
    if totals.false_hits > 0 {
        reasons.push(format!("{} false hits", totals.false_hits));
    }
    if totals.missed_affected > 0 {
        reasons.push(format!("{} missed affected", totals.missed_affected));
    }
    if totals.errors > 0 {
        reasons.push(format!(
            "{} repositories could not be replayed",
            totals.errors
        ));
    }
    for repository in &report.repositories {
        for commit in &repository.commits {
            if !commit.blind.is_empty() {
                reasons.push(format!(
                    "blind: {} {} {}",
                    repository.name,
                    commit.commit.get(..12).unwrap_or(&commit.commit),
                    commit.blind.join(", ")
                ));
            }
        }
        for file in &repository.non_reproducible {
            if file.source == Source::Late {
                reasons.push(format!(
                    "non-reproducible-late: {} {} {} {}",
                    repository.name,
                    file.commit
                        .as_deref()
                        .map_or("", |c| c.get(..12).unwrap_or(c)),
                    file.task,
                    file.path
                ));
            }
        }
    }
    Soak {
        counts: reasons.is_empty(),
        reasons,
    }
}
