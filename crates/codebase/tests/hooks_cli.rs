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
fn make_repo(hooks: &str) -> Result<Scratch, Box<dyn Error>> {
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
    let repo = make_repo("")?;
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
    let repo = make_repo("")?;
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
    let repo = make_repo("")?;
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
    let repo = make_repo("")?;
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
    let only_check = make_repo("\n[hooks]\ncommit-msg = [\"codebase:check\"]\n")?;
    write(&only_check.0, "MSG", "added a thing\n")?;
    let output = codebase_in(&only_check.0, &["hook", "run", "commit-msg", "MSG"])?;
    assert_eq!(code(&output), Some(0), "{}", out(&output));
    // The same with the explicit default of each event.
    let defaults = repo_with_hooks_default()?;
    write(&defaults.0, "MSG", "added a thing\n")?;
    let output = codebase_in(&defaults.0, &["hook", "run", "commit-msg", "MSG"])?;
    assert_eq!(code(&output), Some(1), "{}", out(&output));
    // Two steps: the first failing step gives the exit code, both run.
    let both = make_repo("\n[hooks]\npre-commit = [\"codebase:check\", \"codebase:check\"]\n")?;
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
    make_repo(
        "\n[hooks]\npre-commit = [\"codebase:check\"]\ncommit-msg = [\"codebase:commit-msg\"]\n",
    )
}

#[test]
fn an_entry_that_is_no_step_is_a_contract_error_for_hook_run() -> Test {
    let repo = make_repo("\n[hooks]\npre-commit = [\"codebase check --staged\"]\n")?;
    let output = codebase_in(&repo.0, &["hook", "run", "pre-commit"])?;
    assert_eq!(code(&output), Some(2), "{}", err(&output));
    assert!(err(&output).contains("CBK-0539"), "{}", err(&output));
    assert!(
        err(&output).contains("codebase check --staged"),
        "{}",
        err(&output)
    );
    Ok(())
}

// ============================================================= J3: install and coexistence

const MARKER: &str = "# codebase-hook v1";

fn installed(dir: &Path, event: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(hooks_dir(dir)?.join(event))?.replace("\r\n", "\n"))
}

fn is_dispatcher(text: &str) -> bool {
    text.lines().take(4).any(|line| line == MARKER)
}

#[cfg(unix)]
fn is_executable(path: &Path) -> Result<bool, Box<dyn Error>> {
    use std::os::unix::fs::PermissionsExt;
    Ok(fs::metadata(path)?.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(_path: &Path) -> Result<bool, Box<dyn Error>> {
    Ok(true)
}

#[test]
fn install_writes_one_dispatcher_per_event_in_a_normal_repository() -> Test {
    let repo = make_repo("")?;
    let output = codebase_in(&repo.0, &["hooks", "install"])?;
    assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
    let dir = hooks_dir(&repo.0)?;
    assert!(dir.ends_with("hooks"), "{}", dir.display());
    for event in ["commit-msg", "pre-commit"] {
        let text = installed(&repo.0, event)?;
        assert!(text.starts_with("#!/bin/sh\n"), "{text}");
        assert!(is_dispatcher(&text), "{text}");
        assert!(
            text.contains(&format!("codebase {}", env!("CARGO_PKG_VERSION"))),
            "the version of Codebase that wrote it: {text}"
        );
        assert!(text.contains("hook run"), "{text}");
        assert!(text.contains(event), "{text}");
        assert!(text.contains("CODEBASE_HOME"), "{text}");
        assert!(text.contains("on_missing = warn"), "{text}");
        assert!(is_executable(&dir.join(event))?, "{event}");
    }
    // The steps it will run are printed, and no other hook is written.
    assert!(
        out(&output).contains("codebase:commit-msg"),
        "{}",
        out(&output)
    );
    assert!(out(&output).contains("codebase:check"), "{}", out(&output));
    assert!(!dir.join("pre-push").exists(), "pre-push is MIS-0095");
    Ok(())
}

#[test]
fn install_bakes_on_missing_into_the_dispatcher() -> Test {
    let repo = make_repo("\n[hooks]\non_missing = \"fail\"\n")?;
    let output = codebase_in(&repo.0, &["hooks", "install"])?;
    assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
    assert!(installed(&repo.0, "pre-commit")?.contains("on_missing = fail"));
    Ok(())
}

#[test]
fn install_in_a_linked_worktree_uses_the_shared_hooks_directory() -> Test {
    let repo = make_repo("")?;
    let other = Scratch::new("worktree")?;
    let tree = other.0.join("wt");
    git(
        &repo.0,
        &[
            "worktree",
            "add",
            "-q",
            &tree.to_string_lossy(),
            "-b",
            "other",
        ],
    )?;
    let output = codebase_in(&tree, &["hooks", "install"])?;
    assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
    // The files are where git of the main repository looks for them.
    let main = hooks_dir(&repo.0)?;
    assert!(is_dispatcher(&fs::read_to_string(main.join("pre-commit"))?));
    assert!(is_dispatcher(&fs::read_to_string(main.join("commit-msg"))?));
    // Seen from the worktree it is the same directory, and `status` agrees from both.
    let from_tree = codebase_in(&tree, &["hooks", "status"])?;
    let from_main = codebase_in(&repo.0, &["hooks", "status"])?;
    assert_eq!(code(&from_tree), Some(0), "{}", err(&from_tree));
    assert_eq!(out(&from_tree), out(&from_main));
    Ok(())
}

#[test]
fn install_follows_core_hooks_path_and_never_edits_it() -> Test {
    let repo = make_repo("")?;
    git(&repo.0, &["config", "core.hooksPath", ".githooks"])?;
    fs::create_dir_all(repo.0.join(".githooks"))?;
    let output = codebase_in(&repo.0, &["hooks", "install"])?;
    assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
    for event in ["commit-msg", "pre-commit"] {
        let text = fs::read_to_string(repo.0.join(".githooks").join(event))?;
        assert!(is_dispatcher(&text), "{event}");
    }
    assert!(!repo.0.join(".git/hooks/pre-commit").exists());
    assert_eq!(
        git(&repo.0, &["config", "--get", "core.hooksPath"])?.trim(),
        ".githooks"
    );
    // The directory is created when it does not exist yet.
    let fresh = make_repo("")?;
    git(&fresh.0, &["config", "core.hooksPath", "tools/hooks"])?;
    let output = codebase_in(&fresh.0, &["hooks", "install"])?;
    assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
    assert!(fresh.0.join("tools/hooks/commit-msg").is_file());
    Ok(())
}

#[test]
fn install_outside_a_repository_is_an_environment_problem() -> Test {
    let scratch = Scratch::new("no-repo")?;
    write(&scratch.0, "codebase.toml", &contract(""))?;
    let mut command = Command::new(env!("CARGO_BIN_EXE_codebase"));
    git_env(&mut command)
        .args(["hooks", "install"])
        .current_dir(&scratch.0)
        .env("GIT_CEILING_DIRECTORIES", &scratch.0);
    let output = command.output()?;
    assert_eq!(code(&output), Some(4), "{}{}", out(&output), err(&output));
    Ok(())
}

const PRE_COMMIT_HOOK: &str = "#!/usr/bin/env bash\n# File generated by pre-commit: https://pre-commit.com\n# ID: 138fd403232d2ddd5efb44317e38bf03\nINSTALL_PYTHON=/usr/bin/python3\nARGS=(hook-impl --config=.pre-commit-config.yaml --hook-type=pre-commit)\nexec \"$INSTALL_PYTHON\" -m pre_commit \"${ARGS[@]}\"\n";
const LEFTHOOK_HOOK: &str = "#!/bin/sh\n\nif [ \"$LEFTHOOK_VERBOSE\" = \"1\" -o \"$LEFTHOOK_VERBOSE\" = \"true\" ]; then\n  set -x\nfi\n\nif [ \"$LEFTHOOK\" = \"0\" ]; then\n  exit 0\nfi\n\ncall_lefthook()\n{\n  lefthook \"$@\"\n}\n\ncall_lefthook run \"pre-commit\" \"$@\"\n";
const HUSKY_HOOK: &str = "#!/usr/bin/env sh\n. \"$(dirname \"$0\")/h\"\n";
const HAND_MADE_HOOK: &str = "#!/bin/sh\necho my own hook\nexit 0\n";

fn put_hook(dir: &Path, event: &str, text: &str) -> Test {
    let hooks = hooks_dir(dir)?;
    fs::create_dir_all(&hooks)?;
    let path = hooks.join(event);
    fs::write(&path, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

#[test]
fn install_refuses_over_a_hook_that_is_not_codebases() -> Test {
    let repo = make_repo("")?;
    put_hook(&repo.0, "pre-commit", HAND_MADE_HOOK)?;
    let output = codebase_in(&repo.0, &["hooks", "install"])?;
    assert_eq!(code(&output), Some(1), "{}{}", out(&output), err(&output));
    let text = err(&output);
    assert!(text.contains("pre-commit"), "names the file: {text}");
    assert!(text.contains("hooks"), "{text}");
    assert!(text.contains("--mode chain"), "{text}");
    assert!(text.contains("--force"), "{text}");
    assert!(
        text.contains("remove") || text.contains("move"),
        "the third way out: {text}"
    );
    // Nothing was written or moved, the other event included.
    assert_eq!(installed(&repo.0, "pre-commit")?, HAND_MADE_HOOK);
    assert!(!hooks_dir(&repo.0)?.join("commit-msg").exists());
    let entries: Vec<String> = fs::read_dir(hooks_dir(&repo.0)?)?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains("codebase"))
        .collect();
    assert!(entries.is_empty(), "{entries:?}");
    Ok(())
}

#[test]
fn a_hook_of_another_tool_is_named_by_its_marker() -> Test {
    let cases: [(&str, &str, &str); 3] = [
        (
            "pre-commit",
            PRE_COMMIT_HOOK,
            "pre-commit (https://pre-commit.com)",
        ),
        ("pre-commit", LEFTHOOK_HOOK, "lefthook"),
        ("commit-msg", LEFTHOOK_HOOK, "lefthook"),
    ];
    for (event, hook, owner) in cases {
        let repo = make_repo("")?;
        put_hook(&repo.0, event, hook)?;
        let output = codebase_in(&repo.0, &["hooks", "install"])?;
        assert_eq!(code(&output), Some(1), "{owner}: {}", err(&output));
        assert!(err(&output).contains(owner), "{owner}: {}", err(&output));
        let status = codebase_in(&repo.0, &["hooks", "status", "--json"])?;
        let json: Value = serde_json::from_slice(&status.stdout)?;
        let found = json
            .get("hooks")
            .and_then(Value::as_array)
            .and_then(|hooks| {
                hooks
                    .iter()
                    .find(|h| h.get("event").and_then(Value::as_str) == Some(event))
            })
            .ok_or("no entry")?;
        let name = owner.split(' ').next().unwrap_or("");
        assert_eq!(
            found.get("owner").and_then(Value::as_str),
            Some(name),
            "{json}"
        );
    }
    Ok(())
}

#[test]
fn husky_is_recognised_by_core_hooks_path() -> Test {
    // Husky 9 points core.hooksPath at `.husky/_`, a directory of generated scripts.
    let repo = make_repo("")?;
    fs::create_dir_all(repo.0.join(".husky/_"))?;
    fs::write(repo.0.join(".husky/_/pre-commit"), HUSKY_HOOK)?;
    git(&repo.0, &["config", "core.hooksPath", ".husky/_"])?;
    let output = codebase_in(&repo.0, &["hooks", "install"])?;
    assert_eq!(code(&output), Some(1), "{}{}", out(&output), err(&output));
    assert!(err(&output).contains("husky"), "{}", err(&output));
    assert!(err(&output).contains(".husky/_"), "{}", err(&output));
    assert_eq!(
        fs::read_to_string(repo.0.join(".husky/_/pre-commit"))?,
        HUSKY_HOOK
    );
    assert!(!repo.0.join(".husky/_/commit-msg").exists());
    // Even where husky wrote no file for this event: its directory is regenerated.
    let empty = make_repo("")?;
    fs::create_dir_all(empty.0.join(".husky/_"))?;
    git(&empty.0, &["config", "core.hooksPath", ".husky/_"])?;
    let output = codebase_in(&empty.0, &["hooks", "install"])?;
    assert_eq!(code(&output), Some(1), "{}{}", out(&output), err(&output));
    assert!(err(&output).contains("husky"), "{}", err(&output));
    // Never edits core.hooksPath, with `--force` either.
    let forced = codebase_in(&empty.0, &["hooks", "install", "--force"])?;
    assert_eq!(code(&forced), Some(0), "{}{}", out(&forced), err(&forced));
    assert_eq!(
        git(&empty.0, &["config", "--get", "core.hooksPath"])?.trim(),
        ".husky/_"
    );
    Ok(())
}

#[test]
fn chain_moves_the_previous_hook_and_force_keeps_a_backup() -> Test {
    for (flag, kept) in [
        (vec!["--mode", "chain"], "pre-commit.codebase-previous"),
        (vec!["--force"], "pre-commit.codebase-backup"),
    ] {
        let repo = make_repo("")?;
        put_hook(&repo.0, "pre-commit", HAND_MADE_HOOK)?;
        let mut args = vec!["hooks", "install"];
        args.extend(&flag);
        let output = codebase_in(&repo.0, &args)?;
        assert_eq!(
            code(&output),
            Some(0),
            "{flag:?}: {}{}",
            out(&output),
            err(&output)
        );
        let dir = hooks_dir(&repo.0)?;
        assert_eq!(
            fs::read_to_string(dir.join(kept))?,
            HAND_MADE_HOOK,
            "{flag:?}"
        );
        assert!(
            is_dispatcher(&installed(&repo.0, "pre-commit")?),
            "{flag:?}"
        );
        assert!(
            is_dispatcher(&installed(&repo.0, "commit-msg")?),
            "{flag:?}"
        );
        assert!(is_executable(&dir.join(kept))?, "{flag:?}");
        // Uninstall puts it back, byte for byte, and leaves nothing of Codebase's.
        let output = codebase_in(&repo.0, &["hooks", "uninstall"])?;
        assert_eq!(
            code(&output),
            Some(0),
            "{flag:?}: {}{}",
            out(&output),
            err(&output)
        );
        assert_eq!(
            installed(&repo.0, "pre-commit")?,
            HAND_MADE_HOOK,
            "{flag:?}"
        );
        assert!(!dir.join("commit-msg").exists(), "{flag:?}");
        assert!(!dir.join(kept).exists(), "{flag:?}");
    }
    Ok(())
}

#[test]
fn chain_and_force_together_are_a_usage_error_and_so_is_an_unknown_mode() -> Test {
    let repo = make_repo("")?;
    for args in [
        vec!["hooks", "install", "--mode", "chain", "--force"],
        vec!["hooks", "install", "--mode", "overwrite"],
    ] {
        let output = codebase_in(&repo.0, &args)?;
        assert_eq!(code(&output), Some(2), "{args:?}: {}", err(&output));
    }
    assert!(!hooks_dir(&repo.0)?.join("pre-commit").exists());
    Ok(())
}

#[test]
fn uninstall_removes_only_what_carries_the_marker() -> Test {
    let repo = make_repo("")?;
    let dir = hooks_dir(&repo.0)?;
    // Nothing installed: a no-op that says so.
    let output = codebase_in(&repo.0, &["hooks", "uninstall"])?;
    assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
    // A dispatcher on one event, a foreign hook on the other.
    let installed_now = codebase_in(&repo.0, &["hooks", "install"])?;
    assert_eq!(code(&installed_now), Some(0));
    fs::remove_file(dir.join("commit-msg"))?;
    put_hook(&repo.0, "commit-msg", HAND_MADE_HOOK)?;
    let output = codebase_in(&repo.0, &["hooks", "uninstall"])?;
    assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
    assert!(!dir.join("pre-commit").exists());
    assert_eq!(installed(&repo.0, "commit-msg")?, HAND_MADE_HOOK);
    // A second uninstall changes nothing.
    let again = codebase_in(&repo.0, &["hooks", "uninstall"])?;
    assert_eq!(code(&again), Some(0));
    assert_eq!(installed(&repo.0, "commit-msg")?, HAND_MADE_HOOK);
    Ok(())
}

#[test]
fn uninstall_does_not_need_a_valid_contract() -> Test {
    let repo = make_repo("")?;
    let output = codebase_in(&repo.0, &["hooks", "install"])?;
    assert_eq!(code(&output), Some(0));
    fs::write(
        repo.0.join("codebase.toml"),
        "this is not a contract = = =\n",
    )?;
    let output = codebase_in(&repo.0, &["hooks", "uninstall"])?;
    assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
    assert!(!hooks_dir(&repo.0)?.join("pre-commit").exists());
    Ok(())
}

#[test]
fn install_twice_changes_nothing() -> Test {
    let repo = make_repo("")?;
    let first = codebase_in(&repo.0, &["hooks", "install"])?;
    assert_eq!(code(&first), Some(0));
    let dir = hooks_dir(&repo.0)?;
    let before: Vec<(String, std::time::SystemTime)> = ["commit-msg", "pre-commit"]
        .iter()
        .map(|name| {
            let text = fs::read_to_string(dir.join(name)).unwrap_or_default();
            let modified = fs::metadata(dir.join(name))
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (text, modified)
        })
        .collect();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let second = codebase_in(&repo.0, &["hooks", "install"])?;
    assert_eq!(code(&second), Some(0), "{}{}", out(&second), err(&second));
    assert!(out(&second).contains("already"), "{}", out(&second));
    let after: Vec<(String, std::time::SystemTime)> = ["commit-msg", "pre-commit"]
        .iter()
        .map(|name| {
            let text = fs::read_to_string(dir.join(name)).unwrap_or_default();
            let modified = fs::metadata(dir.join(name))
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (text, modified)
        })
        .collect();
    assert_eq!(before, after, "not rewritten");
    let names: Vec<String> = fs::read_dir(&dir)?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.ends_with(".sample"))
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    Ok(())
}

#[test]
fn status_says_who_owns_each_hook_its_version_and_whether_it_is_stale() -> Test {
    let repo = make_repo("")?;
    let none = codebase_in(&repo.0, &["hooks", "status"])?;
    assert_eq!(code(&none), Some(0), "{}", err(&none));
    for event in ["commit-msg", "pre-commit"] {
        assert!(out(&none).contains(event), "{}", out(&none));
    }
    assert!(out(&none).contains("not installed"), "{}", out(&none));

    codebase_in(&repo.0, &["hooks", "install"])?;
    put_hook(&repo.0, "commit-msg", HAND_MADE_HOOK)?;
    let json = codebase_in(&repo.0, &["hooks", "status", "--json"])?;
    assert_eq!(code(&json), Some(0), "{}", err(&json));
    let document: Value = serde_json::from_slice(&json.stdout)?;
    let hooks = document
        .get("hooks")
        .and_then(Value::as_array)
        .ok_or("hooks")?;
    assert_eq!(hooks.len(), 2, "{document}");
    let pre_commit = hooks
        .iter()
        .find(|h| h.get("event").and_then(Value::as_str) == Some("pre-commit"))
        .ok_or("pre-commit")?;
    assert_eq!(
        pre_commit.get("owner").and_then(Value::as_str),
        Some("codebase")
    );
    assert_eq!(pre_commit.get("version").and_then(Value::as_u64), Some(1));
    assert_eq!(
        pre_commit.get("codebase").and_then(Value::as_str),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(
        pre_commit.get("stale").and_then(Value::as_bool),
        Some(false)
    );
    let commit_msg = hooks
        .iter()
        .find(|h| h.get("event").and_then(Value::as_str) == Some("commit-msg"))
        .ok_or("commit-msg")?;
    assert_eq!(
        commit_msg.get("owner").and_then(Value::as_str),
        Some("other")
    );
    assert_eq!(
        commit_msg.get("stale").and_then(Value::as_bool),
        Some(false)
    );
    // The text form tells the same.
    let text = codebase_in(&repo.0, &["hooks", "status"])?;
    assert!(
        out(&text).contains("pre-commit: codebase"),
        "{}",
        out(&text)
    );
    assert!(out(&text).contains("current"), "{}", out(&text));
    Ok(())
}

#[test]
fn a_stale_dispatcher_is_reported_and_refreshed() -> Test {
    let repo = make_repo("")?;
    codebase_in(&repo.0, &["hooks", "install"])?;
    let dir = hooks_dir(&repo.0)?;
    let original = installed(&repo.0, "pre-commit")?;

    // Written by another version of Codebase.
    let old = original.replace(
        &format!("codebase {}", env!("CARGO_PKG_VERSION")),
        "codebase 0.0.0-old",
    );
    assert_ne!(old, original);
    fs::write(dir.join("pre-commit"), &old)?;
    let status = codebase_in(&repo.0, &["hooks", "status", "--json"])?;
    let document: Value = serde_json::from_slice(&status.stdout)?;
    let stale: Vec<bool> = document
        .get("hooks")
        .and_then(Value::as_array)
        .ok_or("hooks")?
        .iter()
        .map(|h| h.get("stale").and_then(Value::as_bool).unwrap_or(false))
        .collect();
    assert_eq!(stale.iter().filter(|s| **s).count(), 1, "{document}");
    let text = codebase_in(&repo.0, &["hooks", "status"])?;
    assert!(out(&text).contains("stale"), "{}", out(&text));

    // Install refreshes it, and only it.
    let output = codebase_in(&repo.0, &["hooks", "install"])?;
    assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
    assert_eq!(installed(&repo.0, "pre-commit")?, original);

    // A baked policy that differs from the contract is stale as well.
    let changed = contract("\n[hooks]\non_missing = \"fail\"\n");
    fs::write(repo.0.join("codebase.toml"), changed)?;
    let status = codebase_in(&repo.0, &["hooks", "status"])?;
    assert!(out(&status).contains("stale"), "{}", out(&status));
    codebase_in(&repo.0, &["hooks", "install"])?;
    assert!(installed(&repo.0, "pre-commit")?.contains("on_missing = fail"));
    let status = codebase_in(&repo.0, &["hooks", "status"])?;
    assert!(!out(&status).contains("stale"), "{}", out(&status));
    Ok(())
}

#[cfg(unix)]
mod running {
    use super::*;

    /// A shell hook that writes its arguments and a word in `LOG`, and exits with `exit`.
    fn previous_hook(exit: i32) -> String {
        format!("#!/bin/sh\necho \"previous: $*\" >> \"$LOG\"\nexit {exit}\n")
    }

    fn run_dispatcher(
        repo: &Path,
        event: &str,
        args: &[&str],
        log: &Path,
    ) -> Result<Output, Box<dyn Error>> {
        let bin = Path::new(env!("CARGO_BIN_EXE_codebase"))
            .parent()
            .ok_or("bin dir")?
            .to_path_buf();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH")?);
        let mut command = Command::new("sh");
        git_env(&mut command)
            .arg(hooks_dir(repo)?.join(event))
            .args(args)
            .current_dir(repo)
            .env("PATH", path)
            .env("LOG", log);
        Ok(command.output()?)
    }

    #[test]
    fn chain_runs_the_previous_hook_after_codebase_with_the_same_arguments() -> Test {
        let repo = make_repo("")?;
        let log = repo.0.join("hook.log");
        put_hook(&repo.0, "commit-msg", &previous_hook(0))?;
        let output = codebase_in(&repo.0, &["hooks", "install", "--mode", "chain"])?;
        assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
        write(&repo.0, "MSG", "feat: add a thing\n")?;
        let ran = run_dispatcher(&repo.0, "commit-msg", &["MSG"], &log)?;
        assert_eq!(code(&ran), Some(0), "{}{}", out(&ran), err(&ran));
        assert_eq!(fs::read_to_string(&log)?, "previous: MSG\n");

        // Codebase's step fails: the previous one still runs and the failure counts.
        write(&repo.0, "MSG", "added a thing\n")?;
        fs::remove_file(&log)?;
        let ran = run_dispatcher(&repo.0, "commit-msg", &["MSG"], &log)?;
        assert_eq!(code(&ran), Some(1), "{}{}", out(&ran), err(&ran));
        assert_eq!(fs::read_to_string(&log)?, "previous: MSG\n");
        Ok(())
    }

    #[test]
    fn a_failing_previous_hook_keeps_its_exit_code() -> Test {
        let repo = make_repo("")?;
        let log = repo.0.join("hook.log");
        put_hook(&repo.0, "commit-msg", &previous_hook(7))?;
        codebase_in(&repo.0, &["hooks", "install", "--mode", "chain"])?;
        write(&repo.0, "MSG", "feat: add a thing\n")?;
        let ran = run_dispatcher(&repo.0, "commit-msg", &["MSG"], &log)?;
        assert_eq!(code(&ran), Some(7), "{}{}", out(&ran), err(&ran));
        Ok(())
    }

    #[test]
    fn the_dispatcher_is_short_posix_sh() -> Test {
        let repo = make_repo("")?;
        codebase_in(&repo.0, &["hooks", "install"])?;
        for event in ["commit-msg", "pre-commit"] {
            let text = installed(&repo.0, event)?;
            assert!(text.lines().count() <= 40, "{text}");
            let syntax = Command::new("sh")
                .arg("-n")
                .arg(hooks_dir(&repo.0)?.join(event))
                .output()?;
            assert_eq!(code(&syntax), Some(0), "{}", err(&syntax));
        }
        Ok(())
    }
}
// ============================================================ J4: a real commit

#[cfg(unix)]
mod commit {
    use super::*;

    fn bin_dir() -> Result<PathBuf, Box<dyn Error>> {
        Ok(Path::new(env!("CARGO_BIN_EXE_codebase"))
            .parent()
            .ok_or("bin dir")?
            .to_path_buf())
    }

    /// `git commit` with `codebase` on the PATH (or without it).
    fn commit(dir: &Path, args: &[&str], with_codebase: bool) -> Result<Output, Box<dyn Error>> {
        let empty = Scratch::new("empty-path")?;
        let path = if with_codebase {
            format!("{}:{}", bin_dir()?.display(), std::env::var("PATH")?)
        } else {
            empty.0.to_string_lossy().into_owned()
        };
        // Git by its path: the PATH of the child may be empty.
        let git_path = std::env::var("PATH")?
            .split(':')
            .map(|d| Path::new(d).join("git"))
            .find(|p| p.is_file())
            .ok_or("git not found")?;
        let mut command = Command::new(git_path);
        git_env(&mut command)
            .args(["-c", "commit.gpgsign=false", "commit", "-q"])
            .args(args)
            .current_dir(dir)
            .env("PATH", path)
            .env_remove("CODEBASE_HOME");
        Ok(command.output()?)
    }

    fn installed_repo(hooks: &str) -> Result<Scratch, Box<dyn Error>> {
        let repo = make_repo(hooks)?;
        let output = codebase_in(&repo.0, &["hooks", "install"])?;
        assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
        Ok(repo)
    }

    #[test]
    fn a_conform_commit_goes_through() -> Test {
        let repo = installed_repo("")?;
        write(&repo.0, "apps/web/a.md", "# a\n")?;
        git(&repo.0, &["add", "apps/web/a.md"])?;
        let output = commit(&repo.0, &["-m", "docs: add a"], true)?;
        assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
        assert!(git(&repo.0, &["log", "--oneline"])?.contains("docs: add a"));
        Ok(())
    }

    #[test]
    fn a_staged_env_file_stops_the_commit_with_the_finding_on_standard_error() -> Test {
        let repo = installed_repo("")?;
        write(&repo.0, "apps/web/.env", "A=1\n")?;
        git(&repo.0, &["add", "apps/web/.env"])?;
        let output = commit(&repo.0, &["-m", "feat: add env"], true)?;
        assert_ne!(code(&output), Some(0), "{}{}", out(&output), err(&output));
        assert!(err(&output).contains("no-env-files"), "{}", err(&output));
        assert!(!git(&repo.0, &["log", "--oneline"])?.contains("add env"));
        Ok(())
    }

    #[test]
    fn a_bad_message_stops_the_commit_and_no_verify_skips_the_hooks() -> Test {
        let repo = installed_repo("")?;
        write(&repo.0, "apps/web/a.md", "# a\n")?;
        git(&repo.0, &["add", "apps/web/a.md"])?;
        let output = commit(&repo.0, &["-m", "added a thing"], true)?;
        assert_ne!(code(&output), Some(0), "{}{}", out(&output), err(&output));
        assert!(err(&output).contains("commit-msg"), "{}", err(&output));
        let output = commit(&repo.0, &["--no-verify", "-m", "added a thing"], true)?;
        assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
        assert!(git(&repo.0, &["log", "--oneline"])?.contains("added a thing"));
        Ok(())
    }

    #[test]
    fn without_codebase_the_hook_warns_and_passes_by_default() -> Test {
        let repo = installed_repo("")?;
        write(&repo.0, "apps/web/a.md", "# a\n")?;
        git(&repo.0, &["add", "apps/web/a.md"])?;
        // Not a Conventional Commit, and nobody to say so.
        let output = commit(&repo.0, &["-m", "added a thing"], false)?;
        assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
        let text = err(&output);
        assert!(text.contains("codebase"), "{text}");
        assert!(
            text.contains("not found") || text.contains("not on"),
            "{text}"
        );
        assert_eq!(
            text.lines().filter(|l| l.contains("codebase:")).count(),
            2,
            "one line per hook: {text}"
        );
        Ok(())
    }

    #[test]
    fn without_codebase_the_hook_fails_under_on_missing_fail() -> Test {
        let repo = installed_repo("\n[hooks]\non_missing = \"fail\"\n")?;
        write(&repo.0, "apps/web/a.md", "# a\n")?;
        git(&repo.0, &["add", "apps/web/a.md"])?;
        let output = commit(&repo.0, &["-m", "docs: add a"], false)?;
        assert_ne!(code(&output), Some(0), "{}{}", out(&output), err(&output));
        assert!(err(&output).contains("codebase"), "{}", err(&output));
        assert!(!git(&repo.0, &["log", "--oneline"])?.contains("add a"));
        Ok(())
    }

    #[test]
    fn codebase_home_is_the_second_place_to_look() -> Test {
        let repo = installed_repo("")?;
        let home = Scratch::new("home")?;
        fs::create_dir_all(home.0.join("bin"))?;
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_codebase"), home.0.join("bin/codebase"))?;
        write(&repo.0, "apps/web/a.md", "# a\n")?;
        git(&repo.0, &["add", "apps/web/a.md"])?;
        let empty = Scratch::new("empty-path")?;
        let git_path = std::env::var("PATH")?
            .split(':')
            .map(|d| Path::new(d).join("git"))
            .find(|p| p.is_file())
            .ok_or("git not found")?;
        let mut command = Command::new(git_path);
        git_env(&mut command)
            .args([
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "added a thing",
            ])
            .current_dir(&repo.0)
            .env("PATH", &empty.0)
            .env("CODEBASE_HOME", &home.0);
        let output = command.output()?;
        // Found there, so the bad message is refused.
        assert_ne!(code(&output), Some(0), "{}{}", out(&output), err(&output));
        assert!(err(&output).contains("commit-msg"), "{}", err(&output));
        Ok(())
    }
}

// ============================================ MIS-0094: steps that are tasks and workflows

#[cfg(unix)]
mod steps {
    use super::*;

    /// A repository of the projects `packages/a` and `packages/b`, with `tasks` and `hooks` in
    /// its contract, the files of `files` committed.
    struct Rig {
        repo: Scratch,
        log: PathBuf,
    }

    impl Rig {
        fn new(
            label: &str,
            tasks: &str,
            hooks: &str,
            files: &[(&str, &str)],
        ) -> Result<Self, Box<dyn Error>> {
            let repo = Scratch::new(label)?;
            let log = repo.0.join(".git/hook.log");
            git(&repo.0, &["init", "-q"])?;
            write(
                &repo.0,
                "package.json",
                "{\"name\":\"fx\",\"private\":true,\"workspaces\":[\"packages/*\"]}\n",
            )?;
            for project in ["a", "b"] {
                write(
                    &repo.0,
                    &format!("packages/{project}/package.json"),
                    &format!("{{\"name\":\"{project}\",\"version\":\"1.0.0\"}}\n"),
                )?;
            }
            let tasks = tasks.replace("LOG", &log.to_string_lossy());
            write(
                &repo.0,
                "codebase.toml",
                &format!("schema = 1\n\n{tasks}\n{hooks}"),
            )?;
            for (path, text) in files {
                write(&repo.0, path, text)?;
            }
            git(&repo.0, &["add", "-A"])?;
            git(&repo.0, &["commit", "-q", "-m", "chore: fixture"])?;
            Ok(Self { repo, log })
        }

        fn dir(&self) -> &Path {
            &self.repo.0
        }

        fn hook(&self, args: &[&str]) -> Result<Output, Box<dyn Error>> {
            let mut all = vec!["hook", "run"];
            all.extend_from_slice(args);
            all.push("pre-commit");
            codebase_in(self.dir(), &all)
        }

        fn logged(&self) -> String {
            fs::read_to_string(&self.log).unwrap_or_default()
        }

        fn scratch_left(&self) -> Result<usize, Box<dyn Error>> {
            let base = self.dir().join(".git/codebase-hook");
            Ok(match fs::read_dir(base) {
                Ok(entries) => entries.count(),
                Err(_) => 0,
            })
        }
    }

    /// A task `fmt` whose staged variant fails on a file that does not say `good`, and logs the
    /// number of files it was given.
    const CHECKING: &str = "[tasks.fmt]\nfor = \"*\"\nrun = \"echo whole\"\nstaged = { glob = \"**/*.txt\", run = \"sh -c 'echo \\\"n=$#\\\" >> LOG; for f in \\\"$@\\\"; do grep -q good -- \\\"$f\\\" || { echo \\\"bad $f\\\"; exit 1; }; done' sh {files}\" }\n";

    fn summary(output: &Output) -> String {
        out(output)
            .lines()
            .find(|line| line.contains(" task") && line.contains(" ok,"))
            .unwrap_or("")
            .to_owned()
    }

    #[test]
    fn a_task_step_and_a_workflow_step_run_through_the_runner_like_codebase_run() -> Test {
        let tasks = "[tasks.one]\nfor = \"*\"\nrun = \"sh -c 'echo one >> LOG'\"\n\n[tasks.two]\nfor = \"*\"\nrun = \"sh -c 'echo two >> LOG'\"\n\n[workflows.both]\nsteps = [\"one\", { id = \"two\", needs = [\"one\"] }]\n";
        let rig = Rig::new(
            "steps",
            tasks,
            "[hooks.pre-commit]\nsteps = [\"both\"]\n",
            &[("packages/a/x.txt", "x\n"), ("packages/b/x.txt", "x\n")],
        )?;
        write(rig.dir(), "packages/a/x.txt", "y\n")?;
        write(rig.dir(), "packages/b/x.txt", "y\n")?;
        git(rig.dir(), &["add", "-A"])?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(0), "{}{}", out(&hook), err(&hook));
        let lines = |log: String| log.lines().map(str::to_owned).collect::<Vec<_>>();
        let ran = lines(rig.logged());
        assert_eq!(ran.len(), 4, "{ran:?}");
        assert_eq!(ran.first().map(String::as_str), Some("one"), "{ran:?}");
        assert_eq!(ran.last().map(String::as_str), Some("two"), "{ran:?}");
        fs::remove_file(&rig.log)?;
        let run = codebase_in(rig.dir(), &["run", "both", "--no-cache"])?;
        assert_eq!(code(&run), Some(0), "{}{}", out(&run), err(&run));
        assert_eq!(lines(rig.logged()).len(), 4);
        assert_eq!(
            summary(&hook),
            summary(&run),
            "{}\n{}",
            out(&hook),
            out(&run)
        );
        assert!(!summary(&hook).is_empty(), "{}", out(&hook));
        Ok(())
    }

    #[test]
    fn a_failing_step_is_exit_1_and_a_bad_step_exit_2_as_for_codebase_run() -> Test {
        let tasks = "[tasks.bad]\nfor = \"*\"\nrun = \"sh -c 'exit 3'\"\n";
        let rig = Rig::new(
            "fail",
            tasks,
            "[hooks.pre-commit]\nsteps = [\"bad\"]\n",
            &[("packages/a/x.txt", "x\n"), ("packages/b/x.txt", "x\n")],
        )?;
        write(rig.dir(), "packages/a/x.txt", "y\n")?;
        write(rig.dir(), "packages/b/x.txt", "y\n")?;
        git(rig.dir(), &["add", "-A"])?;
        let hook = rig.hook(&["--no-cache"])?;
        let run = codebase_in(rig.dir(), &["run", "bad", "--no-cache"])?;
        assert_eq!(code(&hook), Some(1), "{}{}", out(&hook), err(&hook));
        assert_eq!(code(&run), Some(1));
        assert_eq!(summary(&hook), summary(&run));
        // A step that names nothing is a contract error.
        write(
            rig.dir(),
            "codebase.toml",
            &format!(
                "{}\n[hooks.pre-commit]\nsteps = [\"nope\"]\n",
                fs::read_to_string(rig.dir().join("codebase.toml"))?
                    .split("\n[hooks")
                    .next()
                    .unwrap_or("")
            ),
        )?;
        let hook = rig.hook(&[])?;
        assert_eq!(code(&hook), Some(2), "{}{}", out(&hook), err(&hook));
        assert!(err(&hook).contains("CBK-0539"), "{}", err(&hook));
        Ok(())
    }

    #[test]
    fn the_built_in_steps_and_the_list_form_are_unchanged_beside_a_task() -> Test {
        let tasks = "[tasks.one]\nfor = \"*\"\nrun = \"sh -c 'echo one >> LOG'\"\n";
        let rig = Rig::new(
            "builtin",
            tasks,
            "[hooks.pre-commit]\nsteps = [\"codebase:check\", \"one\"]\n",
            &[("packages/a/x.txt", "x\n")],
        )?;
        write(rig.dir(), "packages/a/x.txt", "y\n")?;
        git(rig.dir(), &["add", "-A"])?;
        let hook = rig.hook(&[])?;
        assert_eq!(code(&hook), Some(0), "{}{}", out(&hook), err(&hook));
        assert_eq!(rig.logged(), "one\n");
        // The first failing step decides the code; the task after it still runs.
        write(rig.dir(), "packages/a/.env", "A=1\n")?;
        let contract = fs::read_to_string(rig.dir().join("codebase.toml"))?;
        write(
            rig.dir(),
            "codebase.toml",
            &format!(
                "{contract}\n[kinds.app]\npaths = [\"packages/*\"]\n\n[[rule]]\nid = \"no-env\"\nfor = \"kind:app\"\nseverity = \"error\"\nmessage = \"no env\"\nfix = \"remove\"\nforbids = [\".env\"]\n"
            ),
        )?;
        git(rig.dir(), &["add", "-A"])?;
        let hook = rig.hook(&[])?;
        assert_eq!(code(&hook), Some(1), "{}{}", out(&hook), err(&hook));
        assert!(
            format!("{}{}", out(&hook), err(&hook)).contains("no-env"),
            "{}{}",
            out(&hook),
            err(&hook)
        );
        Ok(())
    }

    #[test]
    fn a_when_that_is_false_skips_the_step_and_knows_hook_and_staged() -> Test {
        let tasks = "[tasks.one]\nfor = \"*\"\nrun = \"sh -c 'echo one >> LOG'\"\n\n[tasks.two]\nfor = \"*\"\nrun = \"sh -c 'echo two >> LOG'\"\n\n[tasks.three]\nfor = \"*\"\nrun = \"sh -c 'echo three >> LOG'\"\n";
        let rig = Rig::new(
            "when",
            tasks,
            "[hooks.pre-commit]\nsteps = [\n  { id = \"one\", when = \"hook == 'commit-msg'\" },\n  { id = \"two\", when = \"hook == 'pre-commit' && staged.any('**/*.txt')\" },\n  { id = \"three\", when = \"staged.any('**/*.rs')\" },\n]\n",
            &[("packages/a/x.txt", "x\n")],
        )?;
        write(rig.dir(), "packages/a/x.txt", "y\n")?;
        git(rig.dir(), &["add", "-A"])?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(0), "{}{}", out(&hook), err(&hook));
        assert_eq!(rig.logged(), "two\n");
        Ok(())
    }

    #[test]
    fn a_partially_staged_file_is_checked_as_staged_and_a_path_with_a_space_is_one_argument() -> Test
    {
        let rig = Rig::new(
            "partial",
            CHECKING,
            "[hooks.pre-commit]\nsteps = [{ id = \"fmt\", scope = \"staged\" }]\n",
            &[
                ("packages/a/a.txt", "good\n"),
                ("packages/a/b c.txt", "good\n"),
                ("packages/a/-d.txt", "good\n"),
            ],
        )?;
        // Staged: good. Working tree: bad (an unstaged hunk).
        write(rig.dir(), "packages/a/a.txt", "good\nmore\n")?;
        write(rig.dir(), "packages/a/b c.txt", "good\nmore\n")?;
        write(rig.dir(), "packages/a/-d.txt", "good\nmore\n")?;
        git(rig.dir(), &["add", "-A"])?;
        write(rig.dir(), "packages/a/a.txt", "bad\n")?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(0), "{}{}", out(&hook), err(&hook));
        assert_eq!(
            rig.logged(),
            "n=3\n",
            "one run, three files, one argument each"
        );
        // Staged: bad.
        git(rig.dir(), &["add", "packages/a/a.txt"])?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(1), "{}{}", out(&hook), err(&hook));
        assert!(out(&hook).contains("bad a.txt") || err(&hook).contains("bad a.txt"));
        Ok(())
    }

    #[test]
    fn a_task_without_a_variant_runs_whole_and_the_hook_says_so_once() -> Test {
        let tasks = "[tasks.whole]\nfor = \"*\"\nrun = \"sh -c 'echo whole >> LOG'\"\n";
        let rig = Rig::new(
            "novariant",
            tasks,
            "[hooks.pre-commit]\nsteps = [{ id = \"whole\", scope = \"staged\" }]\n",
            &[("packages/a/a.txt", "x\n"), ("packages/b/b.txt", "x\n")],
        )?;
        write(rig.dir(), "packages/a/a.txt", "y\n")?;
        write(rig.dir(), "packages/b/b.txt", "y\n")?;
        git(rig.dir(), &["add", "-A"])?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(0), "{}{}", out(&hook), err(&hook));
        assert_eq!(
            rig.logged(),
            "whole\nwhole\n",
            "once for each project with a staged file"
        );
        let said = out(&hook).matches("has no `staged` variant").count();
        assert_eq!(said, 1, "{}", out(&hook));
        Ok(())
    }

    #[test]
    fn a_project_without_a_matching_staged_file_is_not_run() -> Test {
        let rig = Rig::new(
            "match",
            CHECKING,
            "[hooks.pre-commit]\nsteps = [{ id = \"fmt\", scope = \"staged\" }]\n",
            &[("packages/a/a.txt", "good\n"), ("packages/b/b.md", "x\n")],
        )?;
        write(rig.dir(), "packages/b/b.md", "y\n")?;
        git(rig.dir(), &["add", "-A"])?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(0), "{}{}", out(&hook), err(&hook));
        assert_eq!(rig.logged(), "", "nothing matches, nothing runs");
        Ok(())
    }

    #[test]
    fn paths_over_32_kib_run_in_chunks() -> Test {
        let rig = Rig::new(
            "chunks",
            CHECKING,
            "[hooks.pre-commit]\nsteps = [{ id = \"fmt\", scope = \"staged\" }]\n",
            &[("packages/a/seed.txt", "good\n")],
        )?;
        for n in 0..300 {
            write(
                rig.dir(),
                &format!("packages/a/{}-{n:03}.txt", "f".repeat(150)),
                "good\n",
            )?;
        }
        git(rig.dir(), &["add", "-A"])?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(0), "{}{}", out(&hook), err(&hook));
        let counts: Vec<usize> = rig
            .logged()
            .lines()
            .filter_map(|line| line.strip_prefix("n=")?.parse().ok())
            .collect();
        assert!(counts.len() >= 2, "{counts:?}");
        assert_eq!(counts.iter().sum::<usize>(), 300, "{counts:?}");
        assert!(
            counts.iter().all(|n| n * 157 <= 32 * 1024 + 157),
            "{counts:?}"
        );
        Ok(())
    }

    #[test]
    fn the_snapshot_is_gone_after_success_and_after_failure() -> Test {
        let rig = Rig::new(
            "gone",
            CHECKING,
            "[hooks.pre-commit]\nsteps = [{ id = \"fmt\", scope = \"staged\" }]\n",
            &[("packages/a/a.txt", "good\n")],
        )?;
        write(rig.dir(), "packages/a/a.txt", "good\nmore\n")?;
        git(rig.dir(), &["add", "-A"])?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(0), "{}{}", out(&hook), err(&hook));
        assert_eq!(rig.scratch_left()?, 0);
        write(rig.dir(), "packages/a/a.txt", "bad\n")?;
        git(rig.dir(), &["add", "-A"])?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(1), "{}{}", out(&hook), err(&hook));
        assert_eq!(rig.scratch_left()?, 0);
        Ok(())
    }

    #[test]
    fn a_killed_hook_leaves_no_snapshot_behind() -> Test {
        let tasks = "[tasks.slow]\nfor = \"*\"\nrun = \"x\"\nstaged = { glob = \"**/*.txt\", run = \"sh -c 'echo started >> LOG; sleep 30' sh {files}\" }\n";
        let rig = Rig::new(
            "killed",
            tasks,
            "[hooks.pre-commit]\nsteps = [{ id = \"slow\", scope = \"staged\" }]\n",
            &[("packages/a/a.txt", "x\n")],
        )?;
        write(rig.dir(), "packages/a/a.txt", "y\n")?;
        git(rig.dir(), &["add", "-A"])?;
        let mut command = Command::new(env!("CARGO_BIN_EXE_codebase"));
        git_env(&mut command)
            .args(["hook", "run", "--no-cache", "pre-commit"])
            .current_dir(rig.dir())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let mut child = command.spawn()?;
        let start = std::time::Instant::now();
        while !rig.logged().contains("started") {
            assert!(start.elapsed().as_secs() < 30, "the task never started");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(
            rig.scratch_left()?,
            1,
            "the snapshot is there while the hook runs"
        );
        Command::new("kill")
            .args(["-TERM", &child.id().to_string()])
            .status()?;
        child.wait()?;
        // The hook removed it on the signal, or the next run removes what a dead one left.
        if rig.scratch_left()? != 0 {
            let next = rig.hook(&["--no-cache"])?;
            let _ = next;
            let leftover = rig.scratch_left()?;
            assert_eq!(
                leftover, 0,
                "a run that was killed leaves nothing after the next run"
            );
        }
        Ok(())
    }

    #[test]
    fn a_staged_run_is_a_hit_the_second_time_and_the_key_follows_the_staged_content() -> Test {
        let rig = Rig::new(
            "hit",
            CHECKING,
            "[hooks.pre-commit]\nsteps = [{ id = \"fmt\", scope = \"staged\" }]\n",
            &[
                ("packages/a/a.txt", "good\n"),
                ("packages/a/c.txt", "good\n"),
                ("packages/a/other.txt", "good\n"),
            ],
        )?;
        write(rig.dir(), "packages/a/a.txt", "good\n1\n")?;
        git(rig.dir(), &["add", "-A"])?;
        let first = rig.hook(&[])?;
        assert_eq!(code(&first), Some(0), "{}{}", out(&first), err(&first));
        assert_eq!(rig.logged(), "n=1\n");
        let second = rig.hook(&[])?;
        assert_eq!(code(&second), Some(0), "{}{}", out(&second), err(&second));
        assert_eq!(rig.logged(), "n=1\n", "a hit does not run the task again");
        assert!(out(&second).contains("cached"), "{}", out(&second));
        // An unstaged change to a file that is not staged: still a hit.
        write(rig.dir(), "packages/a/other.txt", "good\nedited\n")?;
        let third = rig.hook(&[])?;
        assert_eq!(code(&third), Some(0));
        assert_eq!(
            rig.logged(),
            "n=1\n",
            "an unrelated unstaged file is not in the key"
        );
        // Another staged file: a different key.
        write(rig.dir(), "packages/a/c.txt", "good\n2\n")?;
        git(rig.dir(), &["add", "packages/a/c.txt"])?;
        let fourth = rig.hook(&[])?;
        assert_eq!(code(&fourth), Some(0));
        assert_eq!(rig.logged(), "n=1\nn=2\n");
        Ok(())
    }

    #[test]
    fn a_whole_project_step_says_when_the_working_tree_differs_and_strict_index_ignores_it() -> Test
    {
        let tasks = "[tasks.whole]\nfor = \"*\"\nrun = \"sh -c 'cat a.txt >> LOG'\"\n";
        let rig = Rig::new(
            "unstaged",
            tasks,
            "[hooks.pre-commit]\nsteps = [\"whole\"]\n",
            &[("packages/a/a.txt", "one\n")],
        )?;
        write(rig.dir(), "packages/a/a.txt", "staged\n")?;
        git(rig.dir(), &["add", "-A"])?;
        write(rig.dir(), "packages/a/a.txt", "worktree\n")?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(0), "{}{}", out(&hook), err(&hook));
        assert!(
            out(&hook).contains("whole saw 1 unstaged change(s); the commit may differ"),
            "{}",
            out(&hook)
        );
        assert_eq!(
            rig.logged(),
            "worktree\n",
            "a whole-project step runs on the working tree"
        );
        // strict_index: the whole project is the index.
        fs::remove_file(&rig.log)?;
        let contract = fs::read_to_string(rig.dir().join("codebase.toml"))?;
        write(
            rig.dir(),
            "codebase.toml",
            &contract.replace(
                "[hooks.pre-commit]\n",
                "[hooks.pre-commit]\nstrict_index = true\n",
            ),
        )?;
        git(rig.dir(), &["add", "codebase.toml"])?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(0), "{}{}", out(&hook), err(&hook));
        assert_eq!(
            rig.logged(),
            "staged\n",
            "strict_index runs on a snapshot of the index"
        );
        assert!(!out(&hook).contains("unstaged change"), "{}", out(&hook));
        assert_eq!(rig.scratch_left()?, 0);
        Ok(())
    }

    // ------------------------------------------------------------------ fix = "restage"

    const FIXING: &str = "[tasks.fix]\nfor = \"*\"\nrun = \"echo whole\"\nstaged = { glob = \"**/*.txt\", run = \"sh -c 'for f in \\\"$@\\\"; do sed -i s/foo/bar/ \\\"$f\\\"; done' sh {files}\" }\n";
    const RESTAGE: &str =
        "[hooks.pre-commit]\nsteps = [{ id = \"fix\", scope = \"staged\", fix = \"restage\" }]\n";

    #[test]
    fn a_fix_of_a_file_with_no_unstaged_hunk_is_restaged_and_the_commit_holds_it() -> Test {
        let rig = Rig::new("restage", FIXING, RESTAGE, &[("packages/a/a.txt", "one\n")])?;
        write(rig.dir(), "packages/a/a.txt", "foo\n")?;
        git(rig.dir(), &["add", "-A"])?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(0), "{}{}", out(&hook), err(&hook));
        assert_eq!(git(rig.dir(), &["show", ":packages/a/a.txt"])?, "bar\n");
        assert_eq!(
            fs::read_to_string(rig.dir().join("packages/a/a.txt"))?,
            "bar\n"
        );
        assert!(
            out(&hook).contains("restaged packages/a/a.txt"),
            "{}",
            out(&hook)
        );
        Ok(())
    }

    #[test]
    fn a_fix_of_a_file_with_an_unstaged_hunk_fails_with_the_diff_and_writes_nothing() -> Test {
        let rig = Rig::new(
            "conflict",
            FIXING,
            RESTAGE,
            &[("packages/a/a.txt", "one\n"), ("packages/a/b.txt", "one\n")],
        )?;
        write(rig.dir(), "packages/a/a.txt", "foo\nx\n")?;
        write(rig.dir(), "packages/a/b.txt", "foo\n")?;
        git(rig.dir(), &["add", "-A"])?;
        write(rig.dir(), "packages/a/a.txt", "foo\nx\ny\n")?;
        let before = fs::read(rig.dir().join("packages/a/a.txt"))?;
        let before_b = fs::read(rig.dir().join("packages/a/b.txt"))?;
        let staged_before = git(rig.dir(), &["diff", "--cached"])?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(1), "{}{}", out(&hook), err(&hook));
        let text = format!("{}{}", out(&hook), err(&hook));
        assert!(
            text.contains("-foo") && text.contains("+bar"),
            "the diff: {text}"
        );
        assert!(text.contains("sed -i"), "the exact command: {text}");
        assert_eq!(fs::read(rig.dir().join("packages/a/a.txt"))?, before);
        assert_eq!(
            fs::read(rig.dir().join("packages/a/b.txt"))?,
            before_b,
            "nothing is written"
        );
        assert_eq!(git(rig.dir(), &["diff", "--cached"])?, staged_before);
        Ok(())
    }

    #[test]
    fn a_fixer_that_deletes_a_file_fails() -> Test {
        let tasks = "[tasks.fix]\nfor = \"*\"\nrun = \"x\"\nstaged = { glob = \"**/*.txt\", run = \"rm {files}\" }\n";
        let rig = Rig::new("delete", tasks, RESTAGE, &[("packages/a/a.txt", "one\n")])?;
        write(rig.dir(), "packages/a/a.txt", "foo\n")?;
        git(rig.dir(), &["add", "-A"])?;
        let hook = rig.hook(&["--no-cache"])?;
        assert_eq!(code(&hook), Some(1), "{}{}", out(&hook), err(&hook));
        assert!(format!("{}{}", out(&hook), err(&hook)).contains("deleted or renamed"));
        assert_eq!(
            fs::read_to_string(rig.dir().join("packages/a/a.txt"))?,
            "foo\n"
        );
        Ok(())
    }

    #[test]
    fn a_real_commit_holds_the_restaged_fix() -> Test {
        let rig = Rig::new("realfix", FIXING, RESTAGE, &[("packages/a/a.txt", "one\n")])?;
        let output = codebase_in(rig.dir(), &["hooks", "install"])?;
        assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
        write(rig.dir(), "packages/a/a.txt", "foo\n")?;
        git(rig.dir(), &["add", "-A"])?;
        let bin = Path::new(env!("CARGO_BIN_EXE_codebase"))
            .parent()
            .ok_or("bin")?;
        let mut command = Command::new("git");
        git_env(&mut command)
            .args([
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "fix: foo",
            ])
            .current_dir(rig.dir())
            .env(
                "PATH",
                format!("{}:{}", bin.display(), std::env::var("PATH")?),
            );
        let output = command.output()?;
        assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
        assert_eq!(git(rig.dir(), &["show", "HEAD:packages/a/a.txt"])?, "bar\n");
        Ok(())
    }

    // --------------------------------------------------------------------- NB-0126 N9

    fn put_plain_hook(dir: &Path, event: &str, text: &str, mode: u32) -> Test {
        use std::os::unix::fs::PermissionsExt;
        let hooks = hooks_dir(dir)?;
        fs::create_dir_all(&hooks)?;
        let path = hooks.join(event);
        fs::write(&path, text)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(mode))?;
        Ok(())
    }

    #[test]
    fn chain_over_a_hook_that_is_not_executable_is_refused_and_nothing_moves() -> Test {
        let repo = make_repo("")?;
        put_plain_hook(&repo.0, "pre-commit", HAND_MADE_HOOK, 0o644)?;
        let output = codebase_in(&repo.0, &["hooks", "install", "--mode", "chain"])?;
        assert_eq!(code(&output), Some(1), "{}{}", out(&output), err(&output));
        let text = err(&output);
        assert!(
            text.contains("pre-commit") && text.contains("chmod +x"),
            "{text}"
        );
        let dir = hooks_dir(&repo.0)?;
        assert_eq!(fs::read_to_string(dir.join("pre-commit"))?, HAND_MADE_HOOK);
        assert!(!dir.join("pre-commit.codebase-previous").exists());
        assert!(!dir.join("commit-msg").exists(), "nothing is written");
        Ok(())
    }

    #[test]
    fn a_previous_hook_that_is_not_executable_is_not_run_by_a_real_commit() -> Test {
        let repo = make_repo("")?;
        let output = codebase_in(&repo.0, &["hooks", "install"])?;
        assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
        let log = repo.0.join(".git/previous.log");
        put_plain_hook(
            &repo.0,
            "pre-commit.codebase-previous",
            &format!("#!/bin/sh\necho ran >> {}\nexit 1\n", log.display()),
            0o644,
        )?;
        write(&repo.0, "apps/web/a.md", "# a\n")?;
        git(&repo.0, &["add", "apps/web/a.md"])?;
        let bin = Path::new(env!("CARGO_BIN_EXE_codebase"))
            .parent()
            .ok_or("bin")?;
        let mut command = Command::new("git");
        git_env(&mut command)
            .args([
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "docs: add a",
            ])
            .current_dir(&repo.0)
            .env(
                "PATH",
                format!("{}:{}", bin.display(), std::env::var("PATH")?),
            );
        let output = command.output()?;
        assert_eq!(code(&output), Some(0), "{}{}", out(&output), err(&output));
        assert!(
            !log.exists(),
            "git would not run it, so the dispatcher does not"
        );
        Ok(())
    }
}
