//! Milestone J1 acceptance check (MIS-0007): every rule of the official layers `base`, `rust`
//! and `ts` has a `pass` and a `fail` fixture and passes its self-test:
//! `codebase rules test layers/` exits 0.
//!
//! The fixtures and their `expect.toml` are written by hand and frozen; the rules and the
//! layers are the implementation. The list of rules below is part of the check: removing a
//! rule, or its fixtures, fails it.

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use support::{Scratch, Test, code, codebase, err, out, repo_root, tree};

/// The rules each layer must carry, by layer.
const RULES: &[(&str, &[&str])] = &[
    (
        "base",
        &[
            "agents-md-has-title",
            "claude-md-is-alias",
            "codeowners-covers",
            "max-file-size",
            "no-conflict-markers",
            "no-env-files",
            "no-private-key",
            "no-secrets",
            "repository-files",
            "security-contact",
        ],
    ),
    (
        "rust",
        &[
            "cargo-lints-inherited",
            "deny-toml-present",
            "rust-toolchain-file",
            "workspace-lints-defined",
        ],
    ),
    (
        "ts",
        &[
            "app-requires-readme",
            "apps-are-leaves",
            "lockfile-committed",
            "package-requires-files",
            "versions-exact",
        ],
    ),
];

fn gitleaks_on_path() -> bool {
    std::process::Command::new("gitleaks")
        .arg("version")
        .output()
        .is_ok_and(|output| output.status.success())
}

/// `rules test layers/`, skipping the rules whose tool is missing unless CI requires the tools.
fn rules_test_args() -> Vec<&'static str> {
    let required = std::env::var_os("CODEBASE_REQUIRE_DELEGATE_TOOLS").is_some();
    if required {
        vec!["rules", "test", "layers/"]
    } else {
        vec!["rules", "test", "layers/", "--skip-missing-tools"]
    }
}

#[test]
fn rules_test_of_the_layers_exits_zero() -> Test {
    let output = codebase(&repo_root(), &rules_test_args())?;
    let stdout = out(&output);
    assert_eq!(
        code(&output),
        0,
        "stdout: {stdout}\nstderr: {}",
        err(&output)
    );
    let required = std::env::var_os("CODEBASE_REQUIRE_DELEGATE_TOOLS").is_some();
    for (layer, rules) in RULES {
        for rule in *rules {
            let ok = format!("ok   {layer}/{rule}\n");
            let skipped = format!("SKIP {layer}/{rule}");
            if *rule == "no-secrets" && !required && !gitleaks_on_path() {
                assert!(
                    stdout.contains(&skipped),
                    "gitleaks is not on the PATH, so {layer}/{rule} is skipped with a notice:\n{stdout}"
                );
            } else {
                assert!(stdout.contains(&ok), "{layer}/{rule} is not ok:\n{stdout}");
            }
        }
    }
    let total: usize = RULES.iter().map(|(_, rules)| rules.len()).sum();
    assert!(
        stdout.contains(&format!("{total} rules, 0 failed")),
        "the summary counts exactly the rules of the layers:\n{stdout}"
    );
    Ok(())
}

#[test]
fn every_rule_has_its_files_and_both_fixtures() {
    let layers = repo_root().join("layers");
    for (layer, rules) in RULES {
        let base = layers.join(layer);
        assert!(base.join("layer.toml").is_file(), "{layer}/layer.toml");
        assert!(
            base.join("migrations").is_dir(),
            "{layer} has a migrations/ folder (INI-0002 fills it)"
        );
        let listed: Vec<String> = fs::read_dir(base.join("rules"))
            .map(|entries| {
                let mut names: Vec<String> = entries
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect();
                names.sort();
                names
            })
            .unwrap_or_default();
        assert_eq!(
            listed,
            rules.iter().map(|r| (*r).to_owned()).collect::<Vec<_>>(),
            "the rules of layer {layer}"
        );
        for rule in *rules {
            let dir = base.join("rules").join(rule);
            for needed in ["rule.toml", "expect.toml"] {
                assert!(dir.join(needed).is_file(), "{layer}/{rule}/{needed}");
            }
            for fixture in ["pass", "fail"] {
                let files = tree(&dir.join(fixture)).unwrap_or_default();
                assert!(!files.is_empty(), "{layer}/{rule}/{fixture} has files");
            }
        }
    }
}

fn copy_tree(from: &Path, to: &Path) -> Test {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[test]
fn a_layer_rule_without_a_fail_fixture_fails_the_self_test() -> Test {
    let scratch = Scratch::new("layers-nofail")?;
    copy_tree(&repo_root().join("layers"), &scratch.0.join("layers"))?;
    fs::remove_dir_all(scratch.0.join("layers/rust/rules/deny-toml-present/fail"))?;
    let output = codebase(&scratch.0, &rules_test_args())?;
    let stdout = out(&output);
    assert_eq!(code(&output), 1, "stdout: {stdout}");
    assert!(stdout.contains("FAIL rust/deny-toml-present"), "{stdout}");
    assert!(stdout.contains("`fail` fixture is missing"), "{stdout}");
    Ok(())
}

#[test]
fn a_layer_rule_that_stops_firing_fails_the_self_test() -> Test {
    let scratch = Scratch::new("layers-silent")?;
    copy_tree(&repo_root().join("layers"), &scratch.0.join("layers"))?;
    // The `fail` fixture of the rule now conforms: the rule has nothing to say, and the
    // self-test must notice.
    let fail = scratch
        .0
        .join("layers/base/rules/claude-md-is-alias/fail/CLAUDE.md");
    fs::write(fail, "@AGENTS.md\n")?;
    let output = codebase(&scratch.0, &rules_test_args())?;
    let stdout = out(&output);
    assert_eq!(code(&output), 1, "stdout: {stdout}");
    assert!(stdout.contains("FAIL base/claude-md-is-alias"), "{stdout}");
    Ok(())
}

/// Every file of the layers as text, by path; binary files do not exist in a layer.
fn layer_texts() -> Result<BTreeMap<String, String>, Box<dyn std::error::Error>> {
    let mut texts = BTreeMap::new();
    for (path, bytes) in tree(&repo_root().join("layers"))? {
        texts.insert(path.clone(), String::from_utf8(bytes)?);
    }
    Ok(texts)
}

#[test]
fn new_rules_enter_at_warning_with_a_becomes_error_date() -> Test {
    let mut checked = 0;
    for (path, text) in layer_texts()? {
        let Some(rest) = path.strip_suffix("/rule.toml") else {
            continue;
        };
        let table: toml::Table = text.parse()?;
        let rules = table
            .get("rule")
            .and_then(toml::Value::as_array)
            .into_iter()
            .chain(
                table
                    .get("deps")
                    .and_then(|d| d.get("rule"))
                    .and_then(toml::Value::as_array),
            )
            .flatten();
        for rule in rules {
            let id = rule.get("id").and_then(toml::Value::as_str).unwrap_or("?");
            let severity = rule.get("severity").and_then(toml::Value::as_str);
            let becomes = rule.get("becomes_error").and_then(toml::Value::as_str);
            assert_ne!(
                severity,
                Some("error"),
                "{rest}: rule {id} starts at warning"
            );
            assert!(
                becomes.is_some() || id == "security-contact",
                "{rest}: rule {id} has a becomes_error date (only the security contact stays a warning)"
            );
            checked += 1;
        }
    }
    assert!(
        checked >= 12,
        "the rules of the layers were read ({checked})"
    );
    Ok(())
}

#[test]
fn the_security_contact_rule_is_a_warning_and_never_an_error() -> Test {
    let text =
        fs::read_to_string(repo_root().join("layers/base/rules/security-contact/rule.toml"))?;
    let table: toml::Table = text.parse()?;
    let rule = table
        .get("rule")
        .and_then(toml::Value::as_array)
        .and_then(|rules| rules.first())
        .ok_or("[[rule]]")?;
    assert_eq!(
        rule.get("severity").and_then(toml::Value::as_str),
        Some("warning")
    );
    assert!(
        rule.get("becomes_error").is_none(),
        "a placeholder contact must never turn into an error"
    );
    Ok(())
}

#[test]
fn the_layers_hold_no_real_address_and_do_not_mention_jig_or_bench() -> Test {
    for (path, text) in layer_texts()? {
        let lower = text.to_lowercase();
        for word in ["jig", "bench"] {
            assert!(
                !lower
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|token| token == word),
                "{path} mentions {word}"
            );
        }
        for token in text.split_whitespace() {
            let Some((local, domain)) = token.split_once('@') else {
                continue;
            };
            let looks_like_address = !local.is_empty()
                && !local.starts_with('"')
                && local
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-+".contains(c))
                && domain.contains('.');
            if looks_like_address {
                let domain = domain.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
                assert!(
                    domain.ends_with(".invalid"),
                    "{path}: `{token}` is not a placeholder address (`.invalid`)"
                );
            }
        }
    }
    Ok(())
}
