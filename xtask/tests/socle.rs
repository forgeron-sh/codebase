//! MIS-0044 acceptance checks: the `base` layer gives a README with a centred logo and badges,
//! a proprietary licence option, and a socle fit for a private repository.
//!
//! Each test runs `codebase new` from the official layers of this repository (`--policy
//! path:<repo>`) in a temporary directory, then reads what was written and, where the mission
//! says so, runs `codebase check --strict` on it. The `codebase` binary is built from the
//! current sources, as `cargo xtask shop` builds it.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const TODAY: &str = "2026-11-23";

fn repo_root() -> Result<PathBuf> {
    Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has a parent directory")?
        .to_path_buf())
}

/// The `codebase` binary, built from the current sources (or `CODEBASE_BIN`).
fn codebase_binary() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("CODEBASE_BIN") {
        return Ok(PathBuf::from(path));
    }
    let root = repo_root()?;
    let status = Command::new("cargo")
        .args(["build", "--quiet", "--locked", "--package", "codebase"])
        .current_dir(&root)
        .status()?;
    assert!(status.success(), "cargo build --package codebase failed");
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    let mut path = target.join("debug").join("codebase");
    if cfg!(windows) {
        path.set_extension("exe");
    }
    Ok(path)
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Result<Self> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "codebase-socle-{name}-{}-{}",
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

fn codebase(binary: &Path, dir: &Path, args: &[&str]) -> Result<Output> {
    Ok(Command::new(binary)
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?)
}

fn text(output: &Output) -> String {
    format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn git(dir: &Path, args: &[&str]) -> Result<()> {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    assert!(output.status.success(), "git {args:?}: {}", text(&output));
    Ok(())
}

/// `codebase new <name> --shape <shape> --policy path:<repo>`, with `answers` (TOML) when
/// given and `--defaults` otherwise. Returns the new directory.
fn new_repository(
    binary: &Path,
    scratch: &Path,
    name: &str,
    shape: &str,
    answers: Option<&str>,
    extra: &[&str],
) -> Result<PathBuf> {
    let policy = format!("path:{}", repo_root()?.to_string_lossy());
    let mut args = vec![
        "new", name, "--shape", shape, "--policy", &policy, "--today", TODAY,
    ];
    let answers_path = scratch.join(format!("{name}-answers.toml"));
    let answers_arg = answers_path.to_string_lossy().into_owned();
    match answers {
        Some(toml) => {
            fs::write(&answers_path, toml)?;
            args.extend(["--answers", &answers_arg]);
        }
        None => args.push("--defaults"),
    }
    args.extend(extra);
    let output = codebase(binary, scratch, &args)?;
    assert!(output.status.success(), "codebase new: {}", text(&output));
    Ok(scratch.join(name))
}

fn check_strict(binary: &Path, target: &Path) -> Result<()> {
    git(target, &["init", "-q"])?;
    git(target, &["add", "-A"])?;
    git(target, &["commit", "-q", "-m", "chore: initial commit"])?;
    let output = codebase(binary, target, &["check", "--strict", "--today", TODAY])?;
    assert!(
        output.status.success(),
        "codebase check --strict: {}",
        text(&output)
    );
    Ok(())
}

fn read(target: &Path, path: &str) -> Result<String> {
    fs::read_to_string(target.join(path)).map_err(|error| format!("{path}: {error}").into())
}

/// Every file of a directory, by its path with `/`, except `.git/`.
fn tree(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.file_name().is_some_and(|name| name == ".git") {
                continue;
            }
            if path.is_dir() {
                walk(base, &path, out)?;
            } else {
                let relative = path
                    .strip_prefix(base)?
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(relative, fs::read(&path)?);
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

/// The channel pinned by the `rust` layer's `rust-toolchain.toml`.
fn rust_channel() -> Result<String> {
    let toolchain = fs::read_to_string(repo_root()?.join("layers/rust/files/rust-toolchain.toml"))?;
    toolchain
        .lines()
        .find_map(|line| line.trim().strip_prefix("channel = "))
        .map(|value| value.trim_matches('"').to_owned())
        .ok_or_else(|| "rust-toolchain.toml has a channel".into())
}

/// The `<p align="center">` blocks of a README: the centred front door.
fn centred_blocks(readme: &str) -> Vec<&str> {
    readme
        .split("<p align=\"center\">")
        .skip(1)
        .filter_map(|rest| rest.split("</p>").next())
        .collect()
}

/// Objective 1 to 3, acceptance check 1: a Rust workspace gets the centred block (logo, name,
/// description, badges), the three links, the layout table, the status and the licence; the
/// logo exists; `codebase check --strict` passes.
#[test]
fn a_rust_workspace_gets_the_front_door_and_passes_check() -> Result<()> {
    let binary = codebase_binary()?;
    let scratch = Scratch::new("rust")?;
    let target = new_repository(
        &binary,
        &scratch.0,
        "demo-rust",
        "rust-workspace",
        None,
        &[],
    )?;
    let readme = read(&target, "README.md")?;

    let blocks = centred_blocks(&readme);
    assert!(
        blocks.len() >= 3,
        "logo, description and badges are centred:\n{readme}"
    );
    let logo = blocks.first().copied().unwrap_or_default();
    assert!(
        logo.contains("<img src=\"docs/assets/logo.svg\"") && logo.contains("width=\""),
        "the first centred block is the logo, with a width:\n{readme}"
    );
    assert!(
        readme.contains("<h1 align=\"center\">demo-rust</h1>"),
        "the name is centred:\n{readme}"
    );
    let badges = blocks
        .iter()
        .find(|b| b.contains("badge"))
        .copied()
        .unwrap_or_default();
    assert!(
        badges.contains(
            "https://github.com/your-org/demo-rust/actions/workflows/check.yml/badge.svg"
        ),
        "the CI badge of GitHub Actions, on the placeholder organisation:\n{readme}"
    );
    let channel = rust_channel()?;
    assert!(
        badges.contains(&format!("https://img.shields.io/badge/rust-{channel}-")),
        "the Rust badge carries the channel of rust-toolchain.toml ({channel}):\n{readme}"
    );
    assert!(
        badges.contains("https://img.shields.io/badge/licence-Apache--2.0-"),
        "the licence is written in the badge text:\n{readme}"
    );
    for link in [
        "href=\"docs/\"",
        "href=\"CONTRIBUTING.md\"",
        "href=\"SECURITY.md\"",
    ] {
        assert!(readme.contains(link), "the README links {link}:\n{readme}");
    }
    assert!(
        readme.contains("| Path |"),
        "a table of the layout:\n{readme}"
    );
    assert!(readme.contains("Status:"), "a status line:\n{readme}");
    assert!(
        readme.contains("Apache-2.0") && readme.contains("(LICENSE)"),
        "the licence and its file:\n{readme}"
    );
    assert!(!readme.contains("<script"), "no script:\n{readme}");
    assert!(!readme.contains('\r'), "LF only");

    let svg = read(&target, "docs/assets/logo.svg")?;
    assert!(svg.starts_with("<svg "), "the logo is an SVG:\n{svg}");
    assert!(
        svg.contains(">DR</text>"),
        "the mark shows the initials:\n{svg}"
    );
    assert!(
        svg.contains("<title>demo-rust</title>"),
        "the logo has a title:\n{svg}"
    );
    assert!(!svg.contains("<script"), "no script in the logo:\n{svg}");

    check_strict(&binary, &target)
}

/// Objective 3: the Rust badge is the `rust` layer's; a shape without it has none.
#[test]
fn a_shape_without_the_rust_layer_has_no_rust_badge() -> Result<()> {
    let binary = codebase_binary()?;
    let scratch = Scratch::new("simple")?;
    let target = new_repository(&binary, &scratch.0, "shop", "simple", None, &[])?;
    let readme = read(&target, "README.md")?;
    assert!(
        !readme.contains("badge/rust-"),
        "no Rust badge without the rust layer:\n{readme}"
    );
    assert!(readme.contains("badge/licence-Apache--2.0-"), "{readme}");
    let svg = read(&target, "docs/assets/logo.svg")?;
    assert!(svg.contains(">S</text>"), "one word, one initial:\n{svg}");
    check_strict(&binary, &target)
}

/// Objective 4, acceptance check 2: `licence = "Proprietary"` writes the proprietary text, the
/// holder is the organisation, `codebase check --strict` passes and no Apache or MIT text
/// remains in what the layers wrote for the project's own code.
#[test]
fn a_proprietary_licence_has_its_own_text_and_passes_check() -> Result<()> {
    let binary = codebase_binary()?;
    let scratch = Scratch::new("proprietary")?;
    let answers =
        "licence = \"Proprietary\"\ngithub_org = \"acme\"\ndescription = \"The ward of acme.\"\n";
    let target = new_repository(
        &binary,
        &scratch.0,
        "ward",
        "rust-workspace",
        Some(answers),
        &[],
    )?;
    let licence = read(&target, "LICENSE")?;
    assert!(
        licence.contains("All rights reserved") && licence.contains("acme"),
        "the proprietary text names the holder:\n{licence}"
    );
    assert!(licence.contains("2026"), "the year of creation:\n{licence}");
    let readme = read(&target, "README.md")?;
    assert!(readme.contains("badge/licence-Proprietary-"), "{readme}");
    assert!(
        readme.contains("The ward of acme."),
        "the description:\n{readme}"
    );
    assert!(
        readme.contains("https://github.com/acme/ward/actions/workflows/check.yml/badge.svg"),
        "the organisation answers the CI badge:\n{readme}"
    );
    let cargo = read(&target, "Cargo.toml")?;
    assert!(cargo.contains("license = \"Proprietary\""), "{cargo}");
    let contract = read(&target, "codebase.toml")?;
    assert!(contract.contains("default = \"Proprietary\""), "{contract}");
    // deny.toml lists the licences allowed for dependencies: that is the inbound policy, and
    // it keeps Apache-2.0 and MIT. Every other file is the project's own.
    for (path, bytes) in tree(&target)? {
        if path == "deny.toml" {
            continue;
        }
        let content = String::from_utf8_lossy(&bytes);
        for word in ["Apache", "MIT License", "\"MIT\"", "licence-MIT"] {
            assert!(
                !content.contains(word),
                "{path} still carries `{word}`:\n{content}"
            );
        }
    }
    check_strict(&binary, &target)
}

/// Constraint "every file is seeded", acceptance check 3: `--into-existing` keeps a README, a
/// LICENSE and a CI workflow byte for byte and creates the missing socle files.
#[test]
fn into_existing_keeps_the_owner_files_and_adds_the_missing_socle() -> Result<()> {
    let binary = codebase_binary()?;
    let scratch = Scratch::new("existing")?;
    let target = scratch.0.join("ward");
    let owned: [(&str, &[u8]); 3] = [
        ("README.md", b"# Ward\n\nFour lines.\nOf the owner.\n"),
        ("LICENSE", b"Copyright (c) Acme. All rights reserved.\r\n"),
        (
            ".github/workflows/check.yml",
            b"name: ward\non: push\njobs: {}\n",
        ),
    ];
    for (path, bytes) in owned {
        let full = target.join(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(full, bytes)?;
    }
    new_repository(
        &binary,
        &scratch.0,
        "ward",
        "rust-workspace",
        None,
        &["--into-existing"],
    )?;
    for (path, bytes) in owned {
        assert_eq!(
            fs::read(target.join(path))?,
            bytes,
            "{path} is kept byte for byte"
        );
    }
    for created in [
        "SECURITY.md",
        "CONTRIBUTING.md",
        "SUPPORT.md",
        "CODE_OF_CONDUCT.md",
        "docs/assets/logo.svg",
        ".github/PULL_REQUEST_TEMPLATE.md",
        ".github/ISSUE_TEMPLATE/bug.yml",
    ] {
        assert!(target.join(created).is_file(), "{created} is created");
    }
    Ok(())
}

/// Objective 5: SECURITY.md gives the contact; with `security_contact = "github"` it sends
/// reports to GitHub's private vulnerability reporting of the organisation's repository.
#[test]
fn security_md_gives_the_contact_or_private_vulnerability_reporting() -> Result<()> {
    let binary = codebase_binary()?;
    let scratch = Scratch::new("security")?;
    let placeholder = new_repository(&binary, &scratch.0, "one", "rust-workspace", None, &[])?;
    let security = read(&placeholder, "SECURITY.md")?;
    assert!(
        security.contains("Contact: security@example.invalid"),
        "the placeholder contact:\n{security}"
    );
    assert!(
        !security.contains("advisories/new"),
        "no GitHub reporting for an address:\n{security}"
    );

    let answers = "github_org = \"acme\"\nsecurity_contact = \"github\"\n";
    let github = new_repository(
        &binary,
        &scratch.0,
        "ward",
        "rust-workspace",
        Some(answers),
        &[],
    )?;
    let security = read(&github, "SECURITY.md")?;
    assert!(
        security.contains("Contact: https://github.com/acme/ward/security/advisories/new"),
        "the contact is the private reporting form of the repository:\n{security}"
    );
    assert!(
        security.contains("private vulnerability reporting"),
        "the feature is named:\n{security}"
    );
    check_strict(&binary, &github)
}

/// Objective 5: CONTRIBUTING.md is short and says how to set up, branch, commit and run
/// `codebase run check`; SUPPORT.md keeps its content.
#[test]
fn contributing_is_short_and_names_codebase_run_check() -> Result<()> {
    let binary = codebase_binary()?;
    let scratch = Scratch::new("contributing")?;
    let target = new_repository(&binary, &scratch.0, "demo", "rust-workspace", None, &[])?;
    let contributing = read(&target, "CONTRIBUTING.md")?;
    assert!(
        contributing.contains("codebase run check"),
        "{contributing}"
    );
    assert!(
        contributing.contains("Conventional Commit"),
        "{contributing}"
    );
    assert!(
        contributing.to_lowercase().contains("branch"),
        "{contributing}"
    );
    assert!(
        contributing.lines().count() <= 30,
        "CONTRIBUTING.md is short ({} lines):\n{contributing}",
        contributing.lines().count()
    );
    let support = read(&target, "SUPPORT.md")?;
    assert!(support.contains("SECURITY.md"), "{support}");
    Ok(())
}

/// Objective 2: with `logo = ""` the README has no logo image, so it never points to a file
/// the owner chose not to have.
#[test]
fn an_empty_logo_answer_leaves_no_image_in_the_readme() -> Result<()> {
    let binary = codebase_binary()?;
    let scratch = Scratch::new("nologo")?;
    let target = new_repository(
        &binary,
        &scratch.0,
        "demo",
        "rust-workspace",
        Some("logo = \"\"\n"),
        &[],
    )?;
    let readme = read(&target, "README.md")?;
    assert!(!readme.contains("logo.svg"), "{readme}");
    assert!(
        readme.contains("<h1 align=\"center\">demo</h1>"),
        "{readme}"
    );
    Ok(())
}

/// The Rust badge reads the toolchain of the layer: the hidden answer `rust_toolchain` of the
/// `rust` layer is the channel of its `rust-toolchain.toml`, so the two cannot drift.
#[test]
fn the_rust_toolchain_answer_is_the_channel_of_rust_toolchain_toml() -> Result<()> {
    let layer = fs::read_to_string(repo_root()?.join("layers/rust/layer.toml"))?;
    let channel = rust_channel()?;
    let question = layer
        .split("[[question]]")
        .find(|block| block.contains("id = \"rust_toolchain\""))
        .ok_or("the rust layer declares the question rust_toolchain")?;
    assert!(
        question.contains(&format!("default = \"{channel}\"")),
        "the default is {channel}:\n{question}"
    );
    assert!(question.contains("ask = false"), "never asked:\n{question}");
    Ok(())
}
