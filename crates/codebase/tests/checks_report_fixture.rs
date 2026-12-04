//! MIS-0053 J5 (what a test can check of it): the repository `tests/fixtures/run/checks-report/`
//! that the job `checks-report` of `.github/workflows/ci.yml` runs `codebase run check` on. It
//! has a fan-out of three steps, a `project` matrix over two projects, a step skipped by `when`
//! and a gate; nothing fails; the report lists one check per instance. Without the inputs of
//! GitHub, `--checks github` falls back with CBK-0548 on standard error, which is what the job
//! looks for on a pull request of this repository. The job's own shape (its permissions, where
//! the token goes, when it is skipped) is read from `ci.yml`.
//!
//! The tasks of the fixture are `sh` scripts: Unix only.

mod support;

use std::fs;

use support::{Test, repo_root};

#[cfg(unix)]
mod run {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use super::support::{Scratch, Test, code, err, git, init_repository, out, repo_root};
    use std::error::Error;
    use std::fs;

    fn copy_dir(from: &Path, to: &Path) -> Test {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let target = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy_dir(&entry.path(), &target)?;
            } else {
                fs::copy(entry.path(), target)?;
            }
        }
        Ok(())
    }

    fn fixture(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
        let dir = scratch.0.join("checks-report");
        copy_dir(&repo_root().join("tests/fixtures/run/checks-report"), &dir)?;
        init_repository(&dir)?;
        git(&dir, &["branch", "-M", "main"])?;
        Ok(dir)
    }

    fn run(dir: &Path, args: &[&str]) -> Result<std::process::Output, Box<dyn Error>> {
        Ok(Command::new(env!("CARGO_BIN_EXE_codebase"))
            .args(args)
            .current_dir(dir)
            .env_remove("GITHUB_TOKEN")
            .env_remove("GITHUB_REPOSITORY")
            .env_remove("GITHUB_SHA")
            .env_remove("GITHUB_EVENT_PATH")
            .output()?)
    }

    #[test]
    fn the_fixture_runs_green_and_the_report_has_one_row_per_instance() -> Test {
        let scratch = Scratch::new("checks-report")?;
        let dir = fixture(&scratch)?;
        let summary = scratch.0.join("summary.md");
        let path = summary.to_string_lossy().into_owned();
        let output = run(&dir, &["run", "check", "--plain", "--report-md", &path])?;
        assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
        let report = fs::read_to_string(&summary)?;
        for row in [
            "| ✓ | fan-a | success |",
            "| ✓ | fan-b | success |",
            "| ✓ | fan-c | success |",
            "| ✓ | per-project (packages/a) | success |",
            "| ✓ | per-project (packages/b) | success |",
            "| - | never | skipped |",
            "| ✓ | checks | success |",
        ] {
            assert!(report.contains(row), "{row} in\n{report}");
        }
        assert!(report.starts_with("### check\n"), "{report}");
        assert!(
            out(&output).contains("7 checks: 6 successful, 0 failing, 1 skipped, 0 cancelled"),
            "{}",
            out(&output)
        );
        Ok(())
    }

    #[test]
    fn without_the_inputs_of_github_checks_github_falls_back_with_cbk_0548() -> Test {
        let scratch = Scratch::new("checks-report-fallback")?;
        let dir = fixture(&scratch)?;
        let output = run(&dir, &["run", "check", "--plain", "--checks", "github"])?;
        // The fallback never changes the exit code.
        assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
        assert!(
            err(&output).contains("warning[CBK-0548]"),
            "{}",
            err(&output)
        );
        Ok(())
    }
}

fn ci() -> Result<String, Box<dyn std::error::Error>> {
    Ok(fs::read_to_string(repo_root().join(".github/workflows/ci.yml"))?.replace("\r\n", "\n"))
}

/// The text of the job `checks-report`, up to the next job (a line of two spaces and a name).
fn job(text: &str) -> Result<String, Box<dyn std::error::Error>> {
    let start = text
        .find("\n  checks-report:\n")
        .ok_or("ci.yml has no job checks-report")?;
    let rest = &text[start + 1..];
    let end = rest
        .match_indices("\n  ")
        .find(|(at, _)| {
            rest[at + 3..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphabetic())
        })
        .map(|(at, _)| at)
        .unwrap_or(rest.len());
    Ok(rest[..end].to_owned())
}

#[test]
fn the_job_writes_checks_with_the_token_of_the_run_and_nothing_wider() -> Test {
    let text = ci()?;
    let job = job(&text)?;
    assert!(
        job.contains("permissions:\n      contents: read\n      checks: write\n"),
        "{job}"
    );
    assert!(!job.contains("secrets."), "no secret but the token: {job}");
    assert!(!job.contains("write-all"), "{job}");
    // The token is given to the one step that posts, not to the job.
    let step = job.find("GITHUB_TOKEN").ok_or("no GITHUB_TOKEN")?;
    let steps = job.find("    steps:\n").ok_or("steps")?;
    assert!(
        step > steps,
        "GITHUB_TOKEN is in a step, not in the job env: {job}"
    );
    assert_eq!(job.matches("GITHUB_TOKEN").count(), 1, "{job}");
    assert!(
        job.contains("--report-md \"$GITHUB_STEP_SUMMARY\" --checks github"),
        "{job}"
    );
    assert!(job.contains("tests/fixtures/run/checks-report"), "{job}");
    assert!(!job.contains("--cache"), "{job}");
    // The rule of the other jobs: skipped when `scope` says the run is reduced.
    assert!(
        job.contains("needs.scope.outputs.mode != 'reduced'"),
        "{job}"
    );
    // Failure condition: the fallback codes, on a pull request whose head is this repository.
    assert!(job.contains("CBK-0548"), "{job}");
    assert!(
        job.contains("github.event.pull_request.head.repo.full_name"),
        "{job}"
    );
    Ok(())
}

#[test]
fn the_fixture_exists_and_is_small() -> Test {
    let dir = repo_root().join("tests/fixtures/run/checks-report");
    let contract = fs::read_to_string(dir.join("codebase.toml"))?;
    for needle in ["matrix = { project", "when = ", "targets = []", "needs = ["] {
        assert!(contract.contains(needle), "{needle}");
    }
    Ok(())
}
