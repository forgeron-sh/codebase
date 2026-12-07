//! MIS-0098 K2: the task of an engine has one more component in its key, `engine`: the
//! capability, the engine, the mode, the digest of the engine file as the merge left it and the
//! digest of the settings of the capability for the project. A change of the engine file, of
//! `settings`, of `native` or of the bytes of `native_file` is a miss; a `prefer`, a change of
//! another project's settings or of a file of a layer that is not the engine's is not. A task
//! with no engine has no such component.

mod support;

use std::error::Error;
use std::path::Path;

use serde_json::Value;
use support::engines::{change, relock, repository};
use support::{code, codebase, err, out};

type Test = Result<(), Box<dyn Error>>;

const KINDS: &str = "[kinds.req]\npaths = [\"packages/a\", \"packages/b\", \"packages/c\"]\nrequires_capabilities = [\"format\"]\n\n\
[kinds.req.capabilities.format]\nengine = \"fmt-ok\"\n\n\
[project.\"packages/c\".tasks.format]\nrun = \"echo mine\"\ninputs = [\"notes.txt\"]\n";

fn explain(dir: &Path, id: &str) -> Result<Value, Box<dyn Error>> {
    let output = codebase(dir, &["explain", "hash", id, "--format", "json"])?;
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    let report: Value = serde_json::from_str(&out(&output))?;
    report
        .get("tasks")
        .and_then(Value::as_array)
        .and_then(|tasks| tasks.first())
        .cloned()
        .ok_or_else(|| format!("no task in {report}").into())
}

fn component(task: &Value, name: &str) -> Option<String> {
    task["components"]
        .as_array()?
        .iter()
        .find(|c| c["name"] == name)
        .and_then(|c| c["digest"].as_str().map(str::to_owned))
}

fn engine_digest(dir: &Path, id: &str) -> Result<String, Box<dyn Error>> {
    component(&explain(dir, id)?, "engine").ok_or_else(|| "no engine component".into())
}

fn key(dir: &Path, id: &str) -> Result<String, Box<dyn Error>> {
    explain(dir, id)?
        .get("key")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "no key".into())
}

fn with_capability(extra: &str) -> String {
    format!("{KINDS}\n[capabilities.format]\n{extra}\n")
}

#[test]
fn the_engine_is_a_component_and_a_task_with_none_has_no_such_component() -> Test {
    let repo = repository(&["a", "b", "c"], &[], KINDS)?;
    let task = explain(&repo.0, "packages/a#format")?;
    let summary = task["components"]
        .as_array()
        .and_then(|cs| cs.iter().find(|c| c["name"] == "engine"))
        .and_then(|c| c["summary"].as_str())
        .unwrap_or_default()
        .to_owned();
    assert!(
        summary.contains("format") && summary.contains("fmt-ok") && summary.contains("check"),
        "{summary}"
    );
    let names: Vec<&str> = task["components"]
        .as_array()
        .map(|cs| cs.iter().filter_map(|c| c["name"].as_str()).collect())
        .unwrap_or_default();
    assert!(names.contains(&"engine"), "{names:?}");
    // The explicit task of `c` is a task like any other.
    let explicit = explain(&repo.0, "packages/c#format")?;
    assert!(component(&explicit, "engine").is_none(), "{explicit}");
    let text = codebase(&repo.0, &["explain", "hash", "packages/a#format"])?;
    assert_eq!(code(&text), 0, "{}", err(&text));
    assert!(out(&text).contains("engine"), "{}", out(&text));
    Ok(())
}

#[test]
fn the_same_engine_gives_the_same_component() -> Test {
    let repo = repository(&["a", "b", "c"], &[], KINDS)?;
    // Two projects of one engine and no settings: the same digest of the engine and settings
    // parts (the key itself holds the project, so it differs).
    assert_eq!(
        engine_digest(&repo.0, "packages/a#format")?,
        engine_digest(&repo.0, "packages/b#format")?
    );
    Ok(())
}

#[test]
fn a_change_of_the_engine_file_is_a_miss() -> Test {
    let repo = repository(&["a", "b", "c"], &[], KINDS)?;
    let before = (
        engine_digest(&repo.0, "packages/a#format")?,
        key(&repo.0, "packages/a#format")?,
    );
    let file = std::fs::read_to_string(repo.0.join("layers/fx-engines/engines/fmt-ok.toml"))?;
    change(
        &repo.0,
        "layers/fx-engines/engines/fmt-ok.toml",
        &file.replace(
            "selects = [\"**/*.txt\"]",
            "selects = [\"**/*.txt\", \"**/*.md\"]",
        ),
    )?;
    relock(&repo.0)?;
    let after = (
        engine_digest(&repo.0, "packages/a#format")?,
        key(&repo.0, "packages/a#format")?,
    );
    assert_ne!(before.0, after.0);
    assert_ne!(before.1, after.1);
    Ok(())
}

#[test]
fn settings_native_and_native_file_change_the_key() -> Test {
    let plain = repository(&["a", "b", "c"], &[], &with_capability(""))?;
    let base = (
        engine_digest(&plain.0, "packages/a#format")?,
        key(&plain.0, "packages/a#format")?,
    );
    let mut seen = vec![base.0.clone()];
    for extra in [
        "settings = { line_width = 100 }",
        "settings = { line_width = 120 }",
        "native = { edition = \"2024\" }",
        "native_file = \"fmt.toml\"",
    ] {
        let repo = repository(&["a", "b", "c"], &[], &with_capability(extra))?;
        if extra.contains("native_file") {
            change(&repo.0, "fmt.toml", "width = 80\n")?;
        }
        let digest = engine_digest(&repo.0, "packages/a#format")?;
        assert!(
            !seen.contains(&digest),
            "{extra} did not change the component"
        );
        assert_ne!(base.1, key(&repo.0, "packages/a#format")?, "{extra}");
        seen.push(digest);
    }
    // The bytes of `native_file`, not only its name.
    let file = repository(
        &["a", "b", "c"],
        &[],
        &with_capability("native_file = \"fmt.toml\""),
    )?;
    change(&file.0, "fmt.toml", "width = 80\n")?;
    let first = engine_digest(&file.0, "packages/a#format")?;
    change(&file.0, "fmt.toml", "width = 90\n")?;
    assert_ne!(first, engine_digest(&file.0, "packages/a#format")?);
    Ok(())
}

#[test]
fn the_settings_of_another_project_and_a_prefer_change_nothing() -> Test {
    let plain = repository(&["a", "b", "c"], &[], &with_capability(""))?;
    let base = engine_digest(&plain.0, "packages/a#format")?;
    let prefer = repository(&["a", "b", "c"], &[], &with_capability("prefer = \"fast\""))?;
    assert_eq!(base, engine_digest(&prefer.0, "packages/a#format")?);
    let other = repository(
        &["a", "b", "c"],
        &[],
        &format!(
            "{KINDS}\n[project.\"packages/b\".capabilities.format]\nsettings = {{ line_width = 100 }}\n"
        ),
    )?;
    assert_eq!(base, engine_digest(&other.0, "packages/a#format")?);
    assert_ne!(base, engine_digest(&other.0, "packages/b#format")?);
    Ok(())
}

#[test]
fn the_other_components_are_what_they_were() -> Test {
    // A task with no engine prints the components it always printed, in the same order.
    let repo = repository(&["a", "b", "c"], &[], KINDS)?;
    let explicit = explain(&repo.0, "packages/c#format")?;
    let names: Vec<&str> = explicit["components"]
        .as_array()
        .map(|cs| cs.iter().filter_map(|c| c["name"].as_str()).collect())
        .unwrap_or_default();
    assert_eq!(
        names,
        [
            "platform",
            "task",
            "command",
            "cwd",
            "toolchain",
            "env_hashed",
            "env_pass_names",
            "env_files",
            "inputs",
            "input_symlinks",
            "dep_keys",
            "dep_projects",
            "manifests",
            "lockfiles",
            "global",
            "outputs_decl",
            "options"
        ]
    );
    Ok(())
}

// ---- MIS-0100: the digest of the rendered config ----------------------------------------------

mod rendered {
    use super::{Test, code, codebase, err, explain, key, out};
    use crate::support::engines::{change, codebase_in_home};
    use crate::support::rustfmt::{project, repository};
    use crate::support::{Scratch, sha256};

    fn summary(dir: &std::path::Path) -> Result<String, Box<dyn std::error::Error>> {
        let task = explain(dir, "crates/a#format")?;
        task.get("components")
            .and_then(serde_json::Value::as_array)
            .and_then(|cs| cs.iter().find(|c| c["name"] == "engine"))
            .and_then(|c| c["summary"].as_str().map(str::to_owned))
            .ok_or_else(|| "no engine component".into())
    }

    #[test]
    fn the_engine_component_holds_the_sha_256_of_the_rendered_bytes() -> Test {
        let repo = repository(&["a"], &project("a", "settings = { line_width = 80 }"), &[])?;
        let home = Scratch::new("engine-key-home")?;
        let ran = codebase_in_home(&repo.0, &home.0, &["run", "crates/a#format", "--no-cache"])?;
        assert!(code(&ran) <= 1, "{}{}", out(&ran), err(&ran));
        let dir = repo.0.join(".codebase/engines/rustfmt");
        let mut digests = Vec::new();
        for entry in std::fs::read_dir(&dir)? {
            digests.push(sha256(&std::fs::read(entry?.path().join("rustfmt.toml"))?));
        }
        assert_eq!(digests.len(), 1, "{digests:?}");
        let text = summary(&repo.0)?;
        assert!(text.contains(&digests[0]), "{text} lacks {}", digests[0]);
        // The text form of `explain hash` shows it as well.
        let shown = codebase(&repo.0, &["explain", "hash", "crates/a#format"])?;
        assert_eq!(code(&shown), 0, "{}", err(&shown));
        assert!(out(&shown).contains(&digests[0]), "{}", out(&shown));
        Ok(())
    }

    #[test]
    fn a_setting_native_or_the_bytes_of_native_file_change_the_key() -> Test {
        let mut seen: Vec<(String, String)> = Vec::new();
        for body in [
            "settings = { line_width = 80 }",
            "settings = { line_width = 90 }",
            "settings = { line_width = 80, indent = { style = \"tab\" } }",
            "native = { use_small_heuristics = \"Max\" }",
            "native = { use_small_heuristics = \"Off\" }",
            "native_file = \"fmt.toml\"",
        ] {
            let repo = repository(
                &["a"],
                &project("a", body),
                &[("fmt.toml", "reorder_imports = false\n")],
            )?;
            let pair = (summary(&repo.0)?, key(&repo.0, "crates/a#format")?);
            assert!(
                !seen.iter().any(|(s, k)| *s == pair.0 || *k == pair.1),
                "{body} did not change the key"
            );
            seen.push(pair);
        }
        // The bytes of the native file, not only its name.
        let repo = repository(
            &["a"],
            &project("a", "native_file = \"fmt.toml\""),
            &[("fmt.toml", "reorder_imports = false\n")],
        )?;
        let first = key(&repo.0, "crates/a#format")?;
        change(&repo.0, "fmt.toml", "reorder_imports = true\n")?;
        assert_ne!(first, key(&repo.0, "crates/a#format")?);
        Ok(())
    }

    #[test]
    fn the_same_settings_give_the_same_key_in_two_checkouts() -> Test {
        let body = "settings = { line_width = 80 }";
        let one = repository(&["a"], &project("a", body), &[])?;
        let two = repository(&["a"], &project("a", body), &[])?;
        assert_eq!(
            key(&one.0, "crates/a#format")?,
            key(&two.0, "crates/a#format")?
        );
        Ok(())
    }
}
