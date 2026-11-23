//! Milestone J5 acceptance check: `codebase add <kind> <name>` creates a project that passes
//! `codebase check` immediately (design/04 section 9, design/10 section 1).
//!
//! `add` registers nothing: the kind of the new project comes from the globs of the contract.
//! The kind template carries the line that adds the project to `docs/ARCHITECTURE.md`.

mod support;

use std::fs;
use std::path::Path;

use support::{
    Scratch, Test, assert_same_files, code, codebase, err, generated, golden, init_repository, out,
    parse_toml, policy_source, sha256, tree,
};

/// A repository made by `new`, committed, in `scratch/demo`.
fn new_repository(
    scratch: &Scratch,
    shape: &str,
) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let policy = policy_source();
    let output = codebase(
        &scratch.0,
        &[
            "new",
            "demo",
            "--shape",
            shape,
            "--policy",
            &policy,
            "--defaults",
            "--today",
            "2026-11-23",
        ],
    )?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let target = scratch.0.join("demo");
    init_repository(&target)?;
    Ok(target)
}

fn stage_and_check(target: &Path) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    support::git(target, &["add", "-A"])?;
    codebase(target, &["check", "--today", "2026-11-23"])
}

#[test]
fn add_package_core_passes_check_immediately() -> Test {
    let scratch = Scratch::new("add")?;
    let target = new_repository(&scratch, "simple")?;
    let output = codebase(&target, &["add", "package", "core", "--lang", "ts"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(out(&output).contains("packages/core"), "{}", out(&output));

    let check = stage_and_check(&target)?;
    assert_eq!(
        code(&check),
        0,
        "stdout: {}\nstderr: {}",
        out(&check),
        err(&check)
    );
    assert_same_files(
        &generated(&target)?,
        &golden("add-package-core")?,
        "`add package core`",
    );
    Ok(())
}

#[test]
fn without_the_architecture_line_the_new_project_would_not_pass() -> Test {
    // The insertion is what makes the project born conformant: removing it from the result
    // makes `check` fail, so the check above is not vacuous.
    let scratch = Scratch::new("add-negative")?;
    let target = new_repository(&scratch, "simple")?;
    let output = codebase(&target, &["add", "package", "core", "--lang", "ts"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    fs::write(
        target.join("docs/ARCHITECTURE.md"),
        "# Architecture of demo\n\n## Projects\n\n<!-- codebase:projects -->\n",
    )?;
    let check = stage_and_check(&target)?;
    assert_eq!(code(&check), 1, "{}", out(&check));
    assert!(out(&check).contains("packages/core"), "{}", out(&check));
    Ok(())
}

#[test]
fn the_answers_file_records_the_project_and_its_files() -> Test {
    let scratch = Scratch::new("add-answers")?;
    let target = new_repository(&scratch, "simple")?;
    let before = fs::read_to_string(target.join(".codebase/answers.toml"))?;
    let output = codebase(&target, &["add", "package", "core", "--lang", "ts"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let answers = parse_toml(&fs::read_to_string(target.join(".codebase/answers.toml"))?)?;
    let project = answers
        .get("project")
        .and_then(toml::Value::as_table)
        .and_then(|p| p.get("packages/core"))
        .ok_or("[project.\"packages/core\"]")?;
    assert_eq!(
        project.get("kind").and_then(toml::Value::as_str),
        Some("package")
    );
    assert_eq!(
        project.get("layer").and_then(toml::Value::as_str),
        Some("ts")
    );
    let recorded = project
        .get("answers")
        .and_then(toml::Value::as_table)
        .ok_or("answers")?;
    assert_eq!(
        recorded.get("lang").and_then(toml::Value::as_str),
        Some("ts")
    );
    let hashes = project
        .get("files")
        .and_then(toml::Value::as_table)
        .ok_or("files")?;
    let files = tree(&target.join("packages/core"))?;
    assert_eq!(
        hashes.keys().map(String::as_str).collect::<Vec<_>>(),
        files
            .keys()
            .map(|k| format!("packages/core/{k}"))
            .collect::<Vec<_>>()
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
    );
    for (path, bytes) in &files {
        assert_eq!(
            hashes
                .get(&format!("packages/core/{path}"))
                .and_then(toml::Value::as_str),
            Some(format!("sha256:{}", sha256(bytes)).as_str())
        );
    }
    // What `new` recorded is untouched: the file hashes of the generated files stay as they were.
    let new_part: String = before
        .lines()
        .take_while(|l| !l.starts_with("[project"))
        .collect::<Vec<_>>()
        .join("\n");
    let after = fs::read_to_string(target.join(".codebase/answers.toml"))?;
    assert!(
        after.starts_with(new_part.trim_end()),
        "the earlier records are kept"
    );
    Ok(())
}

#[test]
fn a_crate_is_added_by_its_kind_alone_when_one_layer_defines_it() -> Test {
    let scratch = Scratch::new("add-crate")?;
    let target = new_repository(&scratch, "polyglot")?;
    let output = codebase(&target, &["add", "crate", "core"])?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert!(target.join("crates/core/Cargo.toml").exists());
    let architecture = fs::read_to_string(target.join("docs/ARCHITECTURE.md"))?;
    assert!(
        architecture.contains("- `crates/core`: crate (rust)\n<!-- codebase:projects -->"),
        "{architecture}"
    );
    let both = codebase(&target, &["add", "package", "ui", "--lang", "ts"])?;
    assert_eq!(code(&both), 0, "stderr: {}", err(&both));
    let check = stage_and_check(&target)?;
    assert_eq!(
        code(&check),
        0,
        "stdout: {}\nstderr: {}",
        out(&check),
        err(&check)
    );
    Ok(())
}

#[test]
fn add_refuses_what_it_cannot_do_and_changes_nothing() -> Test {
    let scratch = Scratch::new("add-refuse")?;
    let target = new_repository(&scratch, "simple")?;
    let before = tree(&target)?;

    let unknown_kind = codebase(&target, &["add", "app", "web"])?;
    assert_eq!(code(&unknown_kind), 1);
    assert!(
        err(&unknown_kind).contains("CBK-0409") && err(&unknown_kind).contains("app"),
        "{}",
        err(&unknown_kind)
    );

    let wrong_lang = codebase(&target, &["add", "package", "core", "--lang", "rust"])?;
    assert_eq!(code(&wrong_lang), 1);
    assert!(
        err(&wrong_lang).contains("CBK-0409"),
        "{}",
        err(&wrong_lang)
    );

    let bad_name = codebase(&target, &["add", "package", "Not A Name", "--lang", "ts"])?;
    assert_eq!(code(&bad_name), 1);
    assert!(err(&bad_name).contains("CBK-0402"), "{}", err(&bad_name));

    assert_eq!(tree(&target)?, before, "a refused add writes nothing");

    let first = codebase(&target, &["add", "package", "core", "--lang", "ts"])?;
    assert_eq!(code(&first), 0, "stderr: {}", err(&first));
    let again = codebase(&target, &["add", "package", "core", "--lang", "ts"])?;
    assert_eq!(code(&again), 1);
    assert!(
        err(&again).contains("CBK-0408") && err(&again).contains("packages/core"),
        "{}",
        err(&again)
    );
    Ok(())
}

#[test]
fn add_outside_a_repository_made_by_new_says_so() -> Test {
    let scratch = Scratch::new("add-nowhere")?;
    let output = codebase(&scratch.0, &["add", "package", "core", "--lang", "ts"])?;
    assert_eq!(code(&output), 1);
    assert!(
        err(&output).contains("CBK-0411") && err(&output).contains("codebase.lock"),
        "{}",
        err(&output)
    );
    Ok(())
}

#[test]
fn a_layer_that_changed_since_the_lock_is_refused_unless_accepted() -> Test {
    // A `path:` layer has no tag: its tree hash is the whole pin (DEC-0015).
    let scratch = Scratch::new("add-moved-path")?;
    let policy_copy = scratch.0.join("policy");
    copy_dir(
        &support::repo_root().join("tests/fixtures/layers"),
        &policy_copy,
    )?;
    let policy = format!("path:{}", policy_copy.to_string_lossy());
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
            "2026-11-23",
        ],
    )?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let target = scratch.0.join("demo");
    fs::write(
        policy_copy.join("layers/ts/kinds/package/files/README.md.j2"),
        "# {{ name }} (changed)\n",
    )?;
    let refused = codebase(&target, &["add", "package", "core", "--lang", "ts"])?;
    assert_eq!(code(&refused), 1);
    assert!(
        err(&refused).contains("CBK-0406") && err(&refused).contains("--accept-moved-tag"),
        "{}",
        err(&refused)
    );
    assert!(!target.join("packages/core").exists());
    let accepted = codebase(
        &target,
        &[
            "add",
            "package",
            "core",
            "--lang",
            "ts",
            "--accept-moved-tag",
        ],
    )?;
    assert_eq!(code(&accepted), 0, "stderr: {}", err(&accepted));
    assert!(fs::read_to_string(target.join("packages/core/README.md"))?.contains("(changed)"));
    let lock = fs::read_to_string(target.join("codebase.lock"))?;
    assert!(
        lock.contains("sha256:"),
        "the lock records the new tree: {lock}"
    );
    Ok(())
}

pub fn copy_dir(from: &Path, to: &Path) -> Test {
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
