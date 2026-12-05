//! Milestone J2 acceptance check (MIS-0037), the logic of the `scope` job of `ci.yml`:
//! `.github/workflows/scope.sh` says `reduced` only when rule L2 of the contract proves that
//! the commit under test differs from a fully tested commit only in `work/`, `design/` or
//! `research/`, and `full` on everything else, an error included.
//!
//! Each test builds a real git repository in a temporary directory and runs the script with
//! a fake `gh` on `PATH` that answers from files: the runs of the workflow, and the jobs of a
//! run. The script runs on the Linux runner only, so these tests run on Linux only.
#![cfg(target_os = "linux")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../.github/workflows/scope.sh");
const REPO: &str = "owner/codebase";
const WORKFLOW: &str = "ci.yml";
const CHECKS: [&str; 3] = [
    "check (ubuntu-24.04)",
    "check (macos-15)",
    "check (windows-2025)",
];

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A scratch directory with a git repository (`repo/`) and the fake API (`api/`, `bin/gh`).
struct Scratch {
    root: PathBuf,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

impl Scratch {
    fn new(name: &str) -> Result<Self> {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root =
            std::env::temp_dir().join(format!("xtask-scope-{name}-{}-{n}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(root.join("repo"))?;
        fs::create_dir_all(root.join("api"))?;
        fs::create_dir_all(root.join("bin"))?;
        let scratch = Self { root };
        scratch.git(&["init", "--quiet", "--initial-branch=main"])?;
        // The fake `gh api <url>`: the runs of the workflow from `api/runs.json`, the jobs of
        // run <id> from `api/jobs-<id>.json`, anything else (or a missing file) fails.
        scratch.write_gh(
            r#"#!/usr/bin/env bash
url="${@: -1}"
api="$(dirname "$0")/../api"
echo "$url" >> "$api/calls.log"
case "$url" in
  */actions/workflows/*/runs\?*) file="$api/runs.json" ;;
  */actions/runs/*/jobs\?*) id="${url#*/actions/runs/}"; file="$api/jobs-${id%%/*}.json" ;;
  *) echo "fake gh: unknown url $url" >&2; exit 1 ;;
esac
[ -f "$file" ] || { echo "fake gh: HTTP 404 for $url" >&2; exit 1; }
cat "$file"
"#,
        )?;
        Ok(scratch)
    }

    fn repo(&self) -> PathBuf {
        self.root.join("repo")
    }

    fn write_gh(&self, text: &str) -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let path = self.root.join("bin/gh");
        fs::write(&path, text)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
        Ok(())
    }

    fn git(&self, args: &[&str]) -> Result<String> {
        let output = Command::new("git")
            .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
            .args(args)
            .current_dir(self.repo())
            .env("GIT_AUTHOR_NAME", "scope test")
            .env("GIT_AUTHOR_EMAIL", "scope@example.invalid")
            .env("GIT_COMMITTER_NAME", "scope test")
            .env("GIT_COMMITTER_EMAIL", "scope@example.invalid")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()?;
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(String::from_utf8(output.stdout)?.trim().to_owned())
    }

    /// Writes the files (a `None` content deletes the file), commits, returns the sha.
    fn commit(&self, files: &[(&str, Option<&str>)]) -> Result<String> {
        for (path, content) in files {
            let target = self.repo().join(path);
            match content {
                Some(text) => {
                    if let Some(parent) = target.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::write(&target, text)?;
                }
                None => fs::remove_file(&target)?,
            }
        }
        self.git(&["add", "-A"])?;
        self.git(&["commit", "--quiet", "--allow-empty", "-m", "change"])?;
        self.git(&["rev-parse", "HEAD"])
    }

    /// The first commit: a crate, a doc, a report, the root files.
    fn initial(&self) -> Result<String> {
        self.commit(&[
            ("crates/a/src/lib.rs", Some("pub fn a() {}\n")),
            ("docs/cli.md", Some("# CLI\n")),
            ("work/runs/r.md", Some("report\n")),
            ("design/00-index.md", Some("index\n")),
            ("research/survey.md", Some("survey\n")),
            ("README.md", Some("# Readme\n")),
            (".github/workflows/ci.yml", Some("name: ci\n")),
        ])
    }

    /// `api/runs.json`: the successful runs, newest first, as `(id, head_sha)`.
    fn runs(&self, runs: &[(u64, &str)]) -> Result<()> {
        let items: Vec<String> = runs
            .iter()
            .map(|(id, sha)| {
                format!(
                    r#"{{"id":{id},"head_sha":"{sha}","status":"completed","conclusion":"success","event":"pull_request"}}"#
                )
            })
            .collect();
        fs::write(
            self.root.join("api/runs.json"),
            format!(
                r#"{{"total_count":{},"workflow_runs":[{}]}}"#,
                items.len(),
                items.join(",")
            ),
        )?;
        Ok(())
    }

    /// `api/jobs-<id>.json`: the jobs `(name, conclusion, base step)`, plus `scope` and `gate`.
    fn jobs(&self, id: u64, jobs: &[(&str, &str, Option<&str>)]) -> Result<()> {
        let mut items = vec![
            r#"{"name":"scope","conclusion":"success","steps":[{"name":"Decide","conclusion":"success"}]}"#.to_owned(),
            r#"{"name":"gate","conclusion":"success","steps":[]}"#.to_owned(),
        ];
        for (name, conclusion, base) in jobs {
            let mut steps = vec![r#"{"name":"Set up job","conclusion":"success"}"#.to_owned()];
            if let Some(base) = base {
                steps.push(format!(
                    r#"{{"name":"Base of the run: {base}","conclusion":"success"}}"#
                ));
            }
            steps.push(r#"{"name":"Tests","conclusion":"success"}"#.to_owned());
            items.push(format!(
                r#"{{"name":"{name}","conclusion":"{conclusion}","steps":[{}]}}"#,
                steps.join(",")
            ));
        }
        fs::write(
            self.root.join(format!("api/jobs-{id}.json")),
            format!(
                r#"{{"total_count":{},"jobs":[{}]}}"#,
                items.len(),
                items.join(",")
            ),
        )?;
        Ok(())
    }

    /// A green full run: three `check` jobs `success`, each naming `base` (if any).
    fn green(&self, id: u64, base: Option<&str>) -> Result<()> {
        let jobs: Vec<(&str, &str, Option<&str>)> =
            CHECKS.iter().map(|name| (*name, "success", base)).collect();
        self.jobs(id, &jobs)
    }

    fn scope(&self, event: &str, head: &str) -> Result<Outcome> {
        self.scope_with(event, head, &[])
    }

    fn scope_with(&self, event: &str, head: &str, env: &[(&str, &str)]) -> Result<Outcome> {
        let output_file = self.root.join("github_output");
        fs::remove_file(&output_file).ok();
        let path = format!(
            "{}:{}",
            self.root.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut command = Command::new("bash");
        command
            .arg(SCRIPT)
            .current_dir(self.repo())
            .env("PATH", path)
            .env("SCOPE_EVENT", event)
            .env("SCOPE_HEAD", head)
            .env("SCOPE_REPO", REPO)
            .env("SCOPE_WORKFLOW", WORKFLOW)
            .env("SCOPE_RUN_ID", "999")
            .env("GITHUB_OUTPUT", &output_file)
            .env("GH_TOKEN", "not-a-token");
        for (key, value) in env {
            command.env(key, value);
        }
        let output = command.output()?;
        let log = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let written = fs::read_to_string(&output_file).unwrap_or_default();
        // Each output is written exactly once: a second line would be ambiguous.
        let value = |key: &str| {
            let values: Vec<String> = written
                .lines()
                .filter_map(|line| line.strip_prefix(&format!("{key}=")).map(str::to_owned))
                .collect();
            match values.as_slice() {
                [one] => Some(one.clone()),
                _ => None,
            }
        };
        Ok(Outcome {
            exit: output.status.code(),
            mode: value("mode"),
            base: value("base"),
            log,
        })
    }

    /// A pull request: `base` and `head` merged as GitHub does (first parent the base), the
    /// merge commit checked out. Returns its sha.
    fn checkout_merge(&self, base: &str, head: &str) -> Result<String> {
        self.git(&["checkout", "--quiet", "--detach", base])?;
        self.git(&["merge", "--quiet", "--no-ff", "--no-edit", head])?;
        self.git(&["rev-parse", "HEAD"])
    }
}

#[derive(Debug)]
struct Outcome {
    exit: Option<i32>,
    mode: Option<String>,
    base: Option<String>,
    log: String,
}

impl Outcome {
    fn assert_mode(&self, expected: &str) {
        assert_eq!(self.exit, Some(0), "scope exits 0:\n{}", self.log);
        assert_eq!(
            self.mode.as_deref(),
            Some(expected),
            "verdict expected {expected}:\n{}",
            self.log
        );
        assert!(
            self.log.contains(&format!("scope: verdict {expected}")),
            "the verdict is in the log:\n{}",
            self.log
        );
    }
}

// ----- push: the commit under test is the pushed commit -----

#[test]
fn a_push_that_changes_only_an_ignored_tree_is_reduced_and_cites_b() -> Result<()> {
    for tree in ["work", "design", "research"] {
        let s = Scratch::new("push-ignored")?;
        let b = s.initial()?;
        let file = format!("{tree}/new/report.md");
        let head = s.commit(&[(file.as_str(), Some("new\n"))])?;
        s.runs(&[(41, &b)])?;
        s.green(41, None)?;
        let outcome = s.scope("push", &head)?;
        outcome.assert_mode("reduced");
        assert!(
            outcome.log.contains(&format!("B {b}, run 41")),
            "{}",
            outcome.log
        );
        assert!(outcome.log.contains(&file), "the changed path is printed");
    }
    Ok(())
}

#[test]
fn a_push_with_no_change_since_b_is_reduced() -> Result<()> {
    let s = Scratch::new("push-same")?;
    let b = s.initial()?;
    s.runs(&[(41, &b)])?;
    s.green(41, None)?;
    s.scope("push", &b)?.assert_mode("reduced");
    Ok(())
}

#[test]
fn a_push_that_changes_any_other_path_is_full() -> Result<()> {
    for path in [
        "crates/a/src/lib.rs",
        "docs/cli.md",
        "README.md",
        "AGENTS.md",
        ".github/workflows/ci.yml",
        "workers/x.md",
        "work.md",
        "designs/x.md",
        "layers/base/x.md",
        "xtask/src/main.rs",
    ] {
        let s = Scratch::new("push-tested")?;
        let b = s.initial()?;
        // An ignored change beside it does not hide it.
        let head = s.commit(&[
            ("work/runs/r.md", Some("edited\n")),
            (path, Some("edited\n")),
        ])?;
        s.runs(&[(41, &b)])?;
        s.green(41, None)?;
        let outcome = s.scope("push", &head)?;
        outcome.assert_mode("full");
        assert!(
            outcome.log.contains(path),
            "{path} is printed:\n{}",
            outcome.log
        );
    }
    Ok(())
}

#[test]
fn a_rename_of_code_into_an_ignored_tree_is_full() -> Result<()> {
    let s = Scratch::new("rename")?;
    let b = s.initial()?;
    s.git(&["mv", "crates/a/src/lib.rs", "work/lib.rs"])?;
    s.git(&["commit", "--quiet", "-m", "move"])?;
    let head = s.git(&["rev-parse", "HEAD"])?;
    s.runs(&[(41, &b)])?;
    s.green(41, None)?;
    s.scope("push", &head)?.assert_mode("full");
    Ok(())
}

#[test]
fn a_deleted_code_file_is_full() -> Result<()> {
    let s = Scratch::new("delete")?;
    let b = s.initial()?;
    let head = s.commit(&[("crates/a/src/lib.rs", None)])?;
    s.runs(&[(41, &b)])?;
    s.green(41, None)?;
    s.scope("push", &head)?.assert_mode("full");
    Ok(())
}

#[test]
fn a_run_whose_checks_are_not_all_success_is_not_a_b() -> Result<()> {
    let cases: [&[(&str, &str, Option<&str>)]; 5] = [
        // A reduced run: the check jobs are skipped (expanded, or as one job).
        &[
            (CHECKS[0], "skipped", None),
            (CHECKS[1], "skipped", None),
            (CHECKS[2], "skipped", None),
        ],
        &[("check (${{ matrix.os }})", "skipped", None)],
        &[
            (CHECKS[0], "success", None),
            (CHECKS[1], "cancelled", None),
            (CHECKS[2], "success", None),
        ],
        &[
            (CHECKS[0], "success", None),
            (CHECKS[1], "success", None),
            (CHECKS[2], "failure", None),
        ],
        // No check job at all.
        &[],
    ];
    for jobs in cases {
        let s = Scratch::new("not-green")?;
        let b = s.initial()?;
        let head = s.commit(&[("work/runs/r.md", Some("edited\n"))])?;
        s.runs(&[(41, &b)])?;
        s.jobs(41, jobs)?;
        s.scope("push", &head)?.assert_mode("full");
    }
    Ok(())
}

/// The three green `check` jobs plus extra jobs `(name, conclusion)`.
fn green_with(s: &Scratch, id: u64, extra: &[(&str, &str)]) -> Result<()> {
    let mut jobs: Vec<(&str, &str, Option<&str>)> =
        CHECKS.iter().map(|name| (*name, "success", None)).collect();
    jobs.extend(
        extra
            .iter()
            .map(|(name, conclusion)| (*name, *conclusion, None)),
    );
    s.jobs(id, &jobs)
}

#[test]
fn a_run_with_a_red_checks_report_is_not_a_b() -> Result<()> {
    // NB-0103 N5: a failed, cancelled or skipped `checks-report` stops the citation.
    for conclusion in ["failure", "cancelled", "skipped", "timed_out"] {
        let s = Scratch::new("report-red")?;
        let b = s.initial()?;
        let head = s.commit(&[("work/runs/r.md", Some("edited\n"))])?;
        s.runs(&[(41, &b)])?;
        green_with(&s, 41, &[("checks-report", conclusion)])?;
        let outcome = s.scope("push", &head)?;
        outcome.assert_mode("full");
        assert!(
            outcome.log.contains("checks-report"),
            "the reason is printed: {}",
            outcome.log
        );
    }
    Ok(())
}

#[test]
fn a_run_with_a_green_checks_report_is_a_b() -> Result<()> {
    let s = Scratch::new("report-green")?;
    let b = s.initial()?;
    let head = s.commit(&[("work/runs/r.md", Some("edited\n"))])?;
    s.runs(&[(41, &b)])?;
    green_with(&s, 41, &[("checks-report", "success")])?;
    s.scope("push", &head)?.assert_mode("reduced");
    Ok(())
}

#[test]
fn a_run_without_a_checks_report_job_is_still_a_b() -> Result<()> {
    // Older runs have no such job: only the `check (...)` jobs count then.
    let s = Scratch::new("report-absent")?;
    let b = s.initial()?;
    let head = s.commit(&[("work/runs/r.md", Some("edited\n"))])?;
    s.runs(&[(41, &b)])?;
    s.green(41, None)?;
    s.scope("push", &head)?.assert_mode("reduced");
    Ok(())
}

#[test]
fn a_rejected_candidate_does_not_stop_the_search() -> Result<()> {
    let s = Scratch::new("search")?;
    let b1 = s.initial()?;
    let b2 = s.commit(&[("work/runs/r.md", Some("review\n"))])?;
    let head = s.commit(&[("work/runs/r.md", Some("done\n"))])?;
    // The newest run, on b2, was reduced; the older one, on b1, was full and green.
    s.runs(&[(52, &b2), (41, &b1)])?;
    s.jobs(52, &[("check (${{ matrix.os }})", "skipped", None)])?;
    s.green(41, None)?;
    let outcome = s.scope("push", &head)?;
    outcome.assert_mode("reduced");
    assert!(
        outcome.log.contains(&format!("B {b1}, run 41")),
        "{}",
        outcome.log
    );
    Ok(())
}

#[test]
fn a_b_that_is_not_an_ancestor_is_not_a_b() -> Result<()> {
    let s = Scratch::new("sibling")?;
    let root = s.initial()?;
    let sibling = s.commit(&[("work/runs/r.md", Some("sibling\n"))])?;
    s.git(&["checkout", "--quiet", "--detach", &root])?;
    let head = s.commit(&[
        ("work/runs/r.md", Some("sibling\n")),
        ("work/runs/other.md", Some("other\n")),
    ])?;
    // `head` differs from `sibling` in work/ only, but `sibling` is not its ancestor.
    assert_ne!(head, sibling);
    s.runs(&[(41, &sibling)])?;
    s.green(41, None)?;
    s.scope("push", &head)?.assert_mode("full");
    Ok(())
}

#[test]
fn a_b_missing_from_the_clone_is_not_a_b() -> Result<()> {
    let s = Scratch::new("missing")?;
    let _ = s.initial()?;
    let head = s.commit(&[("work/runs/r.md", Some("edited\n"))])?;
    let unknown = "0123456789abcdef0123456789abcdef01234567";
    s.runs(&[(41, unknown)])?;
    s.green(41, None)?;
    s.scope("push", &head)?.assert_mode("full");
    Ok(())
}

#[test]
fn no_successful_run_is_full() -> Result<()> {
    let s = Scratch::new("no-run")?;
    let _ = s.initial()?;
    let head = s.commit(&[("work/runs/r.md", Some("edited\n"))])?;
    s.runs(&[])?;
    s.scope("push", &head)?.assert_mode("full");
    Ok(())
}

#[test]
fn every_failure_of_the_api_is_full() -> Result<()> {
    // The runs cannot be read.
    let s = Scratch::new("api-runs")?;
    let b = s.initial()?;
    let head = s.commit(&[("work/runs/r.md", Some("edited\n"))])?;
    s.green(41, None)?;
    s.scope("push", &head)?.assert_mode("full");

    // The runs are not JSON.
    fs::write(s.root.join("api/runs.json"), "<html>rate limited</html>")?;
    s.scope("push", &head)?.assert_mode("full");

    // The runs are JSON of another shape.
    fs::write(s.root.join("api/runs.json"), r#"{"message":"Not Found"}"#)?;
    s.scope("push", &head)?.assert_mode("full");

    // The jobs of B's run cannot be read, or are not JSON.
    s.runs(&[(41, &b)])?;
    fs::remove_file(s.root.join("api/jobs-41.json"))?;
    s.scope("push", &head)?.assert_mode("full");
    fs::write(s.root.join("api/jobs-41.json"), "not json")?;
    s.scope("push", &head)?.assert_mode("full");

    // `gh` hangs: the timeout of the call ends it.
    s.green(41, None)?;
    s.write_gh("#!/usr/bin/env bash\nsleep 30\n")?;
    s.scope_with("push", &head, &[("SCOPE_API_TIMEOUT", "1")])?
        .assert_mode("full");
    Ok(())
}

#[test]
fn a_missing_gh_is_full() -> Result<()> {
    let s = Scratch::new("no-gh")?;
    let b = s.initial()?;
    let head = s.commit(&[("work/runs/r.md", Some("edited\n"))])?;
    s.runs(&[(41, &b)])?;
    s.green(41, None)?;
    fs::remove_file(s.root.join("bin/gh"))?;
    // PATH holds only what the script needs besides gh: links to git, jq, timeout and bash.
    let only = s.root.join("only");
    fs::create_dir_all(&only)?;
    for tool in ["git", "jq", "timeout", "bash"] {
        let output = Command::new("bash")
            .args(["-c", &format!("command -v {tool}")])
            .output()?;
        let target = String::from_utf8(output.stdout)?.trim().to_owned();
        assert!(!target.is_empty(), "{tool} is installed");
        std::os::unix::fs::symlink(target, only.join(tool))?;
    }
    let dirs = [only.display().to_string()];
    let outcome = Command::new("bash")
        .arg(SCRIPT)
        .current_dir(s.repo())
        .env("PATH", dirs.join(":"))
        .env("SCOPE_EVENT", "push")
        .env("SCOPE_HEAD", &head)
        .env("SCOPE_REPO", REPO)
        .env("SCOPE_WORKFLOW", WORKFLOW)
        .env("GITHUB_OUTPUT", s.root.join("github_output"))
        .output()?;
    let log = String::from_utf8_lossy(&outcome.stdout).into_owned();
    assert_eq!(outcome.status.code(), Some(0), "{log}");
    assert!(log.contains("gh is not installed"), "{log}");
    assert_eq!(
        fs::read_to_string(s.root.join("github_output"))?,
        "mode=full\nbase=none\n"
    );
    Ok(())
}

#[test]
fn a_bad_input_is_full() -> Result<()> {
    let s = Scratch::new("inputs")?;
    let b = s.initial()?;
    let head = s.commit(&[("work/runs/r.md", Some("edited\n"))])?;
    s.runs(&[(41, &b)])?;
    s.green(41, None)?;
    // The commit under test is not a full sha, or not in the clone.
    s.scope("push", "HEAD")?.assert_mode("full");
    s.scope("push", &head[..12])?.assert_mode("full");
    s.scope("push", "0123456789abcdef0123456789abcdef01234567")?
        .assert_mode("full");
    // An event the rule does not know.
    s.scope("workflow_dispatch", &head)?.assert_mode("full");
    s.scope("", &head)?.assert_mode("full");
    // The control: the same inputs with a good event are reduced.
    s.scope("push", &head)?.assert_mode("reduced");
    Ok(())
}

#[test]
fn a_run_that_is_this_run_is_not_a_b() -> Result<()> {
    let s = Scratch::new("self")?;
    let b = s.initial()?;
    s.runs(&[(999, &b)])?;
    s.green(999, None)?;
    s.scope("push", &b)?.assert_mode("full");
    Ok(())
}

// ----- pull_request: HEAD is the merge commit, the commit under test its head -----

/// main: `initial`; the branch: one code commit (tested in full by run 41 against base
/// `initial`), then a report. Returns (scratch, base, b, head).
fn pull_request(name: &str) -> Result<(Scratch, String, String, String)> {
    let s = Scratch::new(name)?;
    let base = s.initial()?;
    s.git(&["checkout", "--quiet", "-b", "mission"])?;
    let b = s.commit(&[("crates/a/src/lib.rs", Some("pub fn b() {}\n"))])?;
    let head = s.commit(&[("work/runs/MIS-0001/report.md", Some("report\n"))])?;
    s.runs(&[(41, &b)])?;
    s.green(41, Some(&base))?;
    Ok((s, base, b, head))
}

#[test]
fn a_report_on_a_pull_request_with_the_same_base_is_reduced() -> Result<()> {
    let (s, base, b, head) = pull_request("pr-same-base")?;
    s.checkout_merge(&base, &head)?;
    let outcome = s.scope("pull_request", &head)?;
    outcome.assert_mode("reduced");
    assert_eq!(
        outcome.base.as_deref(),
        Some(base.as_str()),
        "the base is an output"
    );
    assert!(
        outcome.log.contains(&format!("B {b}, run 41")),
        "{}",
        outcome.log
    );
    Ok(())
}

#[test]
fn a_base_that_moved_in_ignored_paths_only_is_reduced() -> Result<()> {
    let (s, base, _b, head) = pull_request("pr-base-work")?;
    s.git(&["checkout", "--quiet", "main"])?;
    let new_base = s.commit(&[("work/missions/MIS-0002.md", Some("ready\n"))])?;
    assert_ne!(new_base, base);
    s.checkout_merge(&new_base, &head)?;
    let outcome = s.scope("pull_request", &head)?;
    outcome.assert_mode("reduced");
    assert_eq!(outcome.base.as_deref(), Some(new_base.as_str()));
    Ok(())
}

#[test]
fn a_base_that_moved_in_a_tested_path_is_full() -> Result<()> {
    for path in ["crates/other/src/lib.rs", "docs/cli.md", "README.md"] {
        let (s, _base, _b, head) = pull_request("pr-base-code")?;
        s.git(&["checkout", "--quiet", "main"])?;
        let new_base = s.commit(&[(path, Some("merged elsewhere\n"))])?;
        s.checkout_merge(&new_base, &head)?;
        let outcome = s.scope("pull_request", &head)?;
        outcome.assert_mode("full");
        assert_eq!(
            outcome.base.as_deref(),
            Some(new_base.as_str()),
            "a full run states its base too, for the runs after it"
        );
    }
    Ok(())
}

#[test]
fn a_run_whose_base_cannot_be_read_is_not_a_b_for_a_pull_request() -> Result<()> {
    let cases: [&[Option<&str>]; 4] = [
        // Runs written before the step existed, and runs on a push, which name no base.
        &[None, None, None],
        &[Some("none"), Some("none"), Some("none")],
        // The jobs disagree, or one does not say.
        &[
            Some("1111111111111111111111111111111111111111"),
            Some("2222222222222222222222222222222222222222"),
            Some("1111111111111111111111111111111111111111"),
        ],
        &[Some("BASE"), None, Some("BASE")],
    ];
    for bases in cases {
        let (s, base, _b, head) = pull_request("pr-no-base")?;
        let jobs: Vec<(&str, &str, Option<&str>)> = CHECKS
            .iter()
            .zip(bases.iter())
            .map(|(name, step)| {
                let step = step.map(|text| if text == "BASE" { base.as_str() } else { text });
                (*name, "success", step)
            })
            .collect();
        s.jobs(41, &jobs)?;
        s.checkout_merge(&base, &head)?;
        s.scope("pull_request", &head)?.assert_mode("full");
    }
    Ok(())
}

#[test]
fn a_base_missing_from_the_clone_is_full() -> Result<()> {
    let (s, base, _b, head) = pull_request("pr-base-missing")?;
    s.green(41, Some("0123456789abcdef0123456789abcdef01234567"))?;
    s.checkout_merge(&base, &head)?;
    s.scope("pull_request", &head)?.assert_mode("full");
    Ok(())
}

#[test]
fn a_pull_request_whose_head_is_not_a_merge_is_full() -> Result<()> {
    let (s, _base, _b, head) = pull_request("pr-no-merge")?;
    // HEAD is the head itself, not the merge commit GitHub checks out.
    let outcome = s.scope("pull_request", &head)?;
    outcome.assert_mode("full");
    assert_eq!(outcome.base.as_deref(), Some("none"));
    // A merge whose second parent is not the head under test.
    let (s, base, b, head) = pull_request("pr-other-merge")?;
    s.checkout_merge(&base, &b)?;
    s.scope("pull_request", &head)?.assert_mode("full");
    Ok(())
}

#[test]
fn a_code_commit_on_a_pull_request_is_full() -> Result<()> {
    let (s, base, _b, _head) = pull_request("pr-code")?;
    let head = s.commit(&[("crates/a/src/lib.rs", Some("pub fn c() {}\n"))])?;
    s.checkout_merge(&base, &head)?;
    s.scope("pull_request", &head)?.assert_mode("full");
    Ok(())
}

#[test]
fn the_script_never_lists_more_than_the_ignored_trees() -> Result<()> {
    // L1: exactly work/, design/ and research/. A fourth tree in the script fails here.
    let text = fs::read_to_string(Path::new(SCRIPT))?;
    let line = text
        .lines()
        .find(|line| line.contains("work/?*"))
        .ok_or("the case of the ignored trees")?;
    assert_eq!(
        line.trim(),
        "work/?* | design/?* | research/?*) return 0 ;;"
    );
    Ok(())
}

/// Runs git in the scratch repository with `input` on its standard input.
fn git_input(s: &Scratch, args: &[&str], input: &str) -> Result<String> {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new("git")
        .args(args)
        .current_dir(s.repo())
        .env("GIT_AUTHOR_NAME", "scope test")
        .env("GIT_AUTHOR_EMAIL", "scope@example.invalid")
        .env("GIT_COMMITTER_NAME", "scope test")
        .env("GIT_COMMITTER_EMAIL", "scope@example.invalid")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("the stdin of git")?
        .write_all(input.as_bytes())?;
    let output = child.wait_with_output()?;
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

#[test]
fn a_path_with_a_dot_dot_segment_under_an_ignored_tree_is_full() -> Result<()> {
    // Review of MIS-0037: a tree entry `work/../lib.rs`, which `git checkout` refuses but git
    // stores, must not count as a path under `work/`.
    let s = Scratch::new("dotdot")?;
    let b = s.initial()?;
    let blob = git_input(&s, &["hash-object", "-w", "--stdin"], "pub fn x() {}\n")?;
    let inner = git_input(&s, &["mktree"], &format!("100644 blob {blob}\tlib.rs\n"))?;
    let mut work = s.git(&["ls-tree", "HEAD:work"])?;
    work.push_str(&format!("\n040000 tree {inner}\t..\n"));
    let work = git_input(&s, &["mktree"], &work)?;
    let root: Vec<String> = s
        .git(&["ls-tree", "HEAD"])?
        .lines()
        .filter(|line| !line.ends_with("\twork"))
        .map(str::to_owned)
        .collect();
    let root = format!("{}\n040000 tree {work}\twork\n", root.join("\n"));
    let root = git_input(&s, &["mktree"], &root)?;
    let head = git_input(&s, &["commit-tree", &root, "-p", &b, "-m", "dotdot"], "")?;
    assert!(
        s.git(&["diff", "--name-only", &b, &head])?
            .contains("work/../lib.rs"),
        "the path is built as intended"
    );
    s.runs(&[(41, &b)])?;
    s.green(41, None)?;
    let outcome = s.scope("push", &head)?;
    outcome.assert_mode("full");
    assert!(
        outcome.log.contains("tested   work/../lib.rs"),
        "{}",
        outcome.log
    );
    Ok(())
}

#[test]
fn the_outputs_of_scope_reach_a_run_of_ci_yml_only_through_env() -> Result<()> {
    // Review of MIS-0037: `${{ }}` inside a `run:` is pasted into the script before bash reads
    // it; the outputs of `scope` go through `env` instead.
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../.github/workflows/ci.yml");
    let text = fs::read_to_string(path)?;
    let mut block: Option<usize> = None;
    let mut found = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let indent = line.len() - line.trim_start().len();
        if let Some(start) = block {
            if line.trim().is_empty() || indent > start {
                if line.contains("${{") {
                    found.push(format!("{}: {}", number + 1, line.trim()));
                }
                continue;
            }
            block = None;
        }
        let trimmed = line.trim_start().trim_start_matches("- ");
        if let Some(rest) = trimmed.strip_prefix("run:") {
            if rest.trim() == "|" {
                block = Some(indent);
            } else if rest.contains("${{") {
                found.push(format!("{}: {}", number + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "an expression inside a run of ci.yml: {found:#?}"
    );
    assert!(
        text.contains("SCOPE_MODE: ${{ needs.scope.outputs.mode"),
        "the mode reaches the step through env"
    );
    Ok(())
}
