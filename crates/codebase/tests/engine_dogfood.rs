//! MIS-0098 K4: this repository dogfoods the first engine. Its libraries and binaries require
//! `format`, the layer `rust` says `rustfmt`, `codebase run format` passes on the tree (which is
//! formatted), and the official files are what the mission says they are.
//!
//! Needs `rustup` with the pinned toolchain, as the CI has: it fails without it.

mod support;

use std::fs;

use serde_json::Value;
use support::engines::codebase_in_home;
use support::{Scratch, Test, code, codebase, err, out, repo_root};

#[test]
fn the_official_files_are_there_and_say_what_the_mission_says() -> Test {
    let capability: toml::Table =
        fs::read_to_string(repo_root().join("layers/base/capabilities/format.toml"))?.parse()?;
    assert_eq!(capability["name"].as_str(), Some("format"));
    assert_eq!(capability["scope"].as_str(), Some("files"));
    assert_eq!(capability["speed"].as_str(), Some("fast"));
    assert_eq!(capability["result"].as_str(), Some("diagnostics+edits"));
    assert!(capability.get("recommended_engine").is_none());
    let engine: toml::Table =
        fs::read_to_string(repo_root().join("layers/rust/engines/rustfmt.toml"))?.parse()?;
    assert_eq!(engine["engine"].as_str(), Some("rustfmt"));
    assert_eq!(engine["tool"].as_str(), Some("rust"));
    assert_eq!(engine["speed"].as_str(), Some("fast"));
    let check = engine["format"]["check"]
        .as_table()
        .ok_or("[format.check]")?;
    assert_eq!(check["parse"].as_str(), Some("unified-diff"));
    assert!(
        engine["format"]
            .as_table()
            .is_some_and(|t| !t.contains_key("fix"))
    );
    assert!(engine.get("certified").is_some());
    Ok(())
}

#[test]
fn the_layers_moved_and_their_changelogs_say_so() -> Test {
    for (layer, version) in [("base", "1.5.0"), ("rust", "1.4.0")] {
        let text = fs::read_to_string(repo_root().join(format!("layers/{layer}/layer.toml")))?;
        assert!(
            text.contains(&format!("version = \"{version}\"")),
            "{layer}: {text}"
        );
        let changelog =
            fs::read_to_string(repo_root().join(format!("layers/{layer}/CHANGELOG.md")))?;
        assert!(changelog.contains(&format!("## {version}")), "{layer}");
    }
    Ok(())
}

#[test]
fn capabilities_says_rustfmt_for_the_libraries_and_the_binaries() -> Test {
    let output = codebase(&repo_root(), &["capabilities"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let text = out(&output);
    assert!(
        text.lines().any(|l| l.starts_with("crates/codebase-plan")
            && l.contains("format")
            && l.contains("rustfmt")),
        "{text}"
    );
    assert!(
        text.lines()
            .any(|l| l.starts_with("xtask") && l.contains("format") && l.contains("rustfmt")),
        "{text}"
    );
    Ok(())
}

#[test]
fn run_format_passes_on_this_repository() -> Test {
    let home = Scratch::new("dogfood-home")?;
    let output = codebase_in_home(&repo_root(), &home.0, &["run", "format", "--no-cache"])?;
    assert_eq!(
        code(&output),
        0,
        "stdout: {}\nstderr: {}",
        out(&output),
        err(&output)
    );
    assert!(!out(&output).contains("-->"), "{}", out(&output));
    Ok(())
}

#[test]
fn check_strict_exits_zero() -> Test {
    let output = codebase(&repo_root(), &["check", "--strict"])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    let report: Value =
        serde_json::from_str(&out(&codebase(&repo_root(), &["capabilities", "--json"])?))?;
    assert_eq!(report["schema"], "codebase-capabilities/1");
    Ok(())
}
