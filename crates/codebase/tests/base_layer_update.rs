//! MIS-0048: the layer `base` is released as 1.1.0, and a repository made from
//! base 1.0.0 (before MIS-0044) updates to it. MIS-0053 released 1.2.0 (`check.yml` runs the
//! workflow `check` as checks when the layer `rust` is there): the tests that follow the tree
//! name its version, and the last tests update from 1.1.0 (`tests/fixtures/update/base-1.1.0/`
//! holds the `layer.toml` and the workflow template of 1.1.0). MIS-0045 released 1.3.0
//! (`check.yml` installs `codebase` first, from the question `codebase_install`): the tests that
//! follow the tree named 1.3.0, and the last test updates a repository read from
//! `gh:forgeron-sh/codebase@v1.2.0` (`tests/fixtures/update/base-1.2.0/`) to the tree's tag.
//! MIS-0059 released 1.4.0 (the install step reads the two spellings of `sha256sum`, the
//! checkout is pinned by its commit). MIS-0091 released 1.5.0 (three rules: `max-file-size`,
//! `no-conflict-markers`, `no-private-key`, and no change to the files): the tests that follow
//! the tree name 1.5.0. MIS-0110 released 1.6.0 (the install step of the Rust toolchain before the
//! parallel tasks of `check.yml`): the tests name 1.6.0, and the last tests update a Rust
//! repository from 1.5.0 (the tree with that step taken out of the template).
//! `tests/fixtures/update/base-1.0.0/` holds the
//! `layer.toml` and `files/` of `layers/base` at daa7b16^, the last commit with base 1.0.0;
//! its rules and migrations are those of the tree, which MIS-0044 did not change.
//!
//! The update asks or defaults the questions that are new (`description`, `github_org`,
//! `logo`), keeps every seeded file the owner has (`README.md` edited, `LICENSE`, `SECURITY.md`,
//! `CONTRIBUTING.md`), creates the logo, and does not fail on the `owner` answer that 1.0.0
//! asked and 1.1.0 no longer asks.

mod support;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use support::update::{TODAY, stage_all};
use support::{Scratch, Test, code, codebase, err, git, init_repository, out, repo_root};

/// The tag of the release of the tree, whatever version its `layer.toml` says.
const RELEASE: &str = "v1.6.0";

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

/// The version of the layer `base` of the tree.
fn tree_version() -> Result<String, Box<dyn Error>> {
    let layer: toml::Table =
        fs::read_to_string(repo_root().join("layers/base/layer.toml"))?.parse()?;
    Ok(layer
        .get("version")
        .and_then(toml::Value::as_str)
        .ok_or("layers/base/layer.toml has no version")?
        .to_owned())
}

/// A policy repository with `base`, `rust` and the shapes of the tree. `v1.0.0` has base 1.0.0
/// (the fixture's `layer.toml` and `files/` in place of the tree's, no `CHANGELOG.md`),
/// [`RELEASE`] the layers of the tree.
fn policy_repository(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let repo = scratch.0.join("policy");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    for version in ["v1.0.0", RELEASE] {
        for dir in ["layers", "shapes"] {
            if repo.join(dir).exists() {
                fs::remove_dir_all(repo.join(dir))?;
            }
        }
        for layer in ["base", "rust"] {
            copy_dir(
                &repo_root().join("layers").join(layer),
                &repo.join("layers").join(layer),
            )?;
        }
        copy_dir(&repo_root().join("shapes"), &repo.join("shapes"))?;
        if version == "v1.0.0" {
            let base = repo.join("layers/base");
            fs::remove_dir_all(base.join("files"))?;
            fs::remove_file(base.join("layer.toml"))?;
            let changelog = base.join("CHANGELOG.md");
            if changelog.exists() {
                fs::remove_file(changelog)?;
            }
            copy_dir(&repo_root().join("tests/fixtures/update/base-1.0.0"), &base)?;
        }
        stage_all(&repo)?;
        git(
            &repo,
            &["commit", "-q", "-m", &format!("release {version}")],
        )?;
        git(&repo, &["tag", version])?;
    }
    Ok(repo)
}

fn answers(dir: &Path) -> Result<toml::Table, Box<dyn Error>> {
    Ok(fs::read_to_string(dir.join(".codebase/answers.toml"))?.parse::<toml::Table>()?)
}

/// The answer `id` of the layer `base` in `.codebase/answers.toml`, wherever the file puts the
/// answers of a layer (a table `[answers]` or `[layers.base.answers]`).
fn answer(table: &toml::Table, id: &str) -> Option<String> {
    let direct = table
        .get("answers")
        .and_then(|answers| answers.get(id))
        .and_then(toml::Value::as_str);
    let layered = table
        .get("layers")
        .and_then(|layers| layers.get("base"))
        .and_then(|base| base.get("answers"))
        .and_then(|answers| answers.get(id))
        .and_then(toml::Value::as_str);
    direct.or(layered).map(str::to_owned)
}

/// The seeded files a test compares byte for byte before and after the update, and whether
/// 1.1.0 changed their render for the answers of the test (the Apache-2.0 `LICENSE` and
/// `CODE_OF_CONDUCT.md` are the same in both versions).
const SEEDED: [(&str, bool); 5] = [
    ("README.md", true),
    ("SECURITY.md", true),
    ("CONTRIBUTING.md", true),
    ("LICENSE", false),
    ("CODE_OF_CONDUCT.md", false),
];

#[test]
fn the_tree_releases_base_1_6_0_with_a_changelog() -> Test {
    assert_eq!(tree_version()?, "1.6.0");
    let changelog = fs::read_to_string(repo_root().join("layers/base/CHANGELOG.md"))?;
    assert!(
        changelog.starts_with("# Changelog of the layer base\n"),
        "{changelog}"
    );
    assert!(changelog.contains("\n## 1.6.0\n"), "{changelog}");
    // MIS-0110: the entry names the step, the race it prevents, the rustup it needs and what
    // `codebase update` does to a `check.yml` patched by hand with such a step.
    let entry = changelog
        .split("\n## 1.6.0\n")
        .nth(1)
        .and_then(|rest| rest.split("\n## 1.5.0\n").next())
        .ok_or("the 1.6.0 entry")?;
    assert!(entry.contains("`rustup toolchain install`"), "{entry}");
    assert!(entry.contains("race"), "{entry}");
    assert!(entry.contains("rustup >= 1.28.0"), "{entry}");
    assert!(entry.contains("patched by hand"), "{entry}");
    assert!(changelog.contains("\n## 1.5.0\n"), "{changelog}");
    for rule in ["max-file-size", "no-conflict-markers", "no-private-key"] {
        assert!(
            changelog.contains(&format!("`{rule}`")),
            "1.5.0 names the rule {rule}: {changelog}"
        );
    }
    assert!(changelog.contains("\n## 1.4.0\n"), "{changelog}");
    assert!(changelog.contains("\n## 1.3.0\n"), "{changelog}");
    assert!(
        changelog.contains("actions/checkout@11bd71901bbe5b1630ceea73d27597364c9af683"),
        "1.4.0 names the commit of the checkout: {changelog}"
    );
    assert!(
        changelog.contains("sha256sum -b"),
        "1.4.0 says the install step reads `sha256sum -b`: {changelog}"
    );
    assert!(changelog.contains("\n## 1.2.0\n"), "{changelog}");
    assert!(changelog.contains("\n## 1.1.0\n"), "{changelog}");
    assert!(changelog.contains("\n## 1.0.0\n"), "{changelog}");
    assert!(changelog.contains("checks: write"), "{changelog}");
    assert!(changelog.contains("`codebase_install`"), "{changelog}");
    assert!(
        changelog.contains("`owner`"),
        "the changelog says what happens to owner"
    );
    Ok(())
}

#[test]
fn new_prints_base_1_6_0() -> Test {
    let scratch = Scratch::new("base-release-new")?;
    let policy = format!("path:{}", repo_root().to_string_lossy());
    let output = codebase(
        &scratch.0,
        &[
            "new",
            "demo",
            "--shape",
            "simple",
            "--policy",
            &policy,
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let printed = format!("{}{}", out(&output), err(&output));
    assert!(printed.contains("base@1.6.0"), "{printed}");
    Ok(())
}

#[test]
fn update_from_base_1_0_0_keeps_the_owners_files_and_adds_the_logo_and_the_answers() -> Test {
    let scratch = Scratch::new("base-release-update")?;
    let repo = policy_repository(&scratch)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let source = format!("git:{}@v1.0.0", repo.to_string_lossy());
    let output = codebase(
        &work,
        &[
            "new",
            "demo",
            "--shape",
            "rust-workspace",
            "--policy",
            &source,
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let made = format!("{}{}", out(&output), err(&output));
    assert!(made.contains("base@1.0.0"), "{made}");
    let dir = work.join("demo");
    init_repository(&dir)?;

    // Made at 1.0.0: `owner` was asked and recorded, the new questions and the logo are not.
    let before = answers(&dir)?;
    assert_eq!(
        answer(&before, "owner").as_deref(),
        Some("@your-org/maintainers")
    );
    for id in ["description", "github_org", "logo"] {
        assert!(answer(&before, id).is_none(), "{id} is new in 1.1.0");
    }
    assert!(!dir.join("docs/assets/logo.svg").exists());

    // The owner wrote their own README.
    let readme = fs::read_to_string(dir.join("README.md"))? + "\nOur own words.\n";
    fs::write(dir.join("README.md"), &readme)?;
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "docs: our own words"])?;
    let mut seeded = Vec::new();
    for (path, changed) in SEEDED {
        seeded.push((path, changed, fs::read(dir.join(path))?));
    }

    let output = codebase(
        &dir,
        &[
            "update",
            "--to",
            &format!("base@{RELEASE}"),
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    let listing = out(&output);
    assert_eq!(code(&output), 0, "update: {listing}\n{}", err(&output));

    // Nothing the owner has is rewritten, and the listing names the seeded files that changed
    // upstream, and only those.
    for (path, changed, bytes) in &seeded {
        assert_eq!(&fs::read(dir.join(path))?, bytes, "{path} is the owner's");
        assert_eq!(
            listing.contains(&format!("kept      {path} (seeded: yours since creation)")),
            *changed,
            "{path}: {listing}"
        );
    }
    // The logo is new in 1.1.0: it is created.
    let logo = fs::read_to_string(dir.join("docs/assets/logo.svg"))?;
    assert!(logo.contains("<svg"), "{logo}");
    assert!(
        listing.contains("created   docs/assets/logo.svg (new in base 1.6.0)"),
        "{listing}"
    );
    assert!(listing.contains("base 1.0.0 → 1.6.0"), "{listing}");

    // The answers get the new questions, with their defaults, and keep `owner`.
    let after = answers(&dir)?;
    assert_eq!(
        answer(&after, "description").as_deref(),
        Some("One sentence that says what demo is for.")
    );
    assert_eq!(answer(&after, "github_org").as_deref(), Some("your-org"));
    assert_eq!(
        answer(&after, "logo").as_deref(),
        Some("docs/assets/logo.svg")
    );
    assert_eq!(
        answer(&after, "owner").as_deref(),
        Some("@your-org/maintainers")
    );
    let lock = fs::read_to_string(dir.join("codebase.lock"))?;
    assert!(lock.contains("version = \"1.6.0\""), "{lock}");

    // The update is finished: nothing is pending, and nothing else is newer.
    let output = codebase(&dir, &["check-update"])?;
    assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
    Ok(())
}

#[test]
fn update_from_base_1_0_0_takes_the_new_answers_from_a_file() -> Test {
    let scratch = Scratch::new("base-release-answers")?;
    let repo = policy_repository(&scratch)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let source = format!("git:{}@v1.0.0", repo.to_string_lossy());
    let output = codebase(
        &work,
        &[
            "new",
            "demo",
            "--shape",
            "rust-workspace",
            "--policy",
            &source,
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let dir = work.join("demo");
    init_repository(&dir)?;
    let file = scratch.0.join("answers.toml");
    fs::write(
        &file,
        "description = \"The shop of Acme.\"\ngithub_org = \"acme\"\n",
    )?;
    let output = codebase(
        &dir,
        &[
            "update",
            "--to",
            &format!("base@{RELEASE}"),
            "--answers",
            &file.to_string_lossy(),
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(
        code(&output),
        0,
        "update: {}\n{}",
        out(&output),
        err(&output)
    );
    let after = answers(&dir)?;
    assert_eq!(
        answer(&after, "description").as_deref(),
        Some("The shop of Acme.")
    );
    assert_eq!(answer(&after, "github_org").as_deref(), Some("acme"));
    Ok(())
}

// ----- from base 1.1.0 (MIS-0053) -----

const OLD_TAG: &str = "v1.1.0";

/// A policy repository: `v1.1.0` is the tree with the `layer.toml` and the workflow template of
/// base 1.1.0 laid over `layers/base` (and no changelog), [`RELEASE`] the tree. The tags are
/// release tags, so that a layer the test does not name is found at its latest.
fn policy_from_1_1_0(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let repo = scratch.0.join("policy-1-1-0");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    for tag in [OLD_TAG, RELEASE] {
        for dir in ["layers", "shapes"] {
            if repo.join(dir).exists() {
                fs::remove_dir_all(repo.join(dir))?;
            }
            copy_dir(&repo_root().join(dir), &repo.join(dir))?;
        }
        if tag == OLD_TAG {
            let base = repo.join("layers/base");
            copy_dir(&repo_root().join("tests/fixtures/update/base-1.1.0"), &base)?;
            fs::remove_file(base.join("CHANGELOG.md"))?;
        }
        stage_all(&repo)?;
        git(&repo, &["commit", "-q", "-m", &format!("release {tag}")])?;
        git(&repo, &["tag", tag])?;
    }
    Ok(repo)
}

fn simple_at_1_1_0(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let repo = policy_from_1_1_0(scratch)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let source = format!("git:{}@{OLD_TAG}", repo.to_string_lossy());
    let output = codebase(
        &work,
        &[
            "new",
            "demo",
            "--shape",
            "simple",
            "--policy",
            &source,
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let made = format!("{}{}", out(&output), err(&output));
    assert!(made.contains("base@1.1.0"), "{made}");
    let dir = work.join("demo");
    init_repository(&dir)?;
    Ok(dir)
}

fn update_base(dir: &Path) -> Result<std::process::Output, Box<dyn Error>> {
    codebase(
        dir,
        &[
            "update",
            "--to",
            &format!("base@{RELEASE}"),
            "--defaults",
            "--today",
            TODAY,
        ],
    )
}

/// Without the layer `rust`, 1.2.0 left `check.yml` as 1.1.0 wrote it; 1.3.0 replaces the
/// comment above `codebase check --strict` with the step `Install codebase`, 1.4.0 pins the
/// checkout by its commit, and nothing else changes. The policy is a `git:` source, which pins no release: the step is the one that fails.
#[test]
fn update_from_base_1_1_0_without_rust_adds_only_the_install_step() -> Test {
    let scratch = Scratch::new("base-1-2-update-plain")?;
    let dir = simple_at_1_1_0(&scratch)?;
    let workflow = dir.join(".github/workflows/check.yml");
    let before = fs::read(&workflow)?;
    let output = update_base(&dir)?;
    let listing = out(&output);
    assert_eq!(code(&output), 0, "update: {listing}\n{}", err(&output));
    assert!(listing.contains("base 1.1.0 → 1.6.0"), "{listing}");
    assert!(
        listing.contains("updated   .github/workflows/check.yml (no local changes)"),
        "{listing}"
    );
    let after = fs::read_to_string(&workflow)?;
    let golden = fs::read_to_string(repo_root().join("tests/golden/ci/check-without-rust.yml"))?;
    assert_eq!(after.replace("\r\n", "\n"), golden.replace("\r\n", "\n"));
    // Line by line: the old comment is gone, the step is new, the rest is as 1.1.0 wrote it.
    let before = String::from_utf8(before)?;
    let old_comment = [
        "      # `codebase` must be on the PATH of the runner: install it from the source your",
        "      # organisation distributes it from, then this step runs the contract.",
    ];
    // Since 1.4.0 the checkout is pinned by its commit (MIS-0059): that line changes too.
    let pinned = "      - uses: actions/checkout@11bd71901bbe5b1630ceea73d27597364c9af683 # v4.2.2";
    let kept_before: Vec<&str> = before
        .lines()
        .filter(|line| !old_comment.contains(line))
        .map(|line| {
            if line == "      - uses: actions/checkout@v4.2.2" {
                pinned
            } else {
                line
            }
        })
        .collect();
    let step_start = after
        .lines()
        .position(|line| line.starts_with("      # No layer is read from a release tag"))
        .ok_or("no install step")?;
    let step_end = after
        .lines()
        .position(|line| line == "      - run: codebase check --strict")
        .ok_or("no check")?;
    let kept_after: Vec<&str> = after
        .lines()
        .enumerate()
        .filter(|(index, _)| *index < step_start || *index >= step_end)
        .map(|(_, line)| line)
        .collect();
    assert_eq!(kept_after, kept_before, "only the install step changed");
    assert!(!after.contains("codebase run") && !after.contains("checks: write"));
    let output = codebase(&dir, &["check-update"])?;
    assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
    Ok(())
}

#[test]
fn a_local_change_of_the_managed_workflow_is_merged_with_the_new_one() -> Test {
    let scratch = Scratch::new("base-1-2-update-local")?;
    let policy = policy_from_1_1_0(&scratch)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let source = format!("git:{}@{OLD_TAG}", policy.to_string_lossy());
    let output = codebase(
        &work,
        &[
            "new",
            "demo",
            "--shape",
            "rust-workspace",
            "--policy",
            &source,
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let dir = work.join("demo");
    init_repository(&dir)?;
    // A change far from the lines 1.2.0 adds: a comment at the top of the file.
    let path = dir.join(".github/workflows/check.yml");
    let text = fs::read_to_string(&path)?;
    fs::write(&path, format!("# our runner policy\n{text}"))?;
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "ci: a comment"])?;
    let output = update_base(&dir)?;
    let listing = out(&output);
    assert_eq!(code(&output), 0, "update: {listing}\n{}", err(&output));
    assert!(
        listing.contains("merged    .github/workflows/check.yml (local + upstream, no conflict)"),
        "{listing}"
    );
    let after = fs::read_to_string(&path)?;
    assert!(after.starts_with("# our runner policy\n"), "{after}");
    assert!(after.contains("checks: write"), "{after}");
    assert!(after.contains("- name: Install codebase"), "{after}");
    assert!(
        after.contains("codebase run check --report-md \"$GITHUB_STEP_SUMMARY\" --checks github"),
        "{after}"
    );
    Ok(())
}

// ----- from base 1.2.0, read from a release tag (MIS-0045) -----

/// A directory that stands for `https://github.com/`: `forgeron-sh/codebase.git` has the tag
/// `v1.2.0` (the tree with the `layer.toml` and the workflow template of base 1.2.0, no
/// changelog) and [`RELEASE`] (the tree).
fn github_from_1_2_0(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let github = scratch.0.join("github");
    let repo = github.join("forgeron-sh/codebase.git");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    for tag in ["v1.2.0", RELEASE] {
        for dir in ["layers", "shapes"] {
            if repo.join(dir).exists() {
                fs::remove_dir_all(repo.join(dir))?;
            }
            copy_dir(&repo_root().join(dir), &repo.join(dir))?;
        }
        if tag == "v1.2.0" {
            let base = repo.join("layers/base");
            copy_dir(&repo_root().join("tests/fixtures/update/base-1.2.0"), &base)?;
            fs::remove_file(base.join("CHANGELOG.md"))?;
        }
        stage_all(&repo)?;
        git(&repo, &["commit", "-q", "-m", &format!("release {tag}")])?;
        git(&repo, &["tag", tag])?;
    }
    Ok(github)
}

/// `codebase` with `https://github.com/` read from the directory `github`.
fn codebase_gh(
    dir: &Path,
    github: &Path,
    args: &[&str],
) -> Result<std::process::Output, Box<dyn Error>> {
    let base = github.to_string_lossy().replace('\\', "/");
    Ok(std::process::Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_COUNT", "1")
        .env(
            "GIT_CONFIG_KEY_0",
            format!("url.{}/.insteadOf", base.trim_end_matches('/')),
        )
        .env("GIT_CONFIG_VALUE_0", "https://github.com/")
        .stdin(std::process::Stdio::null())
        .output()?)
}

/// The version that the install step pins follows the tag the layers are read at: a repository
/// made at `@v1.2.0` (no step) gets the step of [`RELEASE`] when `base` is updated to it.
#[test]
fn update_from_base_1_2_0_of_a_release_tag_installs_the_new_tag() -> Test {
    let scratch = Scratch::new("base-1-3-update-gh")?;
    let github = github_from_1_2_0(&scratch)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let output = codebase_gh(
        &work,
        &github,
        &[
            "new",
            "demo",
            "--shape",
            "rust-workspace",
            "--policy",
            "gh:forgeron-sh/codebase@v1.2.0",
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}\n{}", out(&output), err(&output));
    let made = format!("{}{}", out(&output), err(&output));
    assert!(made.contains("base@1.2.0"), "{made}");
    let dir = work.join("demo");
    init_repository(&dir)?;
    let workflow = dir.join(".github/workflows/check.yml");
    let before = fs::read_to_string(&workflow)?;
    assert!(!before.contains("Install codebase"), "{before}");
    assert!(
        before.contains("must be on the PATH of the runner"),
        "{before}"
    );
    assert!(answer(&answers(&dir)?, "codebase_install").is_none());

    let output = codebase_gh(
        &dir,
        &github,
        &[
            "update",
            "--to",
            &format!("base@{RELEASE}"),
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    let listing = out(&output);
    assert_eq!(code(&output), 0, "update: {listing}\n{}", err(&output));
    assert!(listing.contains("base 1.2.0 → 1.6.0"), "{listing}");
    assert!(
        listing.contains("updated   .github/workflows/check.yml (no local changes)"),
        "{listing}"
    );
    // The file is the one `new` writes at the release tag, with that tag pinned.
    let after = fs::read_to_string(&workflow)?.replace("\r\n", "\n");
    let golden = fs::read_to_string(repo_root().join("tests/golden/ci/check-from-release.yml"))?
        .replace("\r\n", "\n")
        .replace(
            "CODEBASE_VERSION: \"v9.9.9\"",
            &format!("CODEBASE_VERSION: \"{RELEASE}\""),
        );
    assert_eq!(after, golden);
    assert!(
        after.contains(&format!("CODEBASE_VERSION: \"{RELEASE}\"")),
        "{after}"
    );
    assert_eq!(
        answer(&answers(&dir)?, "codebase_install").as_deref(),
        Some("release")
    );
    let contract = fs::read_to_string(dir.join("codebase.toml"))?;
    assert!(
        contract.contains(&format!("gh:forgeron-sh/codebase//layers/base@{RELEASE}")),
        "{contract}"
    );
    Ok(())
}

// ----- from base 1.5.0: the step that installs the Rust toolchain (MIS-0110) -----

const TOOLCHAIN_STEP_FIRST_LINE: &str =
    "      # On a fresh runner the toolchain of `rust-toolchain.toml` is not installed";
const AFTER_STEP: &str = "      # The workflow `check` of the layer `rust` as checks";

/// The step of the template of the tree, comments included, as the file has it.
fn toolchain_step(template: &str) -> Result<String, Box<dyn Error>> {
    let start = template
        .find(TOOLCHAIN_STEP_FIRST_LINE)
        .ok_or("the template has no toolchain step")?;
    let end = template.find(AFTER_STEP).ok_or("no step after it")?;
    Ok(template[start..end].to_owned())
}

/// A policy repository: `v1.5.0` is the tree with base 1.5.0, that is the template without the
/// toolchain step and the version 1.5.0 (nothing else of 1.6.0 changed a file), [`RELEASE`] the
/// tree.
fn policy_from_1_5_0(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let repo = scratch.0.join("policy-1-5-0");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    for tag in ["v1.5.0", RELEASE] {
        for dir in ["layers", "shapes"] {
            if repo.join(dir).exists() {
                fs::remove_dir_all(repo.join(dir))?;
            }
            copy_dir(&repo_root().join(dir), &repo.join(dir))?;
        }
        if tag == "v1.5.0" {
            let base = repo.join("layers/base");
            let template = base.join("files/.github/workflows/check.yml.j2");
            let text = fs::read_to_string(&template)?;
            let step = toolchain_step(&text)?;
            let old = text.replace(&step, "");
            assert_ne!(old, text, "the step is taken out");
            fs::write(&template, old)?;
            let layer = fs::read_to_string(base.join("layer.toml"))?;
            let layer = layer.replacen("version = \"1.6.0\"", "version = \"1.5.0\"", 1);
            fs::write(base.join("layer.toml"), layer)?;
        }
        stage_all(&repo)?;
        git(&repo, &["commit", "-q", "-m", &format!("release {tag}")])?;
        git(&repo, &["tag", tag])?;
    }
    Ok(repo)
}

/// A Rust repository made at base 1.5.0, committed, with its `check.yml`.
fn rust_repository_at_1_5_0(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let policy = policy_from_1_5_0(scratch)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let source = format!("git:{}@v1.5.0", policy.to_string_lossy());
    let output = codebase(
        &work,
        &[
            "new",
            "demo",
            "--shape",
            "rust-workspace",
            "--policy",
            &source,
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let made = format!("{}{}", out(&output), err(&output));
    assert!(made.contains("base@1.5.0"), "{made}");
    let dir = work.join("demo");
    init_repository(&dir)?;
    let workflow = fs::read_to_string(dir.join(".github/workflows/check.yml"))?;
    assert!(
        !workflow.contains("rustup"),
        "1.5.0 has no step: {workflow}"
    );
    Ok(dir)
}

/// The step of a workflow file: the number of lines whose `run` installs the toolchain.
fn toolchain_runs(workflow: &str) -> usize {
    workflow
        .lines()
        .filter(|line| line.trim() == "run: rustup toolchain install")
        .count()
}

/// Adds `step` to the committed `check.yml` where 1.6.0 puts its own, and commits it.
fn patch_by_hand(dir: &Path, step: &str) -> Test {
    let path = dir.join(".github/workflows/check.yml");
    let text = fs::read_to_string(&path)?;
    let patched = text.replacen(AFTER_STEP, &format!("{step}{AFTER_STEP}"), 1);
    assert_ne!(patched, text, "the hand-written step is added");
    fs::write(&path, patched)?;
    stage_all(dir)?;
    git(
        dir,
        &["commit", "-q", "-m", "ci: install the toolchain once"],
    )?;
    Ok(())
}

#[test]
fn update_from_base_1_5_0_adds_the_toolchain_step_to_a_rust_repository() -> Test {
    let scratch = Scratch::new("base-1-6-update-plain")?;
    let dir = rust_repository_at_1_5_0(&scratch)?;
    let output = update_base(&dir)?;
    let listing = out(&output);
    assert_eq!(code(&output), 0, "update: {listing}\n{}", err(&output));
    assert!(listing.contains("base 1.5.0 → 1.6.0"), "{listing}");
    assert!(
        listing.contains("updated   .github/workflows/check.yml (no local changes)"),
        "{listing}"
    );
    let after = fs::read_to_string(dir.join(".github/workflows/check.yml"))?;
    assert_eq!(toolchain_runs(&after), 1, "{after}");
    let install = after.find("run: rustup toolchain install").ok_or("step")?;
    let tasks = after.find("- run: codebase run check").ok_or("tasks")?;
    assert!(install < tasks, "{after}");
    let output = codebase(&dir, &["check-update"])?;
    assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
    Ok(())
}

#[test]
fn update_from_base_1_5_0_without_rust_leaves_check_yml_as_it_was() -> Test {
    let scratch = Scratch::new("base-1-6-update-no-rust")?;
    let policy = policy_from_1_5_0(&scratch)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let source = format!("git:{}@v1.5.0", policy.to_string_lossy());
    let output = codebase(
        &work,
        &[
            "new",
            "demo",
            "--shape",
            "simple",
            "--policy",
            &source,
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let dir = work.join("demo");
    init_repository(&dir)?;
    let workflow = dir.join(".github/workflows/check.yml");
    let before = fs::read(&workflow)?;
    let output = update_base(&dir)?;
    let listing = out(&output);
    assert_eq!(code(&output), 0, "update: {listing}\n{}", err(&output));
    assert_eq!(fs::read(&workflow)?, before, "{listing}");
    assert!(!listing.contains("check.yml"), "{listing}");
    Ok(())
}

/// The minifactory case: the same step, written by hand where 1.6.0 puts it. Both sides added
/// the same lines at the same place: the merge is clean, the step is there once, and the file is
/// the one `codebase new` writes at 1.6.0. `check.yml` is not in the listing: nothing changes in
/// the file, so there is nothing to say about it.
#[test]
fn a_step_added_by_hand_with_the_same_text_is_merged_and_appears_once() -> Test {
    let scratch = Scratch::new("base-1-6-update-same")?;
    let dir = rust_repository_at_1_5_0(&scratch)?;
    let template =
        fs::read_to_string(repo_root().join("layers/base/files/.github/workflows/check.yml.j2"))?;
    patch_by_hand(&dir, &toolchain_step(&template)?)?;
    let output = update_base(&dir)?;
    let listing = out(&output);
    assert_eq!(code(&output), 0, "update: {listing}\n{}", err(&output));
    assert!(listing.contains("base 1.5.0 → 1.6.0"), "{listing}");
    assert!(listing.contains("Updated, no conflict."), "{listing}");
    assert!(!listing.contains("conflict  "), "{listing}");
    assert!(!listing.contains("check.yml"), "{listing}");
    let after = fs::read_to_string(dir.join(".github/workflows/check.yml"))?;
    assert_eq!(toolchain_runs(&after), 1, "{after}");
    assert!(!after.contains("<<<<<<<"), "{after}");
    let golden = fs::read_to_string(repo_root().join("tests/golden/ci/check-with-rust.yml"))?;
    assert_eq!(after.replace("\r\n", "\n"), golden.replace("\r\n", "\n"));
    assert!(!dir.join(".codebase/update").exists(), "nothing is pending");
    let output = codebase(&dir, &["check-update"])?;
    assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
    Ok(())
}

/// Another step added by hand where 1.6.0 puts its own: both sides changed the same place, so the
/// merge conflicts (exit 1). The file keeps both, between markers (`<<<<<<< yours` the hand-written
/// step, `=======`, the step of 1.6.0, `>>>>>>> upstream base@1.6.0`) and the update stays pending:
/// `--abort` gives the file back as committed, and keeping both steps then `--continue` finishes.
#[test]
fn a_different_step_added_by_hand_at_the_same_place_conflicts_with_markers() -> Test {
    let scratch = Scratch::new("base-1-6-update-other")?;
    let dir = rust_repository_at_1_5_0(&scratch)?;
    let hand = "      - name: Show the toolchain\n        run: rustup show\n";
    patch_by_hand(&dir, hand)?;
    let path = dir.join(".github/workflows/check.yml");
    let committed = fs::read_to_string(&path)?;
    let template =
        fs::read_to_string(repo_root().join("layers/base/files/.github/workflows/check.yml.j2"))?;
    let upstream = toolchain_step(&template)?;

    let output = update_base(&dir)?;
    let listing = out(&output);
    assert_eq!(code(&output), 1, "update: {listing}\n{}", err(&output));
    assert!(
        listing.contains("conflict  .github/workflows/check.yml (both changed lines "),
        "{listing}"
    );
    assert!(listing.contains("1 conflict."), "{listing}");
    let stopped = fs::read_to_string(&path)?;
    let marked = format!(
        "<<<<<<< yours\n{hand}=======\n{upstream}>>>>>>> upstream base@1.6.0\n{AFTER_STEP}"
    );
    assert!(stopped.contains(&marked), "{stopped}");
    assert_eq!(stopped.matches("<<<<<<<").count(), 1, "{stopped}");
    assert!(
        dir.join(".codebase/update").exists(),
        "the update is pending"
    );

    // Undo: the file is the committed one.
    let output = codebase(&dir, &["update", "--abort"])?;
    assert_eq!(
        code(&output),
        0,
        "abort: {}\n{}",
        out(&output),
        err(&output)
    );
    assert_eq!(fs::read_to_string(&path)?, committed);
    assert!(!dir.join(".codebase/update").exists());

    // Resolve: keep both steps, then continue.
    let output = update_base(&dir)?;
    assert_eq!(
        code(&output),
        1,
        "update: {}\n{}",
        out(&output),
        err(&output)
    );
    let stopped = fs::read_to_string(&path)?;
    let both = stopped
        .replace("<<<<<<< yours\n", "")
        .replace("=======\n", "")
        .replace(">>>>>>> upstream base@1.6.0\n", "");
    fs::write(&path, &both)?;
    let output = codebase(&dir, &["update", "--continue", "--today", TODAY])?;
    assert_eq!(
        code(&output),
        0,
        "continue: {}\n{}",
        out(&output),
        err(&output)
    );
    let after = fs::read_to_string(&path)?;
    assert_eq!(after, both);
    assert_eq!(toolchain_runs(&after), 1, "{after}");
    assert!(after.contains("run: rustup show"), "{after}");
    Ok(())
}
