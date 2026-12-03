//! Milestone J2 acceptance check (MIS-0007): `codebase new` from each shape of the official
//! layers (`simple`, `rust-workspace`, `polyglot-monorepo`) yields a repository that passes
//! `codebase check`, with no warning at all, and that `codebase add` can extend.
//!
//! The test runs on Linux, macOS and Windows in CI: temporary directories only, no shell, no
//! symlink, and the generated files are compared byte for byte between two runs.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use support::{
    Scratch, Test, code, codebase, err, generated, git, init_repository, out, repo_root, tree,
};

/// The files every shape generates (design/04 section 3 and the mission contract).
const BASE_FILES: &[&str] = &[
    "README.md",
    "CONTRIBUTING.md",
    "SECURITY.md",
    "CODE_OF_CONDUCT.md",
    "LICENSE",
    "SUPPORT.md",
    "AGENTS.md",
    "CLAUDE.md",
    ".editorconfig",
    ".gitattributes",
    ".gitignore",
    ".github/CODEOWNERS",
    ".github/PULL_REQUEST_TEMPLATE.md",
    ".github/ISSUE_TEMPLATE/bug.yml",
    ".github/ISSUE_TEMPLATE/feature.yml",
    ".github/workflows/check.yml",
    "codebase.toml",
];

/// (shape, the layers it uses, files it adds to the base ones)
const SHAPES: &[(&str, &[&str], &[&str])] = &[
    ("simple", &["base", "ts"], &["package.json"]),
    (
        "rust-workspace",
        &["base", "rust"],
        &["Cargo.toml", "rust-toolchain.toml", "deny.toml"],
    ),
    (
        "polyglot-monorepo",
        &["base", "ts", "rust"],
        &[
            "package.json",
            "Cargo.toml",
            "rust-toolchain.toml",
            "deny.toml",
        ],
    ),
];

fn policy() -> String {
    format!("path:{}", repo_root().to_string_lossy())
}

fn new_in(scratch: &Path, name: &str, shape: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let policy = policy();
    let output = codebase(
        scratch,
        &[
            "new",
            name,
            "--shape",
            shape,
            "--policy",
            &policy,
            "--defaults",
            "--today",
            "2026-11-23",
        ],
    )?;
    assert_eq!(
        code(&output),
        0,
        "new {shape}: stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    Ok(scratch.join(name))
}

fn check_strict(target: &Path) -> Test {
    let check = codebase(target, &["check", "--strict", "--today", "2026-11-23"])?;
    assert_eq!(
        code(&check),
        0,
        "check --strict: stdout: {}\nstderr: {}",
        out(&check),
        err(&check)
    );
    Ok(())
}

#[test]
fn new_from_each_shape_passes_check_with_no_warning() -> Test {
    for (shape, _, extra) in SHAPES {
        let scratch = Scratch::new(shape)?;
        let target = new_in(&scratch.0, "demo", shape)?;
        let files = tree(&target)?;
        for needed in BASE_FILES.iter().chain(extra.iter()) {
            assert!(
                files.contains_key(*needed),
                "{shape}: {needed} is generated"
            );
        }
        init_repository(&target)?;
        check_strict(&target)?;
    }
    Ok(())
}

#[test]
fn claude_md_is_a_real_file_with_the_alias_and_files_are_lf_only() -> Test {
    let scratch = Scratch::new("alias")?;
    let target = new_in(&scratch.0, "demo", "simple")?;
    let claude = target.join("CLAUDE.md");
    assert!(
        !fs::symlink_metadata(&claude)?.file_type().is_symlink(),
        "CLAUDE.md is not a symlink (DEC-0031)"
    );
    assert_eq!(fs::read_to_string(claude)?, "@AGENTS.md\n");
    for (path, bytes) in generated(&target)? {
        assert!(!bytes.contains(&b'\r'), "{path} has no CR");
    }
    Ok(())
}

#[test]
fn new_is_deterministic_and_carries_the_placeholders_the_owner_has_not_answered() -> Test {
    let scratch = Scratch::new("determinism")?;
    let first = new_in(&scratch.0, "one", "polyglot-monorepo")?;
    let second = new_in(&scratch.0, "two", "polyglot-monorepo")?;
    let a = generated(&first)?;
    let mut b = generated(&second)?;
    // The name of the repository is the only difference between the two runs, and its initials
    // in the logo that `base` seeds (MIS-0044): `T` for `two`, `O` for `one`.
    assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
    for (path, bytes) in &a {
        let other = b.remove(path).unwrap_or_default();
        let mut swapped = String::from_utf8_lossy(&other).replace("two", "one");
        if path == "docs/assets/logo.svg" {
            assert!(
                swapped.contains(">T</text>"),
                "the initial of two:\n{swapped}"
            );
            swapped = swapped.replace(">T</text>", ">O</text>");
        }
        assert_eq!(
            String::from_utf8_lossy(bytes),
            swapped,
            "{path} is the same on every run"
        );
    }
    let security = fs::read_to_string(first.join("SECURITY.md"))?;
    assert!(
        security.contains("security@example.invalid"),
        "the security contact is the marked placeholder:\n{security}"
    );
    let licence = fs::read_to_string(first.join("LICENSE"))?;
    assert!(
        licence.contains("Apache License"),
        "the default licence is Apache-2.0"
    );
    Ok(())
}

#[test]
fn the_generated_contract_extends_the_layers_of_its_shape_and_the_lock_pins_them() -> Test {
    // The rules stay in the layers (`layers/*/rules/`) and reach the repository through
    // `extends`: nothing is copied into the generated contract, so nothing can drift.
    for (shape, layers, _) in SHAPES {
        let scratch = Scratch::new(shape)?;
        let target = new_in(&scratch.0, "demo", shape)?;
        let contract: toml::Table = fs::read_to_string(target.join("codebase.toml"))?.parse()?;
        let extends: Vec<&str> = contract
            .get("extends")
            .and_then(toml::Value::as_array)
            .ok_or("extends")?
            .iter()
            .filter_map(toml::Value::as_str)
            .collect();
        assert_eq!(extends.len(), layers.len(), "{shape}: one source per layer");
        for (source, layer) in extends.iter().zip(*layers) {
            assert!(
                source.starts_with("path:") && source.ends_with(&format!("layers/{layer}")),
                "{shape}: `{source}` is the layer {layer} of the policy"
            );
        }
        assert!(
            contract.get("rule").is_none(),
            "{shape}: the rules are not copied into the contract"
        );
        let lock: toml::Table = fs::read_to_string(target.join("codebase.lock"))?.parse()?;
        let locked: Vec<&str> = lock
            .get("layer")
            .and_then(toml::Value::as_array)
            .ok_or("[[layer]]")?
            .iter()
            .filter_map(|l| l.get("source").and_then(toml::Value::as_str))
            .collect();
        assert_eq!(
            locked, extends,
            "{shape}: the lock pins the layers that are extended"
        );
    }
    Ok(())
}

#[test]
fn add_a_package_and_a_crate_keeps_the_repository_conform() -> Test {
    let scratch = Scratch::new("add")?;
    let target = new_in(&scratch.0, "demo", "polyglot-monorepo")?;
    init_repository(&target)?;
    for args in [
        ["add", "package", "core", "--lang", "ts"],
        ["add", "crate", "engine", "--lang", "rust"],
    ] {
        let output = codebase(&target, &args)?;
        assert_eq!(code(&output), 0, "{args:?}: stderr: {}", err(&output));
    }
    git(&target, &["add", "-A"])?;
    check_strict(&target)?;
    Ok(())
}

#[test]
fn a_missing_base_file_is_reported_by_check_of_a_generated_repository() -> Test {
    let scratch = Scratch::new("missing")?;
    let target = new_in(&scratch.0, "demo", "simple")?;
    fs::remove_file(target.join("SECURITY.md"))?;
    init_repository(&target)?;
    let check = codebase(&target, &["check", "--today", "2026-11-23"])?;
    let stdout = out(&check);
    assert_eq!(code(&check), 0, "a new rule is a warning first: {stdout}");
    assert!(stdout.contains("SECURITY.md"), "{stdout}");
    // On the date the rule becomes an error, the same repository fails.
    let later = codebase(&target, &["check", "--today", "2027-03-01"])?;
    assert_eq!(code(&later), 1, "{}", out(&later));
    Ok(())
}
