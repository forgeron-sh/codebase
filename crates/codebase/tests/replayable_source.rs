//! MIS-0045, milestone J1: the contract records a source of its layers that another machine can
//! read.
//!
//! - `codebase new --policy gh:<owner>/<repo>@<tag>` writes that source in `extends` and in
//!   `codebase.lock`, and a fresh clone of the result, with no copy of the policy beside it,
//!   passes `codebase check` and `codebase check-update` by reading the layers from it. There is
//!   no network here: `git` is told, through `GIT_CONFIG_*` of the environment, to read
//!   `https://github.com/` from a directory of the test (`url.<dir>.insteadOf`), the way it
//!   would read GitHub.
//! - A `path:` policy still works, prints one line that says the result is not replayable
//!   elsewhere, and records the directory relative to the repository, never as the absolute path
//!   of this machine: the repository and the policy moved together still check.
//! - `codebase update` keeps such a relative source relative (it wrote the absolute path of the
//!   machine before MIS-0045, so `codebase check` failed after an update).

mod support;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use support::update::stage_all;
use support::{Scratch, Test, code, codebase, err, git, init_repository, out, repo_root};

const TODAY: &str = "2026-11-23";
const TAG: &str = "v9.9.9";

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

/// A directory that stands for `https://github.com/`: `<dir>/forgeron-sh/codebase.git` is a
/// git repository with the layers and shapes of the tree, tagged [`TAG`].
fn fake_github(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let github = scratch.0.join("github");
    let repo = github.join("forgeron-sh/codebase.git");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    for dir in ["layers", "shapes"] {
        copy_dir(&repo_root().join(dir), &repo.join(dir))?;
    }
    stage_all(&repo)?;
    git(&repo, &["commit", "-q", "-m", "release"])?;
    git(&repo, &["tag", TAG])?;
    Ok(github)
}

/// The text `insteadOf` replaces `https://github.com/` with: the directory, with `/`
/// separators and a final `/`.
fn base_url(github: &Path) -> String {
    let text = github.to_string_lossy().replace('\\', "/");
    format!("{}/", text.trim_end_matches('/'))
}

/// `codebase <args>` in `dir`, with a `git` that reads `https://github.com/` from `github`.
fn codebase_gh(dir: &Path, github: &Path, args: &[&str]) -> Result<Output, Box<dyn Error>> {
    Ok(Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_COUNT", "1")
        .env(
            "GIT_CONFIG_KEY_0",
            format!("url.{}.insteadOf", base_url(github)),
        )
        .env("GIT_CONFIG_VALUE_0", "https://github.com/")
        .stdin(Stdio::null())
        .output()?)
}

fn new_args<'a>(policy: &'a str, shape: &'a str) -> Vec<&'a str> {
    vec![
        "new",
        "demo",
        "--shape",
        shape,
        "--policy",
        policy,
        "--defaults",
        "--today",
        TODAY,
    ]
}

/// The `extends` of `codebase.toml` and the `source` of every `[[layer]]` of `codebase.lock`.
fn sources(dir: &Path) -> Result<(Vec<String>, Vec<String>), Box<dyn Error>> {
    let contract: toml::Table = fs::read_to_string(dir.join("codebase.toml"))?.parse()?;
    let extends = contract
        .get("extends")
        .and_then(toml::Value::as_array)
        .ok_or("codebase.toml has no extends")?
        .iter()
        .filter_map(toml::Value::as_str)
        .map(str::to_owned)
        .collect();
    let lock: toml::Table = fs::read_to_string(dir.join("codebase.lock"))?.parse()?;
    let locked = lock
        .get("layer")
        .and_then(toml::Value::as_array)
        .ok_or("codebase.lock has no [[layer]]")?
        .iter()
        .filter_map(|layer| layer.get("source").and_then(toml::Value::as_str))
        .map(str::to_owned)
        .collect();
    Ok((extends, locked))
}

fn not_replayable_lines(text: &str) -> usize {
    text.lines()
        .filter(|line| line.contains("not replayable"))
        .count()
}

#[test]
fn a_gh_policy_is_recorded_as_is_and_a_fresh_clone_checks_from_it() -> Test {
    let scratch = Scratch::new("replay-gh")?;
    let github = fake_github(&scratch)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let policy = format!("gh:forgeron-sh/codebase@{TAG}");
    let output = codebase_gh(&work, &github, &new_args(&policy, "simple"))?;
    assert_eq!(code(&output), 0, "new: {}\n{}", out(&output), err(&output));
    assert_eq!(
        not_replayable_lines(&format!("{}{}", out(&output), err(&output))),
        0,
        "a gh: source replays anywhere: {}",
        err(&output)
    );
    let dir = work.join("demo");
    let expected: Vec<String> = ["base", "ts"]
        .iter()
        .map(|layer| format!("gh:forgeron-sh/codebase//layers/{layer}@{TAG}"))
        .collect();
    let (extends, locked) = sources(&dir)?;
    assert_eq!(extends, expected, "extends of codebase.toml");
    assert_eq!(locked, expected, "sources of codebase.lock");
    let lock = fs::read_to_string(dir.join("codebase.lock"))?;
    assert!(lock.contains(&format!("tag = \"{TAG}\"")), "{lock}");
    init_repository(&dir)?;

    // Another machine: a clone of the repository alone. The policy is only reachable as
    // `https://github.com/forgeron-sh/codebase`.
    let elsewhere = scratch.0.join("elsewhere");
    fs::create_dir_all(&elsewhere)?;
    git(
        &elsewhere,
        &["clone", "-q", &dir.to_string_lossy(), "clone"],
    )?;
    let clone = elsewhere.join("clone");
    fs::remove_dir_all(&dir)?;
    let check = codebase_gh(&clone, &github, &["check"])?;
    assert_eq!(code(&check), 0, "check: {}\n{}", out(&check), err(&check));
    let update = codebase_gh(&clone, &github, &["check-update"])?;
    assert_eq!(
        code(&update),
        0,
        "check-update: {}\n{}",
        out(&update),
        err(&update)
    );

    // The layers really come from the source: without it, `check` cannot resolve them.
    let renamed = scratch.0.join("github-gone");
    fs::rename(&github, &renamed)?;
    let offline = codebase_gh(&clone, &github, &["check"])?;
    assert_ne!(code(&offline), 0, "{}", out(&offline));
    assert!(
        err(&offline).contains("gh:forgeron-sh/codebase//layers/base@v9.9.9")
            || out(&offline).contains("gh:forgeron-sh/codebase//layers/base@v9.9.9"),
        "{}\n{}",
        out(&offline),
        err(&offline)
    );
    Ok(())
}

#[test]
fn a_path_policy_says_it_is_not_replayable_and_records_a_relative_source() -> Test {
    // As on the author's machine: the policy is a checkout beside the new repository
    // (`/Users/<name>/codebase` and `/Users/<name>/demo`), named by its absolute path.
    let scratch = Scratch::new("replay-path")?;
    let root = fs::canonicalize(&scratch.0)?.join("codebase");
    for dir in ["layers", "shapes"] {
        copy_dir(&repo_root().join(dir), &root.join(dir))?;
    }
    let policy = format!("path:{}", root.to_string_lossy());
    let output = codebase(&scratch.0, &new_args(&policy, "simple"))?;
    assert_eq!(code(&output), 0, "new: {}\n{}", out(&output), err(&output));
    let printed = format!("{}{}", out(&output), err(&output));
    assert_eq!(not_replayable_lines(&printed), 1, "{printed}");

    let dir = scratch.0.join("demo");
    let (extends, locked) = sources(&dir)?;
    assert_eq!(extends, locked, "the lock pins what extends names");
    let absolute_root = root.to_string_lossy().replace('\\', "/");
    let home = std::env::var("HOME").unwrap_or_default();
    for source in &locked {
        let path = source
            .strip_prefix("path:")
            .ok_or_else(|| format!("{source} is not a path: source"))?;
        assert!(
            !Path::new(path).is_absolute() && !path.starts_with('/'),
            "{source} is absolute"
        );
        assert!(!path.contains(&absolute_root), "{source}");
        assert!(home.is_empty() || !path.contains(&home), "{source}");
        assert!(!path.contains('\\'), "{source} uses `/`");
        // The relative path leads from the repository to the layer of the policy.
        let layer = path.rsplit('/').next().unwrap_or_default();
        assert_eq!(path, format!("../codebase/layers/{layer}"), "{source}");
        assert_eq!(
            fs::canonicalize(dir.join(path))?,
            fs::canonicalize(root.join("layers").join(layer))?,
            "{source}"
        );
    }
    init_repository(&dir)?;
    let check = codebase(&dir, &["check"])?;
    assert_eq!(code(&check), 0, "check: {}\n{}", out(&check), err(&check));
    Ok(())
}

/// A policy directory beside the repositories: `<scratch>/policy` with the layers and shapes of
/// the tree, and `<scratch>/work/demo` made from it with `--policy path:../policy`.
fn demo_beside_a_policy(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let policy = scratch.0.join("policy");
    for dir in ["layers", "shapes"] {
        copy_dir(&repo_root().join(dir), &policy.join(dir))?;
    }
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let output = codebase(&work, &new_args("path:../policy", "rust-workspace"))?;
    assert_eq!(code(&output), 0, "new: {}\n{}", out(&output), err(&output));
    let dir = work.join("demo");
    let (extends, locked) = sources(&dir)?;
    let expected = vec![
        "path:../../policy/layers/base".to_owned(),
        "path:../../policy/layers/rust".to_owned(),
    ];
    assert_eq!(extends, expected);
    assert_eq!(locked, expected);
    init_repository(&dir)?;
    Ok(dir)
}

#[test]
fn a_repository_and_its_path_policy_moved_together_still_check() -> Test {
    let scratch = Scratch::new("replay-moved")?;
    demo_beside_a_policy(&scratch)?;
    // Another place, as a checkout of a monorepo that holds both would be.
    let moved = Scratch::new("replay-moved-to")?;
    copy_dir(&scratch.0.join("policy"), &moved.0.join("policy"))?;
    copy_dir(&scratch.0.join("work"), &moved.0.join("work"))?;
    fs::remove_dir_all(scratch.0.join("policy"))?;
    let check = codebase(&moved.0.join("work/demo"), &["check"])?;
    assert_eq!(code(&check), 0, "check: {}\n{}", out(&check), err(&check));
    Ok(())
}

#[test]
fn update_keeps_a_relative_path_source_relative() -> Test {
    let scratch = Scratch::new("replay-update")?;
    let dir = demo_beside_a_policy(&scratch)?;
    // A new version of `base` in the policy directory.
    let manifest = scratch.0.join("policy/layers/base/layer.toml");
    let text = fs::read_to_string(&manifest)?;
    let version = text
        .lines()
        .find_map(|line| line.strip_prefix("version = "))
        .ok_or("layer.toml has no version")?
        .trim_matches('"')
        .to_owned();
    fs::write(
        &manifest,
        text.replacen(
            &format!("version = \"{version}\""),
            "version = \"99.0.0\"",
            1,
        ),
    )?;
    let output = codebase(&dir, &["update", "--defaults", "--today", TODAY])?;
    assert_eq!(
        code(&output),
        0,
        "update: {}\n{}",
        out(&output),
        err(&output)
    );
    assert!(out(&output).contains("99.0.0"), "{}", out(&output));
    let (extends, locked) = sources(&dir)?;
    assert_eq!(
        locked, extends,
        "the lock pins the sources as extends names them"
    );
    assert_eq!(
        locked.first().map(String::as_str),
        Some("path:../../policy/layers/base")
    );
    stage_all(&dir)?;
    let check = codebase(&dir, &["check"])?;
    assert_eq!(code(&check), 0, "check: {}\n{}", out(&check), err(&check));
    Ok(())
}

/// A repository made before MIS-0045 from a `path:` policy: `extends` and the lock name the
/// policy by its absolute path, as the old binary wrote them (`demo_beside_a_policy`, then both
/// files rewritten and committed). `check` passes on it.
fn demo_with_an_absolute_source(scratch: &Scratch) -> Result<(PathBuf, String), Box<dyn Error>> {
    let dir = demo_beside_a_policy(scratch)?;
    let policy = fs::canonicalize(scratch.0.join("policy"))?
        .to_string_lossy()
        .replace('\\', "/");
    let absolute = format!("path:{policy}");
    for file in ["codebase.toml", "codebase.lock"] {
        let text = fs::read_to_string(dir.join(file))?;
        assert!(text.contains("path:../../policy"), "{file}: {text}");
        fs::write(dir.join(file), text.replace("path:../../policy", &absolute))?;
    }
    git(
        &dir,
        &[
            "commit",
            "-q",
            "-am",
            "chore: the sources of the old binary",
        ],
    )?;
    let (extends, locked) = sources(&dir)?;
    let expected = vec![
        format!("{absolute}/layers/base"),
        format!("{absolute}/layers/rust"),
    ];
    assert_eq!(extends, expected);
    assert_eq!(locked, expected);
    let check = codebase(&dir, &["check"])?;
    assert_eq!(code(&check), 0, "before: {}\n{}", out(&check), err(&check));
    Ok((dir, absolute))
}

/// A new version of `base` in the policy directory of `scratch`.
fn bump_base(scratch: &Scratch) -> Test {
    let manifest = scratch.0.join("policy/layers/base/layer.toml");
    let text = fs::read_to_string(&manifest)?;
    let version = text
        .lines()
        .find_map(|line| line.strip_prefix("version = "))
        .ok_or("layer.toml has no version")?
        .trim_matches('"')
        .to_owned();
    fs::write(
        &manifest,
        text.replacen(
            &format!("version = \"{version}\""),
            "version = \"99.0.0\"",
            1,
        ),
    )?;
    Ok(())
}

/// After an `update` or an `add`, `extends` and the lock still name the same sources, spelled as
/// `extends` spells them, and `check` passes (MIS-0045 review B1).
fn assert_same_absolute_sources(dir: &Path, absolute: &str) -> Test {
    let (extends, locked) = sources(dir)?;
    assert_eq!(
        locked, extends,
        "the lock pins the sources as extends names them"
    );
    assert_eq!(
        locked.first().cloned(),
        Some(format!("{absolute}/layers/base"))
    );
    stage_all(dir)?;
    let check = codebase(dir, &["check"])?;
    assert_eq!(code(&check), 0, "check: {}\n{}", out(&check), err(&check));
    Ok(())
}

#[test]
fn update_of_a_repository_with_an_absolute_path_source_keeps_it_as_extends_names_it() -> Test {
    let scratch = Scratch::new("replay-update-absolute")?;
    let (dir, absolute) = demo_with_an_absolute_source(&scratch)?;
    bump_base(&scratch)?;
    let output = codebase(&dir, &["update", "--defaults", "--today", TODAY])?;
    assert_eq!(
        code(&output),
        0,
        "update: {}\n{}",
        out(&output),
        err(&output)
    );
    assert!(out(&output).contains("99.0.0"), "{}", out(&output));
    assert_same_absolute_sources(&dir, &absolute)
}

#[test]
fn add_with_a_moved_absolute_path_source_keeps_it_as_extends_names_it() -> Test {
    let scratch = Scratch::new("replay-add-absolute")?;
    let (dir, absolute) = demo_with_an_absolute_source(&scratch)?;
    bump_base(&scratch)?;
    let output = codebase(&dir, &["add", "crate", "foo", "--accept-moved-tag"])?;
    assert_eq!(code(&output), 0, "add: {}\n{}", out(&output), err(&output));
    assert_same_absolute_sources(&dir, &absolute)
}
