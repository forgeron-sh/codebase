//! Milestones J2, J3 and J4 of MIS-0090 (DEC-0067, DEC-0068, `docs/hooks.md`):
//!
//! - J2 `codebase hook run <event>` runs the built-in steps of the event, with the findings and
//!   the exit code of `codebase commit-msg FILE` and `codebase check --staged`;
//! - J3 `codebase hooks install | uninstall | status`, in temporary repositories: the placement,
//!   the refusal over a hook that is not Codebase's, `--mode chain`, `--force`, byte-for-byte
//!   restoration, a second install that changes nothing, a stale dispatcher;
//! - J4 a real `git commit` goes through the dispatcher (Unix: git runs the `sh` script).
//!
//! Each test builds a git repository in a temporary directory.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-hooks-{name}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn git_env(command: &mut Command) -> &mut Command {
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
}

fn git_output(dir: &Path, args: &[&str]) -> Result<Output, Box<dyn Error>> {
    let mut command = Command::new("git");
    git_env(&mut command)
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir);
    Ok(command.output()?)
}

fn git(dir: &Path, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = git_output(dir, args)?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}

fn write(dir: &Path, path: &str, content: &str) -> Test {
    let full = dir.join(path);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(full, content)?;
    Ok(())
}

/// A contract with the Conventional Commits rule and a rule that refuses a `.env` file.
fn contract(hooks: &str) -> String {
    format!(
        "schema = 1\n\n[kinds.app]\npaths = [\"apps/*\"]\n\n[[rule]]\nid = \"commit-msg\"\ncommit_msg = {{}}\n\n[[rule]]\nid = \"no-env-files\"\nfor = \"kind:app\"\nseverity = \"error\"\nmessage = \"An environment file must not be committed.\"\nfix = \"Remove the file.\"\nforbids = [\".env\"]\n{hooks}"
    )
}

/// A committed repository holding `codebase.toml` and one conform file.
fn repo(hooks: &str) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("repo")?;
    git(&scratch.0, &["init", "-q"])?;
    write(&scratch.0, "codebase.toml", &contract(hooks))?;
    write(&scratch.0, "README.md", "# repo\n")?;
    write(
        &scratch.0,
        "apps/web/package.json",
        "{ \"name\": \"web\", \"version\": \"1.0.0\" }\n",
    )?;
    git(&scratch.0, &["add", "-A"])?;
    git(&scratch.0, &["commit", "-q", "-m", "chore: fixture"])?;
    Ok(scratch)
}

fn codebase_in(dir: &Path, args: &[&str]) -> Result<Output, Box<dyn Error>> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codebase"));
    git_env(&mut command).args(args).current_dir(dir);
    Ok(command.output()?)
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n")
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n")
}

fn code(output: &Output) -> Option<i32> {
    output.status.code()
}

fn assert_same(left: &Output, right: &Output) {
    assert_eq!(out(left), out(right), "standard output");
    assert_eq!(err(left), err(right), "standard error");
    assert_eq!(code(left), code(right), "exit code");
}

fn hooks_dir(dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let text = git(dir, &["rev-parse", "--git-path", "hooks"])?;
    let path = PathBuf::from(text.trim());
    Ok(if path.is_absolute() {
        path
    } else {
        dir.join(path)
    })
}

// ======================================================================= J2: hook run

#[test]
fn hook_run_commit_msg_is_commit_msg_on_the_messages_of_mis_0003() -> Test {
    let repo = repo("")?;
    for (message, expected) in [
        ("feat: add a thing\n", 0),
        ("feat(ui): add a thing\n\nA body.\n", 0),
        ("added a thing\n", 1),
        ("Feat: shout\n", 1),
        ("", 1),
    ] {
        write(&repo.0, "MSG", message)?;
        let by_hook = codebase_in(&repo.0, &["hook", "run", "commit-msg", "MSG"])?;
        let by_hand = codebase_in(&repo.0, &["commit-msg", "MSG"])?;
        assert_same(&by_hook, &by_hand);
        assert_eq!(
            code(&by_hook),
            Some(expected),
            "{message:?}: {}",
            out(&by_hook)
        );
        if expected == 1 {
            assert!(out(&by_hook).contains("commit-msg"), "{}", out(&by_hook));
        }
    }
    Ok(())
}

#[test]
fn hook_run_commit_msg_without_a_file_is_a_usage_error() -> Test {
    let repo = repo("")?;
    let output = codebase_in(&repo.0, &["hook", "run", "commit-msg"])?;
    assert_eq!(code(&output), Some(2), "{}", err(&output));
    assert!(err(&output).contains("commit-msg"), "{}", err(&output));
    // A file that does not exist is an environment problem, as for `codebase commit-msg`.
    let missing = codebase_in(&repo.0, &["hook", "run", "commit-msg", "NO-SUCH-FILE"])?;
    let by_hand = codebase_in(&repo.0, &["commit-msg", "NO-SUCH-FILE"])?;
    assert_same(&missing, &by_hand);
    assert_eq!(code(&missing), Some(4));
    Ok(())
}

#[test]
fn hook_run_pre_commit_is_check_staged() -> Test {
    let repo = repo("")?;
    // Nothing staged.
    let by_hook = codebase_in(&repo.0, &["hook", "run", "pre-commit"])?;
    let by_hand = codebase_in(&repo.0, &["check", "--staged"])?;
    assert_same(&by_hook, &by_hand);
    assert_eq!(code(&by_hook), Some(0), "{}", out(&by_hook));
    // A conform file, staged.
    write(&repo.0, "apps/web/a.md", "# a\n")?;
    git(&repo.0, &["add", "apps/web/a.md"])?;
    let by_hook = codebase_in(&repo.0, &["hook", "run", "pre-commit"])?;
    let by_hand = codebase_in(&repo.0, &["check", "--staged"])?;
    assert_same(&by_hook, &by_hand);
    assert_eq!(code(&by_hook), Some(0), "{}", out(&by_hook));
    // A `.env`, staged.
    write(&repo.0, "apps/web/.env", "A=1\n")?;
    git(&repo.0, &["add", "apps/web/.env"])?;
    let by_hook = codebase_in(&repo.0, &["hook", "run", "pre-commit"])?;
    let by_hand = codebase_in(&repo.0, &["check", "--staged"])?;
    assert_same(&by_hook, &by_hand);
    assert_eq!(code(&by_hook), Some(1), "{}", out(&by_hook));
    assert!(out(&by_hook).contains("no-env-files"), "{}", out(&by_hook));
    assert!(out(&by_hook).contains("apps/web/.env"), "{}", out(&by_hook));
    Ok(())
}

#[test]
fn pre_push_and_an_unknown_event_exit_2() -> Test {
    let repo = repo("")?;
    for event in ["pre-push", "post-merge", "nonsense"] {
        let output = codebase_in(&repo.0, &["hook", "run", event])?;
        assert_eq!(code(&output), Some(2), "{event}: {}", err(&output));
        assert!(err(&output).contains(event), "{event}: {}", err(&output));
        assert!(out(&output).is_empty(), "{event}: {}", out(&output));
    }
    let message = codebase_in(&repo.0, &["hook", "run", "pre-push"])?;
    assert!(
        err(&message).contains("pre-push"),
        "a clear message: {}",
        err(&message)
    );
    Ok(())
}

#[test]
fn the_steps_of_the_contract_are_the_ones_that_run() -> Test {
    // `commit-msg` runs `codebase:check` only: a bad message is not looked at.
    let only_check = repo("\n[hooks]\ncommit-msg = [\"codebase:check\"]\n")?;
    write(&only_check.0, "MSG", "added a thing\n")?;
    let output = codebase_in(&only_check.0, &["hook", "run", "commit-msg", "MSG"])?;
    assert_eq!(code(&output), Some(0), "{}", out(&output));
    // The same with the explicit default of each event.
    let defaults = repo_with_hooks_default()?;
    write(&defaults.0, "MSG", "added a thing\n")?;
    let output = codebase_in(&defaults.0, &["hook", "run", "commit-msg", "MSG"])?;
    assert_eq!(code(&output), Some(1), "{}", out(&output));
    // Two steps: the first failing step gives the exit code, both run.
    let both = repo("\n[hooks]\npre-commit = [\"codebase:check\", \"codebase:check\"]\n")?;
    write(&both.0, "apps/web/.env", "A=1\n")?;
    git(&both.0, &["add", "apps/web/.env"])?;
    let output = codebase_in(&both.0, &["hook", "run", "pre-commit"])?;
    assert_eq!(code(&output), Some(1), "{}", out(&output));
    assert_eq!(
        out(&output).matches("error[").count(),
        2,
        "{}",
        out(&output)
    );
    Ok(())
}

fn repo_with_hooks_default() -> Result<Scratch, Box<dyn Error>> {
    repo("\n[hooks]\npre-commit = [\"codebase:check\"]\ncommit-msg = [\"codebase:commit-msg\"]\n")
}

#[test]
fn an_entry_that_is_no_step_is_a_contract_error_for_hook_run() -> Test {
    let repo = repo("\n[hooks]\npre-commit = [\"codebase check --staged\"]\n")?;
    let output = codebase_in(&repo.0, &["hook", "run", "pre-commit"])?;
    assert_eq!(code(&output), Some(2), "{}", err(&output));
    assert!(err(&output).contains("CBK-0116"), "{}", err(&output));
    assert!(
        err(&output).contains("codebase check --staged"),
        "{}",
        err(&output)
    );
    Ok(())
}
