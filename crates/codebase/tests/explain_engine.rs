//! MIS-0100 K4: `codebase explain engine <capability> [<project>...] [--format text|json]` says,
//! for each project, which engine runs the capability and with which pin, the command with
//! `{config}` filled, each setting that was translated and the key it became, what is native, the
//! rendered file and its digest, and the tool config files the rendered config makes the tool
//! ignore. `--format json` is `codebase-explain-engine/1`. Nothing is run and nothing is written.
//!
//! These tests need `rustup` with the pinned toolchain only for the layer files they copy: they
//! never run `rustfmt`.

mod support;

use std::error::Error;
use std::fs;

use serde_json::Value;
use support::rustfmt::{project, repository};
use support::{Scratch, code, codebase, err, out, repo_root};

type Test = Result<(), Box<dyn Error>>;

const SETTINGS: &str = "settings = { line_width = 80, indent = { style = \"space\", width = 2 } }\n\
                        native = { use_small_heuristics = \"Max\" }\n\
                        native_file = \"tools/fmt.toml\"";

fn fixture() -> Result<Scratch, Box<dyn Error>> {
    let repo = repository(
        &["a", "b"],
        &format!(
            "{}{}",
            project("a", SETTINGS),
            project("b", "settings = { line_width = 100 }")
        ),
        &[
            ("tools/fmt.toml", "reorder_imports = false\n"),
            ("rustfmt.toml", "max_width = 120\n"),
        ],
    )?;
    Ok(repo)
}

fn explain(repo: &Scratch, args: &[&str]) -> Result<std::process::Output, Box<dyn Error>> {
    let mut all = vec!["explain", "engine"];
    all.extend_from_slice(args);
    codebase(&repo.0, &all)
}

fn tree_of(dir: &std::path::Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        found.push(entry.file_name().to_string_lossy().into_owned());
    }
    found.sort();
    Ok(found)
}

#[test]
fn the_text_shows_every_item_of_the_goal() -> Test {
    let repo = fixture()?;
    let before = tree_of(&repo.0)?;
    let output = explain(&repo, &["format", "crates/a"])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    let text = out(&output);
    assert!(text.contains("crates/a"), "{text}");
    assert!(
        !text.contains("crates/b"),
        "only the project asked for: {text}"
    );
    // The engine and the pin of its tool.
    assert!(text.contains("rustfmt"), "{text}");
    assert!(text.contains("1.93.0"), "{text}");
    // The command, with {config} filled: the path relative to the project's directory.
    assert!(text.contains("--config-path"), "{text}");
    assert!(text.contains("../../.codebase/engines/rustfmt/"), "{text}");
    assert!(!text.contains("{config}"), "{text}");
    // Each translated setting and the engine key it became.
    for line in [
        "line_width",
        "max_width",
        "indent.width",
        "tab_spaces",
        "indent.style",
        "hard_tabs",
    ] {
        assert!(text.contains(line), "{line} in {text}");
    }
    // The native settings and the native file.
    assert!(text.contains("use_small_heuristics"), "{text}");
    assert!(text.contains("tools/fmt.toml"), "{text}");
    assert!(text.contains("reorder_imports"), "{text}");
    // The rendered path and its digest.
    assert!(text.contains(".codebase/engines/rustfmt/"), "{text}");
    let digest = text
        .split("sha256:")
        .nth(1)
        .map(|rest| rest.chars().take(64).collect::<String>())
        .ok_or("no digest")?;
    assert_eq!(digest.len(), 64, "{text}");
    assert!(
        text.contains(&format!("rustfmt/{digest}/rustfmt.toml")),
        "{text}"
    );
    // The rustfmt.toml of the root is ignored by the tool.
    assert!(text.contains("ignored"), "{text}");
    assert!(text.contains("rustfmt.toml"), "{text}");
    // Nothing is written, nothing is run.
    assert_eq!(tree_of(&repo.0)?, before);
    assert!(!repo.0.join(".codebase/engines").exists());
    Ok(())
}

#[test]
fn every_project_is_explained_when_none_is_named() -> Test {
    let repo = fixture()?;
    let output = explain(&repo, &["format"])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    let text = out(&output);
    assert!(
        text.contains("crates/a") && text.contains("crates/b"),
        "{text}"
    );
    Ok(())
}

#[test]
fn the_json_is_codebase_explain_engine_1_and_its_schema_holds() -> Test {
    let repo = fixture()?;
    let output = explain(&repo, &["format", "--format", "json"])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    let document: Value = serde_json::from_str(&out(&output))?;
    assert_eq!(document["schema"], "codebase-explain-engine/1");
    assert_eq!(document["capability"], "format");
    let schema: Value = serde_json::from_str(&fs::read_to_string(
        repo_root().join("schema/codebase-explain-engine-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    let problems: Vec<String> = validator
        .iter_errors(&document)
        .map(|e| e.to_string())
        .collect();
    assert!(problems.is_empty(), "{problems:?}\n{document}");
    let a = document["projects"]
        .as_array()
        .and_then(|projects| projects.iter().find(|p| p["project"] == "crates/a"))
        .ok_or("no crates/a")?;
    assert_eq!(a["engine"], "rustfmt");
    assert_eq!(a["tool"], "rust");
    assert_eq!(a["pin"], "1.93.0");
    assert_eq!(a["native_file"], "tools/fmt.toml");
    assert_eq!(a["ignored"], serde_json::json!(["rustfmt.toml"]));
    let config = &a["config"];
    assert_eq!(config["renderer"], "rustfmt-toml");
    let digest = config["digest"].as_str().ok_or("no digest")?;
    assert_eq!(
        config["path"],
        format!(".codebase/engines/rustfmt/{digest}/rustfmt.toml")
    );
    // The digest is the one `explain hash` puts in the key: the SHA-256 of the rendered bytes.
    let settings = a["settings"].as_array().ok_or("no settings")?;
    assert!(
        settings
            .iter()
            .any(|s| s["setting"] == "line_width" && s["key"] == "max_width"),
        "{settings:?}"
    );
    assert!(a["native"].as_array().is_some_and(|n| n.len() == 2), "{a}");
    assert_eq!(digest.len(), 64);
    Ok(())
}

#[test]
fn the_json_of_the_fixture_is_the_golden() -> Test {
    let repo = fixture()?;
    let output = explain(&repo, &["format", "--format", "json"])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    let golden = repo_root().join("tests/expect/explain/engine-rustfmt.json");
    let found = out(&output);
    if std::env::var_os("CODEBASE_BLESS").is_some() {
        fs::create_dir_all(golden.parent().ok_or("no parent")?)?;
        fs::write(&golden, &found)?;
    }
    assert_eq!(
        found,
        fs::read_to_string(&golden)?,
        "bless with CODEBASE_BLESS=1"
    );
    Ok(())
}

#[test]
fn the_key_of_the_task_holds_the_digest_of_the_rendered_bytes() -> Test {
    let repo = fixture()?;
    let json = explain(&repo, &["format", "crates/a", "--format", "json"])?;
    let document: Value = serde_json::from_str(&out(&json))?;
    let digest = document["projects"][0]["config"]["digest"]
        .as_str()
        .ok_or("no digest")?
        .to_owned();
    let hash = codebase(
        &repo.0,
        &["explain", "hash", "crates/a#format", "--format", "json"],
    )?;
    assert_eq!(code(&hash), 0, "{}{}", out(&hash), err(&hash));
    let report: Value = serde_json::from_str(&out(&hash))?;
    let summary = report["tasks"][0]["components"]
        .as_array()
        .and_then(|cs| cs.iter().find(|c| c["name"] == "engine"))
        .and_then(|c| c["summary"].as_str())
        .ok_or("no engine component")?;
    assert!(summary.contains(&digest), "{summary} lacks {digest}");
    Ok(())
}

#[test]
fn a_root_file_the_tool_would_read_is_listed_only_when_there_is_one() -> Test {
    let repo = repository(
        &["a"],
        &project("a", "settings = { line_width = 100 }"),
        &[],
    )?;
    let output = explain(&repo, &["format", "--format", "json"])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    let document: Value = serde_json::from_str(&out(&output))?;
    assert_eq!(
        document["projects"][0]["ignored"],
        serde_json::json!([]),
        "{document}"
    );
    // A file of the crate's own directory is ignored too.
    fs::write(repo.0.join("crates/a/.rustfmt.toml"), "max_width = 90\n")?;
    let output = explain(&repo, &["format", "--format", "json"])?;
    let document: Value = serde_json::from_str(&out(&output))?;
    assert_eq!(
        document["projects"][0]["ignored"],
        serde_json::json!(["crates/a/.rustfmt.toml"]),
        "{document}"
    );
    Ok(())
}

#[test]
fn an_unknown_capability_is_cbk_0650() -> Test {
    let repo = fixture()?;
    let output = explain(&repo, &["formt"])?;
    assert_eq!(code(&output), 2, "{}{}", out(&output), err(&output));
    assert!(err(&output).contains("CBK-0650"), "{}", err(&output));
    assert!(
        err(&output).contains("did you mean `format`"),
        "{}",
        err(&output)
    );
    Ok(())
}

#[test]
fn a_project_that_does_not_exist_is_an_error() -> Test {
    let repo = fixture()?;
    let output = explain(&repo, &["format", "crates/zzz"])?;
    assert_eq!(code(&output), 1, "{}{}", out(&output), err(&output));
    assert!(err(&output).contains("crates/zzz"), "{}", err(&output));
    Ok(())
}

#[test]
fn a_setting_that_cannot_be_rendered_is_reported_with_its_code() -> Test {
    let repo = repository(
        &["a"],
        &project("a", "settings = { quotes = \"double\" }"),
        &[],
    )?;
    let output = explain(&repo, &["format"])?;
    assert_eq!(code(&output), 1, "{}{}", out(&output), err(&output));
    assert!(err(&output).contains("CBK-0666"), "{}", err(&output));
    Ok(())
}

#[test]
fn the_committed_schema_is_the_generated_one() -> Test {
    let committed = fs::read_to_string(repo_root().join("schema/codebase-explain-engine-1.json"))?;
    assert_eq!(
        committed,
        codebase_plan::explain_engine_json_schema(),
        "schema/codebase-explain-engine-1.json is out of date: regenerate it with \
         `cargo run -p codebase-plan --example generate-explain-engine-schema > schema/codebase-explain-engine-1.json`"
    );
    Ok(())
}
