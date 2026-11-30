//! Milestone J4 acceptance check (vcs side): `list_tags` and `list_tag_names` (MIS-0031) over `git ls-remote --tags`
//! (DEC-0046), against a repository the test creates. Annotated tags give the commit they
//! point at (the peeled one). No network.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use codebase_vcs::{GitErrorKind, list_tag_names, list_tags};

type Test = Result<(), Box<dyn Error>>;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-tags-{name}-{}-{}",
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

fn commit(dir: &Path, text: &str) -> Test {
    fs::write(dir.join("file.txt"), text)?;
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", text])?;
    Ok(())
}

fn url(dir: &Path) -> String {
    dir.to_string_lossy().replace('\\', "/")
}

#[test]
fn lists_every_tag_with_the_commit_it_points_at() -> Test {
    let scratch = Scratch::new("list")?;
    let repo = scratch.0.join("repo");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    commit(&repo, "one")?;
    git(&repo, &["tag", "-a", "-m", "release", "v1.0.0"])?;
    commit(&repo, "two")?;
    git(&repo, &["tag", "1.1.0"])?;
    commit(&repo, "three")?;
    git(&repo, &["tag", "-a", "-m", "release", "v2.0.0"])?;
    commit(&repo, "four")?;
    git(&repo, &["tag", "v2.1.0-rc.1"])?;
    git(&repo, &["tag", "latest"])?;

    let tags = list_tags(&url(&repo))?;
    let names: Vec<&str> = tags.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        ["1.1.0", "latest", "v1.0.0", "v2.0.0", "v2.1.0-rc.1"]
    );
    for tag in &tags {
        let expected = git(&repo, &["rev-parse", &format!("{}^{{commit}}", tag.name)])?;
        assert_eq!(tag.commit, expected, "{}", tag.name);
    }
    Ok(())
}

#[test]
fn a_repository_without_tags_lists_none() -> Test {
    let scratch = Scratch::new("none")?;
    let repo = scratch.0.join("repo");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    commit(&repo, "one")?;
    assert!(list_tags(&url(&repo))?.is_empty());
    Ok(())
}

#[test]
fn a_missing_repository_is_an_error_and_an_option_is_not_a_url() -> Test {
    let scratch = Scratch::new("missing")?;
    let missing = scratch.0.join("nothing-here");
    let Err(error) = list_tags(&url(&missing)) else {
        return Err("the repository does not exist".into());
    };
    assert_eq!(error.kind, GitErrorKind::Failed);
    assert!(list_tags("--upload-pack=touch x").is_err());
    Ok(())
}

/// MIS-0031 J2: the names of the tags, from `git ls-remote --tags --refs`, once each: the
/// peeled `^{}` line of an annotated tag is not a name. A bare repository, as a server has.
#[test]
fn lists_the_names_of_the_tags_once_each_from_a_bare_repository() -> Test {
    let scratch = Scratch::new("names")?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    git(&work, &["init", "-q"])?;
    commit(&work, "one")?;
    git(&work, &["tag", "-a", "-m", "release", "v1.0.0"])?;
    commit(&work, "two")?;
    git(&work, &["tag", "bun-v1.1.0"])?;
    git(&work, &["tag", "-a", "-m", "release", "v1.2.0-rc.1"])?;
    let bare = scratch.0.join("bare.git");
    git(
        &scratch.0,
        &["clone", "-q", "--bare", &url(&work), &url(&bare)],
    )?;

    let names = list_tag_names(&url(&bare))?;
    assert_eq!(names, ["bun-v1.1.0", "v1.0.0", "v1.2.0-rc.1"]);
    // `list_tags` of the same repository sees the same names.
    let tags: Vec<String> = list_tags(&url(&bare))?
        .into_iter()
        .map(|tag| tag.name)
        .collect();
    assert_eq!(tags, names);

    let empty = scratch.0.join("empty.git");
    git(&scratch.0, &["init", "-q", "--bare", &url(&empty)])?;
    assert!(list_tag_names(&url(&empty))?.is_empty());

    let Err(error) = list_tag_names(&url(&scratch.0.join("nothing-here"))) else {
        return Err("the repository does not exist".into());
    };
    assert_eq!(error.kind, GitErrorKind::Failed);
    assert!(list_tag_names("--upload-pack=touch x").is_err());
    assert!(list_tag_names("").is_err());
    Ok(())
}
