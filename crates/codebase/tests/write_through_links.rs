//! MIS-0046: `codebase new --into-existing`, `codebase add` and `codebase update` never create
//! or write a file through a symbolic link, below a component that is a link or not a
//! directory, or outside the repository. The owner's link is kept as it is, the file is skipped,
//! and one line names the path; the other files are written.
//!
//! The four cases of the MIS-0044 review (attacks B to E) use the real layers of this
//! repository (`shapes/simple.toml`, whose `base` seeds `docs/assets/logo.svg`); the others use
//! the fixture layers of `tests/fixtures/layers/` and, for `update`, the git policy of
//! `tests/fixtures/update/cli/`. Every case has an `outside` directory next to the target that
//! must stay exactly as it was.

#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod support;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use support::{Scratch, Test, code, codebase, err, out, policy_source, repo_root, tree};

const TODAY: &str = "2026-11-23";

/// The real layers of this repository, as a `path:` policy.
fn real_policy() -> String {
    format!("path:{}", repo_root().to_string_lossy())
}

/// `codebase new demo --shape simple --policy <policy> --defaults --into-existing [extra]` in
/// `parent`, killed after 60 seconds: a command that blocks on a FIFO fails the test instead of
/// holding it forever.
fn new_into_existing(
    parent: &Path,
    policy: &str,
    extra: &[&str],
) -> Result<Output, Box<dyn Error>> {
    let mut args = vec![
        "new",
        "demo",
        "--shape",
        "simple",
        "--policy",
        policy,
        "--defaults",
        "--today",
        TODAY,
        "--into-existing",
    ];
    args.extend_from_slice(extra);
    with_deadline(parent, &args)
}

fn with_deadline(dir: &Path, args: &[&str]) -> Result<Output, Box<dyn Error>> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let start = Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            return Ok(child.wait_with_output()?);
        }
        if start.elapsed() > Duration::from_secs(60) {
            child.kill().ok();
            let output = child.wait_with_output()?;
            return Err(format!(
                "`codebase {}` did not finish in 60 s (blocked on a FIFO?); stderr: {}",
                args.join(" "),
                err(&output)
            )
            .into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A scratch directory with `demo/` (the target, created) and `outside/` (created, empty).
fn layout(name: &str) -> Result<(Scratch, PathBuf, PathBuf), Box<dyn Error>> {
    let scratch = Scratch::new(name)?;
    let target = scratch.0.join("demo");
    let outside = scratch.0.join("outside");
    fs::create_dir_all(&target)?;
    fs::create_dir_all(&outside)?;
    Ok((scratch, target, outside))
}

/// The lines of `text` whose first word is `word` and second word is `path`.
fn lines_naming(text: &str, word: &str, path: &str) -> usize {
    text.lines()
        .filter(|line| {
            let mut words = line.split_whitespace();
            words.next() == Some(word) && words.next() == Some(path)
        })
        .count()
}

/// One line per skipped path, naming it.
fn assert_skipped_once(output: &Output, path: &str) {
    let stderr = err(output);
    assert_eq!(
        lines_naming(&stderr, "skipped", path),
        1,
        "one `skipped {path}` line:\nstdout: {}\nstderr: {stderr}",
        out(output)
    );
}

/// The socle files the real `base` and `ts` layers create, outside `docs/`.
fn assert_socle_created(target: &Path) {
    for created in [
        "codebase.toml",
        "codebase.lock",
        ".codebase/answers.toml",
        "SECURITY.md",
        "CONTRIBUTING.md",
        "LICENSE",
        "AGENTS.md",
    ] {
        assert!(
            fs::symlink_metadata(target.join(created)).is_ok_and(|meta| meta.is_file()),
            "{created} is created"
        );
    }
}

#[cfg(unix)]
fn link(original: &str, at: &Path) -> Test {
    if let Some(parent) = at.parent() {
        fs::create_dir_all(parent)?;
    }
    std::os::unix::fs::symlink(original, at)?;
    Ok(())
}

#[cfg(unix)]
fn fifo(at: &Path) -> Test {
    if let Some(parent) = at.parent() {
        fs::create_dir_all(parent)?;
    }
    let status = Command::new("mkfifo").arg(at).status()?;
    assert!(status.success(), "mkfifo {}", at.display());
    Ok(())
}

#[cfg(unix)]
fn assert_link(at: &Path, original: &str) -> Test {
    assert!(
        fs::symlink_metadata(at)?.file_type().is_symlink(),
        "{} is still a link",
        at.display()
    );
    assert_eq!(
        fs::read_link(at)?,
        PathBuf::from(original),
        "the link is unchanged"
    );
    Ok(())
}

/// Attack B: `README.md` a dangling link to a file outside. Kept, never written through.
#[cfg(unix)]
#[test]
fn a_dangling_readme_link_is_kept_and_nothing_is_written_outside() -> Test {
    let (scratch, target, outside) = layout("links-readme")?;
    link("../outside/NEW-README.md", &target.join("README.md"))?;

    let output = new_into_existing(&scratch.0, &real_policy(), &[])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(tree(&outside)?.is_empty(), "nothing is written outside");
    assert_link(&target.join("README.md"), "../outside/NEW-README.md")?;
    assert_skipped_once(&output, "README.md");
    assert_socle_created(&target);
    assert!(target.join("docs/assets/logo.svg").is_file());
    Ok(())
}

/// Attack C: `docs/assets` a link to a directory outside. `logo.svg` is not written there.
#[cfg(unix)]
#[test]
fn a_linked_assets_directory_is_not_written_through() -> Test {
    let (scratch, target, outside) = layout("links-assets")?;
    fs::create_dir_all(target.join("docs"))?;
    link("../../outside", &target.join("docs/assets"))?;

    let output = new_into_existing(&scratch.0, &real_policy(), &[])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(tree(&outside)?.is_empty(), "nothing is written outside");
    assert_link(&target.join("docs/assets"), "../../outside")?;
    assert_skipped_once(&output, "docs/assets/logo.svg");
    assert_socle_created(&target);
    assert!(target.join("README.md").is_file());
    Ok(())
}

/// Attack D: `docs` a link to a directory outside. `assets/logo.svg` is not created there.
#[cfg(unix)]
#[test]
fn a_linked_docs_directory_is_not_written_through() -> Test {
    let (scratch, target, outside) = layout("links-docs")?;
    link("../outside", &target.join("docs"))?;

    let output = new_into_existing(&scratch.0, &real_policy(), &[])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(
        fs::read_dir(&outside)?.next().is_none(),
        "nothing is created outside, not even a directory"
    );
    assert_link(&target.join("docs"), "../outside")?;
    assert_skipped_once(&output, "docs/assets/logo.svg");
    assert_socle_created(&target);
    Ok(())
}

/// Attack E: `docs/assets/logo.svg` a dangling link to a file outside. Kept, not written.
#[cfg(unix)]
#[test]
fn a_dangling_logo_link_is_kept_and_nothing_is_written_outside() -> Test {
    let (scratch, target, outside) = layout("links-logo")?;
    link(
        "../../../outside/pwn.svg",
        &target.join("docs/assets/logo.svg"),
    )?;

    let output = new_into_existing(&scratch.0, &real_policy(), &[])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(tree(&outside)?.is_empty(), "nothing is written outside");
    assert_link(
        &target.join("docs/assets/logo.svg"),
        "../../../outside/pwn.svg",
    )?;
    assert_skipped_once(&output, "docs/assets/logo.svg");
    assert_socle_created(&target);
    Ok(())
}

/// A link two levels above the file: `.github` links to a directory outside, the layers write
/// `.github/workflows/check.yml` and `.github/CODEOWNERS`.
#[cfg(unix)]
#[test]
fn a_linked_parent_two_levels_up_is_not_written_through() -> Test {
    let (scratch, target, outside) = layout("links-deep")?;
    link("../outside", &target.join(".github"))?;

    let output = new_into_existing(&scratch.0, &policy_source(), &[])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(
        fs::read_dir(&outside)?.next().is_none(),
        "nothing is created outside, not even `workflows/`"
    );
    assert_link(&target.join(".github"), "../outside")?;
    assert_skipped_once(&output, ".github/workflows/check.yml");
    assert_skipped_once(&output, ".github/CODEOWNERS");
    assert!(target.join("docs/ARCHITECTURE.md").is_file());
    assert!(target.join("codebase.lock").is_file());
    Ok(())
}

/// A merged file (`.gitignore`, whose blocks the layers add) that is a link to a file outside
/// is kept: a region merge reads and writes only a regular file.
#[cfg(unix)]
#[test]
fn a_linked_merged_file_is_kept_and_its_target_is_not_merged() -> Test {
    let (scratch, target, outside) = layout("links-regions")?;
    fs::write(outside.join("ignore"), "build/\n")?;
    link("../outside/ignore", &target.join(".gitignore"))?;

    let output = new_into_existing(&scratch.0, &policy_source(), &[])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(
        fs::read_to_string(outside.join("ignore"))?,
        "build/\n",
        "the file the link points to is not merged"
    );
    assert_link(&target.join(".gitignore"), "../outside/ignore")?;
    assert_eq!(
        lines_naming(&err(&output), "kept", ".gitignore"),
        1,
        "stderr: {}",
        err(&output)
    );
    Ok(())
}

/// A FIFO where a merged file goes: never opened (the old code blocked on it for ever).
#[cfg(unix)]
#[test]
fn a_fifo_in_the_way_is_skipped_not_read() -> Test {
    let (scratch, target, _outside) = layout("links-fifo")?;
    fifo(&target.join(".gitignore"))?;

    let output = new_into_existing(&scratch.0, &policy_source(), &[])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(
        !fs::symlink_metadata(target.join(".gitignore"))?.is_file(),
        "the FIFO is left as it is"
    );
    assert_skipped_once(&output, ".gitignore");
    assert!(target.join("README.md").is_file());
    Ok(())
}

/// A FIFO where a directory goes: the files below it are skipped, the others written.
#[cfg(unix)]
#[test]
fn a_fifo_as_a_parent_is_skipped_and_the_rest_is_written() -> Test {
    let (scratch, target, _outside) = layout("links-fifo-parent")?;
    fifo(&target.join("docs"))?;

    let output = new_into_existing(&scratch.0, &policy_source(), &[])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_skipped_once(&output, "docs/ARCHITECTURE.md");
    assert!(target.join("README.md").is_file());
    assert!(target.join("codebase.lock").is_file());
    Ok(())
}

/// `.codebase` a link to a directory outside: the answers file cannot be written, so nothing is
/// written at all and the command says why.
#[cfg(unix)]
#[test]
fn a_linked_answers_directory_stops_new_before_any_write() -> Test {
    let (scratch, target, outside) = layout("links-answers")?;
    link("../outside", &target.join(".codebase"))?;

    let output = new_into_existing(&scratch.0, &policy_source(), &[])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    assert!(
        fs::read_dir(&outside)?.next().is_none(),
        "nothing is written outside"
    );
    assert!(
        err(&output).contains(".codebase"),
        "the link is named: {}",
        err(&output)
    );
    assert!(
        fs::symlink_metadata(target.join("codebase.lock")).is_err(),
        "nothing is written in the target either"
    );
    Ok(())
}

/// A dangling `codebase.lock` link: the directory has a lock entry already, refused as a lock.
#[cfg(unix)]
#[test]
fn a_dangling_lock_link_is_refused_as_an_existing_lock() -> Test {
    let (scratch, target, outside) = layout("links-lock")?;
    link("../outside/codebase.lock", &target.join("codebase.lock"))?;

    let output = new_into_existing(&scratch.0, &policy_source(), &[])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    assert!(fs::read_dir(&outside)?.next().is_none());
    assert_link(&target.join("codebase.lock"), "../outside/codebase.lock")?;
    assert!(err(&output).contains("codebase.lock"), "{}", err(&output));
    Ok(())
}

/// A Windows junction is a link for this purpose: `docs` a junction to a directory outside.
#[cfg(windows)]
#[test]
fn a_docs_junction_is_not_written_through() -> Test {
    let (scratch, target, outside) = layout("links-junction")?;
    let status = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(target.join("docs"))
        .arg(&outside)
        .stdout(Stdio::null())
        .status()?;
    if !status.success() {
        // The system does not allow junctions here: nothing to check.
        return Ok(());
    }
    let output = new_into_existing(&scratch.0, &policy_source(), &[])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(
        fs::read_dir(&outside)?.next().is_none(),
        "nothing is written outside"
    );
    assert_skipped_once(&output, "docs/ARCHITECTURE.md");
    Ok(())
}

/// A repository made by `new` from the fixture layers with the `rust` layer, for `add crate`.
fn rust_repository(name: &str) -> Result<(Scratch, PathBuf, PathBuf), Box<dyn Error>> {
    let scratch = Scratch::new(name)?;
    let outside = scratch.0.join("outside");
    fs::create_dir_all(&outside)?;
    let policy = policy_source();
    let output = codebase(
        &scratch.0,
        &[
            "new",
            "demo",
            "--shape",
            "simple",
            "--policy",
            &policy,
            "--layer",
            "rust",
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let target = scratch.0.join("demo");
    Ok((scratch, target, outside))
}

/// Acceptance check 3: `crates` a link to a directory outside; `add crate x` writes nothing,
/// outside or inside, and exits 1 with a message naming the link.
#[cfg(unix)]
#[test]
fn add_into_a_linked_crates_directory_writes_nothing_and_exits_1() -> Test {
    let (_scratch, target, outside) = rust_repository("links-add")?;
    link("../outside", &target.join("crates"))?;
    let answers = fs::read(target.join(".codebase/answers.toml"))?;
    let architecture = fs::read(target.join("docs/ARCHITECTURE.md"))?;

    let output = with_deadline(&target, &["add", "crate", "x"])?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    assert!(
        fs::read_dir(&outside)?.next().is_none(),
        "nothing is written outside"
    );
    assert!(
        err(&output).contains("`crates`"),
        "the link is named: {}",
        err(&output)
    );
    assert_eq!(fs::read(target.join(".codebase/answers.toml"))?, answers);
    assert_eq!(fs::read(target.join("docs/ARCHITECTURE.md"))?, architecture);
    Ok(())
}

/// The file `add` inserts a line into (`docs/ARCHITECTURE.md`) is a link to a file outside:
/// the project is added, the line is not, and the target of the link is unchanged.
#[cfg(unix)]
#[test]
fn add_does_not_insert_into_a_linked_file() -> Test {
    let (_scratch, target, outside) = rust_repository("links-insert")?;
    let text = fs::read_to_string(target.join("docs/ARCHITECTURE.md"))?;
    fs::write(outside.join("ARCHITECTURE.md"), &text)?;
    fs::remove_file(target.join("docs/ARCHITECTURE.md"))?;
    link(
        "../../outside/ARCHITECTURE.md",
        &target.join("docs/ARCHITECTURE.md"),
    )?;

    let output = with_deadline(&target, &["add", "crate", "x"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(
        fs::read_to_string(outside.join("ARCHITECTURE.md"))?,
        text,
        "the target of the link is unchanged"
    );
    assert_link(
        &target.join("docs/ARCHITECTURE.md"),
        "../../outside/ARCHITECTURE.md",
    )?;
    assert!(
        err(&output).contains("docs/ARCHITECTURE.md"),
        "the skipped insert is named: {}",
        err(&output)
    );
    assert!(target.join("crates/x/Cargo.toml").is_file());
    Ok(())
}

/// Acceptance check 4: a managed file (`POLICY.md`) that became a committed link to a file
/// outside, with the same content: the update keeps the link, does not write the target, and
/// says so in one line.
#[cfg(unix)]
#[test]
fn update_keeps_a_managed_file_that_became_a_link() -> Test {
    use support::git;
    use support::update::{TODAY as UPDATE_TODAY, repository_at_v1, stage_all};

    let scratch = Scratch::new("links-update")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    let outside = scratch.0.join("outside");
    fs::create_dir_all(&outside)?;
    let policy = fs::read(dir.join("POLICY.md"))?;
    fs::write(outside.join("POLICY.md"), &policy)?;
    fs::remove_file(dir.join("POLICY.md"))?;
    link("../../outside/POLICY.md", &dir.join("POLICY.md"))?;
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: link the policy"])?;

    let output = with_deadline(
        &dir,
        &[
            "update",
            "--to",
            "base@v1.1.0",
            "--to",
            "kit@v1.1.0",
            "--defaults",
            "--today",
            UPDATE_TODAY,
        ],
    )?;
    assert_eq!(
        fs::read(outside.join("POLICY.md"))?,
        policy,
        "the target of the link is not written\nstdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert_link(&dir.join("POLICY.md"), "../../outside/POLICY.md")?;
    assert_eq!(
        lines_naming(&out(&output), "skipped", "POLICY.md"),
        1,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert!(
        dir.join("SUPPORT.md").is_file(),
        "the other files are written"
    );
    Ok(())
}

/// A file new upstream (`SUPPORT.md`) whose path is a committed dangling link to a file
/// outside: the update does not create the file through the link.
#[cfg(unix)]
#[test]
fn update_does_not_create_a_file_through_a_dangling_link() -> Test {
    use support::git;
    use support::update::{TODAY as UPDATE_TODAY, repository_at_v1, stage_all};

    let scratch = Scratch::new("links-update-new")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    let outside = scratch.0.join("outside");
    fs::create_dir_all(&outside)?;
    link("../../outside/SUPPORT.md", &dir.join("SUPPORT.md"))?;
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: a dangling link"])?;

    let output = with_deadline(
        &dir,
        &[
            "update",
            "--to",
            "base@v1.1.0",
            "--to",
            "kit@v1.1.0",
            "--defaults",
            "--today",
            UPDATE_TODAY,
        ],
    )?;
    assert!(
        fs::read_dir(&outside)?.next().is_none(),
        "nothing is created outside\nstdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert_link(&dir.join("SUPPORT.md"), "../../outside/SUPPORT.md")?;
    assert_eq!(
        lines_naming(&out(&output), "skipped", "SUPPORT.md"),
        1,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    Ok(())
}

// ----- MIS-0046 fix round 1: the end of the update's transaction (`--abort`, `--continue`,
// the pending state and its handoff) never writes through a link either. -----

/// The arguments of an update of the `update` fixtures to v1.1.0.
#[cfg(unix)]
const TO_V11: [&str; 8] = [
    "update",
    "--to",
    "base@v1.1.0",
    "--to",
    "kit@v1.1.0",
    "--defaults",
    "--today",
    support::update::TODAY,
];

/// A repository at v1.0.0 where `POLICY.md` is a committed link to `outside/POLICY.md` (the
/// same content as the render, or `policy` when given) and, with `tools_conflict`, a committed
/// edit of `tools.toml` that conflicts with v1.1.0. Returns the scratch, the repository, the
/// outside directory and the bytes of `outside/POLICY.md`.
#[cfg(unix)]
type Linked = (Scratch, PathBuf, PathBuf, Vec<u8>);

#[cfg(unix)]
fn linked_policy(
    name: &str,
    policy: Option<&str>,
    tools_conflict: bool,
) -> Result<Linked, Box<dyn Error>> {
    use support::git;
    use support::update::{edit_and_commit, repository_at_v1, stage_all};

    let scratch = Scratch::new(name)?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    let outside = scratch.0.join("outside");
    fs::create_dir_all(&outside)?;
    let bytes = match policy {
        Some(text) => text.as_bytes().to_vec(),
        None => fs::read(dir.join("POLICY.md"))?,
    };
    fs::write(outside.join("POLICY.md"), &bytes)?;
    fs::remove_file(dir.join("POLICY.md"))?;
    link("../../outside/POLICY.md", &dir.join("POLICY.md"))?;
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: link the policy"])?;
    if tools_conflict {
        edit_and_commit(&dir, "tools.toml", "indent = 2", "indent = 3")?;
    }
    Ok((scratch, dir, outside, bytes))
}

/// The update stops on the conflict of `tools.toml` only, never on the skipped link.
#[cfg(unix)]
fn stop_on_tools(dir: &Path) -> Test {
    let output = with_deadline(dir, &TO_V11)?;
    assert_eq!(
        code(&output),
        1,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert!(out(&output).contains("\n1 conflict.\n"), "{}", out(&output));
    assert_eq!(lines_naming(&out(&output), "skipped", "POLICY.md"), 1);
    Ok(())
}

/// Fix round 1, point 1: a skipped path is left out of the pending state.
#[cfg(unix)]
#[test]
fn a_skipped_path_is_not_in_the_pending_state() -> Test {
    let (_scratch, dir, _outside, _policy) = linked_policy("links-state-paths", None, true)?;
    stop_on_tools(&dir)?;
    // `pending.answers` holds the hash of every rendered file, `POLICY.md` included: only the
    // lists of paths the update owns are looked at.
    let text = fs::read_to_string(dir.join(".codebase/update/state.json"))?;
    let state: serde_json::Value = serde_json::from_str(&text)?;
    let mut named: Vec<String> = Vec::new();
    for list in ["allowed", "conflicts", "sidecars"] {
        for entry in state[list].as_array().ok_or(list)? {
            named.push(entry.as_str().ok_or(list)?.to_owned());
        }
    }
    for entry in state["paths"].as_array().ok_or("paths")? {
        named.push(entry["path"].as_str().ok_or("path")?.to_owned());
    }
    assert!(named.contains(&"tools.toml".to_owned()), "{text}");
    assert!(
        !named.iter().any(|path| path.starts_with("POLICY.md")),
        "a skipped path is not in the pending state: {text}"
    );
    Ok(())
}

/// Review B1: `--abort` after an update that skipped a link does not write the committed blob
/// of the link through it.
#[cfg(unix)]
#[test]
fn abort_does_not_write_through_a_link_the_update_skipped() -> Test {
    let (_scratch, dir, outside, policy) = linked_policy("links-abort", None, true)?;
    stop_on_tools(&dir)?;

    let output = with_deadline(&dir, &["update", "--abort"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(
        fs::read(outside.join("POLICY.md"))?,
        policy,
        "the target of the link is not written"
    );
    assert_link(&dir.join("POLICY.md"), "../../outside/POLICY.md")?;
    assert_eq!(
        fs::read_to_string(dir.join("tools.toml"))?,
        "[tools.fmt]\nindent = 3\n",
        "the conflicted file is put back"
    );
    Ok(())
}

/// Review B1: `--continue` after the unrelated conflict is resolved does not claim the skipped
/// link changed (no false CBK-0422) and leaves the target of the link alone.
#[cfg(unix)]
#[test]
fn continue_does_not_count_a_skipped_link_as_changed() -> Test {
    let (_scratch, dir, outside, policy) = linked_policy("links-continue", None, true)?;
    stop_on_tools(&dir)?;
    fs::write(dir.join("tools.toml"), "[tools.fmt]\nindent = 4\n")?;

    let output = with_deadline(
        &dir,
        &["update", "--continue", "--today", support::update::TODAY],
    )?;
    assert!(
        !err(&output).contains("CBK-0422"),
        "no false CBK-0422:\nstdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert_eq!(fs::read(outside.join("POLICY.md"))?, policy);
    assert_link(&dir.join("POLICY.md"), "../../outside/POLICY.md")?;
    assert!(
        !dir.join(".codebase/update").exists(),
        "the update is finished"
    );
    Ok(())
}

/// Review N7: a conflict on a skipped link is not a conflict of the update: nothing is written
/// through the link, the line says so, and the update is not left pending on it.
#[cfg(unix)]
#[test]
fn a_conflict_on_a_skipped_link_is_not_left_pending() -> Test {
    let edited = "# Policy of demo\n\nStrict mode: True\n\nReview all changes.\n";
    let (_scratch, dir, outside, policy) = linked_policy("links-conflict", Some(edited), false)?;

    let output = with_deadline(&dir, &TO_V11)?;
    assert_eq!(fs::read(outside.join("POLICY.md"))?, policy);
    assert_link(&dir.join("POLICY.md"), "../../outside/POLICY.md")?;
    assert_eq!(
        lines_naming(&out(&output), "skipped", "POLICY.md"),
        1,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert!(
        !dir.join(".codebase/update").exists(),
        "no pending update on a skipped path:\nstdout: {}",
        out(&output)
    );
    assert!(!dir.join("POLICY.md.rej").exists());
    Ok(())
}

/// The pending state is never written through a link: `.codebase/update` a committed link to
/// a directory outside stops the update before anything is written.
#[cfg(unix)]
#[test]
fn a_linked_state_directory_stops_the_update_before_any_write() -> Test {
    use support::git;
    use support::update::{edit_and_commit, repository_at_v1, stage_all};

    let scratch = Scratch::new("links-state")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    let outside = scratch.0.join("outside");
    fs::create_dir_all(&outside)?;
    link("../../../outside", &dir.join(".codebase/update"))?;
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: link the state"])?;
    edit_and_commit(&dir, "tools.toml", "indent = 2", "indent = 3")?;
    let tools = fs::read(dir.join("tools.toml"))?;

    let output = with_deadline(&dir, &TO_V11)?;
    assert_eq!(
        code(&output),
        1,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert!(
        fs::read_dir(&outside)?.next().is_none(),
        "nothing is written outside"
    );
    assert!(
        err(&output).contains(".codebase/update"),
        "the link is named: {}",
        err(&output)
    );
    assert_eq!(
        fs::read(dir.join("tools.toml"))?,
        tools,
        "nothing is written"
    );
    Ok(())
}

/// `--continue` never writes the lock through a link the owner put there while the update was
/// pending, even one whose content is the lock as it was.
#[cfg(unix)]
#[test]
fn continue_does_not_write_the_lock_through_a_link() -> Test {
    use support::update::{edit_and_commit, repository_at_v1};

    let scratch = Scratch::new("links-continue-lock")?;
    let (dir, _repo) = repository_at_v1(&scratch)?;
    let outside = scratch.0.join("outside");
    fs::create_dir_all(&outside)?;
    edit_and_commit(&dir, "tools.toml", "indent = 2", "indent = 3")?;
    let output = with_deadline(&dir, &TO_V11)?;
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    let lock = fs::read(dir.join("codebase.lock"))?;
    fs::write(outside.join("codebase.lock"), &lock)?;
    fs::remove_file(dir.join("codebase.lock"))?;
    link("../../outside/codebase.lock", &dir.join("codebase.lock"))?;
    fs::write(dir.join("tools.toml"), "[tools.fmt]\nindent = 4\n")?;

    let output = with_deadline(
        &dir,
        &["update", "--continue", "--today", support::update::TODAY],
    )?;
    assert_eq!(
        fs::read(outside.join("codebase.lock"))?,
        lock,
        "the target of the link is not written\nstdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert_eq!(code(&output), 1, "stderr: {}", err(&output));
    assert_link(&dir.join("codebase.lock"), "../../outside/codebase.lock")?;
    Ok(())
}
