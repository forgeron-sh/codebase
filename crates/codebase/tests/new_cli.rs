//! Milestone J3 acceptance check: `codebase new` produces a repository that passes its own
//! `codebase check`, and the lock and answers files hold what the update mission needs
//! (design/04 sections 6 and 9, design/10 section 1).
//!
//! Layers are resolved from the `path:` fixtures of `tests/fixtures/layers/`. The same test runs
//! on Linux, macOS and Windows: no shell, no `/tmp`, temporary directories only.

mod support;

use std::fs;

use support::{
    Scratch, Test, assert_same_files, code, codebase, codebase_with_input, err, generated, golden,
    init_repository, out, parse_toml, policy_source, repo_root, sha256, tree,
};

fn new_args<'a>(policy: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["new", "demo", "--shape", "simple", "--policy", policy];
    args.extend_from_slice(extra);
    args
}

#[test]
fn new_with_defaults_then_check_passes() -> Test {
    let scratch = Scratch::new("new")?;
    let policy = policy_source();
    let output = codebase(
        &scratch.0,
        &new_args(&policy, &["--defaults", "--today", "2026-11-23"]),
    )?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let target = scratch.0.join("demo");
    assert_same_files(
        &generated(&target)?,
        &golden("simple")?,
        "`new` of the simple shape",
    );

    init_repository(&target)?;
    let check = codebase(&target, &["check", "--today", "2026-11-23"])?;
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
fn the_answers_file_records_the_answers_and_the_hash_of_every_generated_file() -> Test {
    let scratch = Scratch::new("answers")?;
    let policy = policy_source();
    let output = codebase(
        &scratch.0,
        &new_args(&policy, &["--defaults", "--today", "2026-11-23"]),
    )?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let target = scratch.0.join("demo");
    let answers = parse_toml(&fs::read_to_string(target.join(".codebase/answers.toml"))?)?;
    assert_eq!(
        answers.get("version").and_then(toml::Value::as_integer),
        Some(1)
    );
    let values = answers
        .get("answers")
        .and_then(toml::Value::as_table)
        .ok_or("[answers]")?;
    assert_eq!(
        values.get("project_name").and_then(toml::Value::as_str),
        Some("demo")
    );
    assert_eq!(
        values.get("licence").and_then(toml::Value::as_str),
        Some("Apache-2.0")
    );
    assert_eq!(
        values.get("created").and_then(toml::Value::as_str),
        Some("2026-11-23")
    );

    let hashes = answers
        .get("files")
        .and_then(toml::Value::as_table)
        .ok_or("[files]")?;
    let files = generated(&target)?;
    assert_eq!(
        hashes.keys().collect::<Vec<_>>(),
        files.keys().collect::<Vec<_>>(),
        "one hash per generated file, and nothing else"
    );
    for (path, bytes) in &files {
        assert_eq!(
            hashes.get(path).and_then(toml::Value::as_str),
            Some(format!("sha256:{}", sha256(bytes)).as_str()),
            "hash of {path}"
        );
    }
    Ok(())
}

/// The tree hash of a layer, recomputed here from the files on disk: SHA-256 of one line
/// `<sha256 of the content> <path>` per file, in path order. The update mission depends on it.
fn tree_hash_of(dir: &std::path::Path) -> Result<String, Box<dyn std::error::Error>> {
    let mut text = String::new();
    for (path, bytes) in tree(dir)? {
        text.push_str(&format!("{} {path}\n", sha256(&bytes)));
    }
    Ok(format!("sha256:{}", sha256(text.as_bytes())))
}

#[test]
fn the_lock_records_source_and_tree_of_every_layer_and_the_ownership_of_every_file() -> Test {
    let scratch = Scratch::new("lock")?;
    let policy = policy_source();
    let output = codebase(
        &scratch.0,
        &new_args(&policy, &["--defaults", "--today", "2026-11-23"]),
    )?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let target = scratch.0.join("demo");
    let lock = parse_toml(&fs::read_to_string(target.join("codebase.lock"))?)?;
    assert_eq!(
        lock.get("version").and_then(toml::Value::as_integer),
        Some(1)
    );
    let layers = lock
        .get("layer")
        .and_then(toml::Value::as_array)
        .ok_or("[[layer]]")?;
    let names: Vec<&str> = layers
        .iter()
        .filter_map(|l| l.get("name").and_then(toml::Value::as_str))
        .collect();
    assert_eq!(names, ["base", "ts"], "in the order of the shape");
    for layer in layers {
        let name = layer
            .get("name")
            .and_then(toml::Value::as_str)
            .ok_or("name")?;
        let source = layer
            .get("source")
            .and_then(toml::Value::as_str)
            .ok_or("source")?;
        assert!(source.starts_with("path:"), "{source}");
        assert!(source.ends_with(&format!("/layers/{name}")), "{source}");
        assert!(!source.contains('\\'), "a lock is portable: {source}");
        assert_eq!(
            layer.get("version").and_then(toml::Value::as_str),
            Some("1.0.0")
        );
        let expected = tree_hash_of(&repo_root().join("tests/fixtures/layers/layers").join(name))?;
        assert_eq!(
            layer.get("tree").and_then(toml::Value::as_str),
            Some(expected.as_str())
        );
        assert!(layer.get("commit").is_none(), "a path source has no commit");
    }
    let files = lock
        .get("files")
        .and_then(toml::Value::as_table)
        .ok_or("[files]")?;
    let readme = files.get("README.md").ok_or("README.md")?;
    assert_eq!(
        readme.get("ownership").and_then(toml::Value::as_str),
        Some("seeded")
    );
    let claude = files.get("CLAUDE.md").ok_or("CLAUDE.md")?;
    assert_eq!(
        claude.get("ownership").and_then(toml::Value::as_str),
        Some("managed")
    );
    let agents = files.get("AGENTS.md").ok_or("AGENTS.md")?;
    assert_eq!(
        agents.get("ownership").and_then(toml::Value::as_str),
        Some("regions")
    );
    let contract = files.get("codebase.toml").ok_or("codebase.toml")?;
    let patches: Vec<&str> = contract
        .get("patches")
        .and_then(toml::Value::as_array)
        .map(|a| a.iter().filter_map(toml::Value::as_str).collect())
        .unwrap_or_default();
    assert_eq!(patches, ["ts:kinds.package"]);
    Ok(())
}

#[test]
fn claude_md_is_a_real_file_that_points_at_agents_md() -> Test {
    let scratch = Scratch::new("claude")?;
    let policy = policy_source();
    codebase(
        &scratch.0,
        &new_args(&policy, &["--defaults", "--today", "2026-11-23"]),
    )?;
    let path = scratch.0.join("demo/CLAUDE.md");
    assert!(
        !fs::symlink_metadata(&path)?.file_type().is_symlink(),
        "DEC-0031"
    );
    assert_eq!(fs::read_to_string(path)?, "@AGENTS.md\n");
    Ok(())
}

#[test]
fn generated_files_have_lf_line_endings_whatever_the_system() -> Test {
    let scratch = Scratch::new("lf")?;
    let policy = policy_source();
    codebase(
        &scratch.0,
        &new_args(&policy, &["--defaults", "--today", "2026-11-23"]),
    )?;
    for (path, bytes) in tree(&scratch.0.join("demo"))? {
        assert!(!bytes.contains(&b'\r'), "{path} has a CR");
    }
    Ok(())
}

#[test]
fn the_same_inputs_give_the_same_bytes_twice() -> Test {
    let scratch = Scratch::new("twice")?;
    let policy = policy_source();
    fs::write(scratch.0.join("answers.toml"), "project_name = \"demo\"\n")?;
    for name in ["one", "two"] {
        let output = codebase(
            &scratch.0,
            &[
                "new",
                name,
                "--shape",
                "simple",
                "--policy",
                &policy,
                "--answers",
                "answers.toml",
                "--today",
                "2026-11-23",
            ],
        )?;
        assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    }
    assert_same_files(
        &generated(&scratch.0.join("one"))?,
        &generated(&scratch.0.join("two"))?,
        "two runs",
    );
    Ok(())
}

#[test]
fn an_answers_file_sets_answers_and_the_rest_take_their_defaults() -> Test {
    let scratch = Scratch::new("answers-file")?;
    fs::write(
        scratch.0.join("a.toml"),
        "project_name = \"my-shop\"\nlicence = \"MIT\"\nci_provider = \"none\"\n",
    )?;
    let policy = policy_source();
    let output = codebase(
        &scratch.0,
        &new_args(&policy, &["--answers", "a.toml", "--today", "2026-11-23"]),
    )?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let target = scratch.0.join("demo");
    assert!(fs::read_to_string(target.join("README.md"))?.starts_with("# my-shop\n"));
    assert!(fs::read_to_string(target.join("LICENSE"))?.contains("Licence: MIT"));
    assert!(
        !target.join(".github/workflows/check.yml").exists(),
        "`when` is false"
    );
    Ok(())
}

#[test]
fn a_wrong_answer_is_refused_and_nothing_is_written() -> Test {
    let scratch = Scratch::new("bad-answer")?;
    fs::write(scratch.0.join("a.toml"), "licence = \"GPL-3.0-only\"\n")?;
    let policy = policy_source();
    let output = codebase(&scratch.0, &new_args(&policy, &["--answers", "a.toml"]))?;
    assert_eq!(code(&output), 1);
    assert!(err(&output).contains("CBK-0402"), "{}", err(&output));
    assert!(
        !scratch.0.join("demo").exists(),
        "nothing is created on failure"
    );
    Ok(())
}

#[test]
fn questions_are_asked_one_by_one_with_their_defaults() -> Test {
    let scratch = Scratch::new("interactive")?;
    let policy = policy_source();
    // project_name, licence, security_contact, owner, ci_provider: five asked questions.
    let output = codebase_with_input(
        &scratch.0,
        &new_args(&policy, &["--today", "2026-11-23"]),
        "my-shop\nMIT\n\n\n\n",
    )?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let target = scratch.0.join("demo");
    assert!(fs::read_to_string(target.join("README.md"))?.starts_with("# my-shop\n"));
    assert!(fs::read_to_string(target.join("LICENSE"))?.contains("Licence: MIT"));
    assert!(
        fs::read_to_string(target.join("SECURITY.md"))?
            .contains("https://example.invalid/security")
    );
    let asked = out(&output);
    assert!(
        asked.contains("project_name") && asked.contains("licence"),
        "{asked}"
    );
    assert!(
        !asked.contains("created"),
        "`ask = false` is not asked: {asked}"
    );
    Ok(())
}

#[test]
fn an_empty_standard_input_takes_every_default() -> Test {
    let scratch = Scratch::new("eof")?;
    let policy = policy_source();
    let output = codebase_with_input(
        &scratch.0,
        &new_args(&policy, &["--today", "2026-11-23"]),
        "",
    )?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_same_files(
        &generated(&scratch.0.join("demo"))?,
        &golden("simple")?,
        "defaults",
    );
    Ok(())
}

#[test]
fn a_non_empty_directory_is_refused_unless_into_existing() -> Test {
    let scratch = Scratch::new("non-empty")?;
    let target = scratch.0.join("demo");
    fs::create_dir_all(&target)?;
    fs::write(target.join("README.md"), "mine\n")?;
    fs::write(target.join(".gitignore"), "build/\n")?;
    let policy = policy_source();

    let refused = codebase(
        &scratch.0,
        &new_args(&policy, &["--defaults", "--today", "2026-11-23"]),
    )?;
    assert_eq!(code(&refused), 1);
    assert!(err(&refused).contains("CBK-0408"), "{}", err(&refused));
    assert_eq!(fs::read_to_string(target.join("README.md"))?, "mine\n");
    assert!(!target.join("codebase.lock").exists());

    let allowed = codebase(
        &scratch.0,
        &new_args(
            &policy,
            &["--defaults", "--today", "2026-11-23", "--into-existing"],
        ),
    )?;
    assert_eq!(code(&allowed), 0, "stderr: {}", err(&allowed));
    assert_eq!(
        fs::read_to_string(target.join("README.md"))?,
        "mine\n",
        "a file is never overwritten"
    );
    let ignore = fs::read_to_string(target.join(".gitignore"))?;
    assert!(ignore.starts_with("build/\n"), "{ignore}");
    assert!(
        ignore.contains("# >>> codebase:base\n.env\n*.log\n# <<< codebase:base\n"),
        "{ignore}"
    );
    assert!(target.join("codebase.lock").exists());
    assert!(
        err(&allowed).contains("README.md"),
        "the kept file is reported: {}",
        err(&allowed)
    );
    Ok(())
}

#[test]
fn an_empty_existing_directory_is_fine() -> Test {
    let scratch = Scratch::new("empty-dir")?;
    fs::create_dir_all(scratch.0.join("demo"))?;
    let policy = policy_source();
    let output = codebase(
        &scratch.0,
        &new_args(&policy, &["--defaults", "--today", "2026-11-23"]),
    )?;
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    Ok(())
}

#[test]
fn another_layer_can_be_added_by_name_or_by_source() -> Test {
    let scratch = Scratch::new("layers")?;
    let policy = policy_source();
    let by_name = codebase(
        &scratch.0,
        &[
            "new",
            "one",
            "--shape",
            "simple",
            "--policy",
            &policy,
            "--layer",
            "rust",
            "--defaults",
            "--today",
            "2026-11-23",
        ],
    )?;
    assert_eq!(code(&by_name), 0, "stderr: {}", err(&by_name));
    let rust = format!("{}/layers/rust", policy);
    let by_source = codebase(
        &scratch.0,
        &[
            "new",
            "two",
            "--shape",
            "simple",
            "--policy",
            &policy,
            "--layer",
            &rust,
            "--defaults",
            "--today",
            "2026-11-23",
        ],
    )?;
    assert_eq!(code(&by_source), 0, "stderr: {}", err(&by_source));
    for name in ["one", "two"] {
        let target = scratch.0.join(name);
        assert!(target.join("rust-toolchain.toml").exists(), "{name}");
        let contract = fs::read_to_string(target.join("codebase.toml"))?;
        assert!(
            contract.contains("[kinds.package]") && contract.contains("[kinds.crate]"),
            "{contract}"
        );
    }
    Ok(())
}

#[test]
fn the_polyglot_shape_passes_check_too() -> Test {
    let scratch = Scratch::new("polyglot")?;
    let policy = policy_source();
    let output = codebase(
        &scratch.0,
        &[
            "new",
            "demo",
            "--shape",
            "polyglot",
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
    let check = codebase(&target, &["check", "--today", "2026-11-23"])?;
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
fn usage_errors_name_what_is_missing() -> Test {
    let scratch = Scratch::new("usage")?;
    let policy = policy_source();
    let no_policy = codebase(
        &scratch.0,
        &["new", "demo", "--shape", "simple", "--defaults"],
    )?;
    assert_eq!(code(&no_policy), 1);
    assert!(err(&no_policy).contains("--policy"), "{}", err(&no_policy));
    let no_shape = codebase(
        &scratch.0,
        &[
            "new",
            "demo",
            "--shape",
            "nope",
            "--policy",
            &policy,
            "--defaults",
        ],
    )?;
    assert_eq!(code(&no_shape), 1);
    assert!(err(&no_shape).contains("nope"), "{}", err(&no_shape));
    assert!(!scratch.0.join("demo").exists());
    Ok(())
}
