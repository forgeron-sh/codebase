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
    // The name of the repository is the only difference between the two runs.
    assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
    for (path, bytes) in &a {
        let other = b.remove(path).unwrap_or_default();
        let swapped = String::from_utf8_lossy(&other).replace("two", "one");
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

/// The `[[rule]]` and `[[deps.rule]]` tables of a contract text, by id.
fn rules_by_id(text: &str) -> Result<Vec<(String, toml::Value)>, Box<dyn std::error::Error>> {
    let table: toml::Table = text.parse()?;
    let mut found = Vec::new();
    let plain = table.get("rule").and_then(toml::Value::as_array);
    let deps = table
        .get("deps")
        .and_then(|d| d.get("rule"))
        .and_then(toml::Value::as_array);
    for rule in plain.into_iter().chain(deps).flatten() {
        let id = rule
            .get("id")
            .and_then(toml::Value::as_str)
            .ok_or("a rule has an id")?;
        found.push((id.to_owned(), rule.clone()));
    }
    Ok(found)
}

#[test]
fn the_generated_contract_carries_exactly_the_rules_of_its_layers() -> Test {
    // Until `new` can write the `extends` of a published policy, a generated repository holds
    // the rules of its layers in its own `codebase.toml`. The files under `layers/*/rules/`
    // are the source: the two must not drift.
    for (shape, layers, _) in SHAPES {
        let scratch = Scratch::new(shape)?;
        let target = new_in(&scratch.0, "demo", shape)?;
        let generated_rules = rules_by_id(&fs::read_to_string(target.join("codebase.toml"))?)?;
        let mut expected: Vec<(String, toml::Value)> = Vec::new();
        for layer in *layers {
            let dir = repo_root().join("layers").join(layer).join("rules");
            let mut names: Vec<_> = fs::read_dir(&dir)?
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            for name in names {
                let text = fs::read_to_string(dir.join(&name).join("rule.toml"))?;
                expected.extend(rules_by_id(&text)?);
            }
        }
        for (id, rule) in &expected {
            let have = generated_rules.iter().find(|(other, _)| other == id);
            assert_eq!(
                have.map(|(_, r)| r),
                Some(rule),
                "{shape}: rule `{id}` of the layers is in the generated codebase.toml, unchanged"
            );
        }
        assert!(!expected.is_empty(), "{shape}: the layers carry rules");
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
