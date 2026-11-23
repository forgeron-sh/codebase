//! Milestone J4 acceptance check (update side): which version of a layer an update goes to.
//! The tests build a git repository from the three fixture trees, one commit and tag per
//! version, and read the tags and trees with the `git` command line (this crate cannot use
//! `codebase-vcs`, `deny.toml`). No network.

mod common;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use codebase_template::{LayerSource, LockedLayer, Pin, Verdict, codes};
use codebase_update::{check_target, latest_tag, parse_request, target_reference};
use common::{Test, fixture_dir};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-update-{name}-{}-{}",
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

fn git(dir: &Path, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "tag.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}

fn copy_tree(from: &Path, to: &Path) -> Test {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// The three versions of the policy, one commit and tag each, plus the odd tags.
fn policy_repo(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let repo = scratch.0.join("policy");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    for version in ["v1.0.0", "v1.1.0", "v2.0.0"] {
        let layers = repo.join("layers");
        if layers.exists() {
            fs::remove_dir_all(&layers)?;
        }
        let from = fixture_dir(version, "base");
        let root = from.parent().ok_or("layers dir")?;
        copy_tree(root, &layers)?;
        git(&repo, &["add", "-A"])?;
        git(&repo, &["commit", "-q", "-m", version])?;
        git(&repo, &["tag", version])?;
    }
    git(&repo, &["tag", "v2.1.0-rc.1"])?;
    git(&repo, &["tag", "latest"])?;
    Ok(repo)
}

fn tags(repo: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    Ok(git(repo, &["tag", "--list"])?
        .lines()
        .map(str::to_owned)
        .collect())
}

fn source(repo: &Path, name: &str) -> Result<LayerSource, Box<dyn Error>> {
    let url = repo.to_string_lossy().replace('\\', "/");
    Ok(LayerSource::parse(&format!("git:{url}//layers/{name}"))?)
}

#[test]
fn the_latest_version_is_the_highest_semver_tag() -> Test {
    let scratch = Scratch::new("latest")?;
    let repo = policy_repo(&scratch)?;
    let all = tags(&repo)?;
    assert_eq!(all.len(), 5, "{all:?}");
    let base = source(&repo, "base")?;
    assert_eq!(latest_tag(&base, &all)?, "v2.0.0");
    assert_eq!(
        target_reference("base", &base, &[], &all)?,
        Some("v2.0.0".to_owned())
    );
    Ok(())
}

#[test]
fn versions_are_compared_as_numbers_and_the_v_is_optional() -> Test {
    let source = LayerSource::parse("git:/policy//layers/base")?;
    let tags = |names: &[&str]| -> Vec<String> { names.iter().map(|n| (*n).to_owned()).collect() };
    assert_eq!(
        latest_tag(&source, &tags(&["v1.9.0", "v1.10.0"]))?,
        "v1.10.0"
    );
    assert_eq!(latest_tag(&source, &tags(&["1.2.0", "v1.1.0"]))?, "1.2.0");
    assert_eq!(
        latest_tag(
            &source,
            &tags(&["v1.0.0", "v1.0.0-beta", "v1.0.0+build.5", "vx", "1.0"])
        )?,
        "v1.0.0"
    );
    Ok(())
}

#[test]
fn a_request_for_a_layer_is_honoured_for_that_layer_only() -> Test {
    let scratch = Scratch::new("request")?;
    let repo = policy_repo(&scratch)?;
    let all = tags(&repo)?;
    let requests = [parse_request("base@v1.1.0")?];
    assert_eq!(requests.first().map(|r| r.layer.as_str()), Some("base"));
    assert_eq!(
        requests.first().map(|r| r.reference.as_str()),
        Some("v1.1.0")
    );
    assert_eq!(
        target_reference("base", &source(&repo, "base")?, &requests, &all)?,
        Some("v1.1.0".to_owned())
    );
    assert_eq!(
        target_reference("kit", &source(&repo, "kit")?, &requests, &all)?,
        Some("v2.0.0".to_owned()),
        "a layer without a request goes to its latest version"
    );
    Ok(())
}

#[test]
fn a_request_is_layer_at_reference() {
    assert!(parse_request("base").is_err());
    assert!(parse_request("@v1").is_err());
    assert!(parse_request("base@").is_err());
}

#[test]
fn a_request_for_a_tag_that_does_not_exist_is_an_error() -> Test {
    let scratch = Scratch::new("missing")?;
    let repo = policy_repo(&scratch)?;
    let all = tags(&repo)?;
    let requests = [parse_request("base@v9.9.9")?];
    let Err(error) = target_reference("base", &source(&repo, "base")?, &requests, &all) else {
        return Err("v9.9.9 does not exist".into());
    };
    assert!(error.diagnostic.what.contains("v9.9.9"));
    Ok(())
}

#[test]
fn no_semver_tag_is_an_error_naming_the_source() -> Test {
    let source = LayerSource::parse("git:/somewhere/policy//layers/base")?;
    let only = vec!["latest".to_owned(), "v2.1.0-rc.1".to_owned()];
    let Err(error) = latest_tag(&source, &only) else {
        return Err("no tag is a release".into());
    };
    assert!(
        error
            .diagnostic
            .what
            .contains("git:/somewhere/policy//layers/base"),
        "{}",
        error.diagnostic.what
    );
    assert!(latest_tag(&source, &[]).is_err());
    Ok(())
}

#[test]
fn a_path_source_goes_to_the_directory_as_it_is() -> Test {
    let source = LayerSource::parse("path:/work/layers/base")?;
    let all = vec!["v1.0.0".to_owned()];
    assert_eq!(target_reference("base", &source, &[], &all)?, None);
    Ok(())
}

#[test]
fn a_retagged_tag_with_another_tree_is_refused() -> Test {
    let scratch = Scratch::new("moved")?;
    let repo = policy_repo(&scratch)?;
    let tree = |reference: &str| git(&repo, &["rev-parse", &format!("{reference}:layers/base")]);
    let commit = git(&repo, &["rev-parse", "v1.0.0^{commit}"])?;
    let locked = LockedLayer {
        name: "base".to_owned(),
        version: "1.0.0".to_owned(),
        source: source(&repo, "base")?.to_string(),
        tag: Some("v1.0.0".to_owned()),
        commit: Some(commit),
        tree: tree("v1.0.0")?,
    };
    // The tag is unchanged: the tree is the locked one.
    let same = Pin {
        tag: Some("v1.0.0".to_owned()),
        commit: locked.commit.clone(),
        tree: tree("v1.0.0")?,
    };
    assert_eq!(check_target(&locked, &same, false)?, Verdict::Unchanged);
    // Another tag is not a moved tag, whatever its tree is.
    let other = Pin {
        tag: Some("v2.0.0".to_owned()),
        commit: Some("c".to_owned()),
        tree: tree("v2.0.0")?,
    };
    assert_eq!(check_target(&locked, &other, false)?, Verdict::Unchanged);
    // Move v1.0.0 to a commit with another tree.
    git(&repo, &["checkout", "-q", "v1.0.0"])?;
    fs::write(
        repo.join("layers/base/files/AGENTS.md"),
        "Changed after the tag.\n",
    )?;
    git(&repo, &["add", "-A"])?;
    git(&repo, &["commit", "-q", "-m", "moved"])?;
    git(&repo, &["tag", "-f", "v1.0.0"])?;
    let moved = Pin {
        tag: Some("v1.0.0".to_owned()),
        commit: Some(git(&repo, &["rev-parse", "v1.0.0^{commit}"])?),
        tree: tree("v1.0.0")?,
    };
    assert_ne!(moved.tree, locked.tree);
    let Err(error) = check_target(&locked, &moved, false) else {
        return Err("a moved tag must be refused".into());
    };
    assert_eq!(error.diagnostic.code, codes::MOVED_TAG);
    assert_eq!(error.diagnostic.code, "CBK-0406");
    assert_eq!(check_target(&locked, &moved, true)?, Verdict::Moved);
    Ok(())
}
