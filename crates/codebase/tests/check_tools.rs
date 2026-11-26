//! Milestone J3 acceptance check (MIS-0019): `codebase check` says what is wrong with the tool
//! entries of `codebase.lock`.
//!
//! Each test builds a small git repository and runs `codebase check`. The lock is
//! `tests/expect/tools/lock-two-tools.toml` (lines are those of that file): `acme-fmt` and
//! `acme-scan`, the second made from a manifest hash that is not the one of
//! `tests/fixtures/tools/valid/acme-scan.toml`, and two of its entries verified by trust on
//! first use. The text of the findings is in `tests/expect/tools/check-*.txt`.

mod support;

use std::error::Error;
use std::fs;
use std::path::Path;

use serde_json::Value;
use support::{Scratch, Test, code, codebase, err, git, init_repository, out, repo_root};

const TODAY: &str = "2026-11-26";

const FOUR_PLATFORMS: &str = "[toolchain]\nplatforms = [\"darwin-arm64\", \"darwin-x64\", \"linux-x64-gnu\", \"windows-x64\"]\n\n";

const THREE_TOOLS: &str =
    "[toolchain.tools]\nacme-fmt = \"2.0.1\"\nacme-lint = \"3.1.0\"\nacme-scan = \"1.4.2\"\n";

const TWO_TOOLS: &str = "[toolchain.tools]\nacme-fmt = \"2.0.1\"\nacme-scan = \"1.4.2\"\n";

fn fixture(path: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(repo_root().join(path))?.replace("\r\n", "\n"))
}

fn lock() -> Result<String, Box<dyn Error>> {
    fixture("tests/expect/tools/lock-two-tools.toml")
}

fn manifest() -> Result<String, Box<dyn Error>> {
    fixture("tests/fixtures/tools/valid/acme-scan.toml")
}

/// A committed repository with a contract (`schema = 1` and `contract`) and these files.
fn repo(contract: &str, files: &[(&str, &str)]) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("tools")?;
    fs::write(
        scratch.0.join("codebase.toml"),
        format!("schema = 1\n\n{contract}"),
    )?;
    for (path, content) in files {
        let full = scratch.0.join(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(full, content)?;
    }
    init_repository(&scratch.0)?;
    Ok(scratch)
}

fn check(dir: &Path, extra: &[&str]) -> Result<std::process::Output, Box<dyn Error>> {
    let mut args = vec!["check", "--today", TODAY];
    args.extend(extra);
    codebase(dir, &args)
}

/// What a finding says: code, severity, path, line.
type Finding = (String, String, String, Option<u64>);

fn findings(dir: &Path) -> Result<(i32, Vec<Finding>), Box<dyn Error>> {
    let output = check(dir, &["--format", "json"])?;
    let document: Value = serde_json::from_slice(&output.stdout)?;
    let list = document
        .get("findings")
        .and_then(Value::as_array)
        .ok_or("findings")?;
    let text = |finding: &Value, key: &str| {
        finding
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    Ok((
        code(&output),
        list.iter()
            .map(|finding| {
                (
                    text(finding, "code"),
                    text(finding, "severity"),
                    text(finding, "path"),
                    finding.get("line").and_then(Value::as_u64),
                )
            })
            .collect(),
    ))
}

fn found(code: &str, severity: &str, path: &str, line: Option<u64>) -> Finding {
    (code.to_owned(), severity.to_owned(), path.to_owned(), line)
}

fn expected_text(name: &str) -> Result<String, Box<dyn Error>> {
    fixture(&format!("tests/expect/tools/{name}"))
}

#[test]
fn a_missing_entry_a_stale_hash_and_a_tofu_entry_give_the_expected_findings() -> Test {
    let contract = format!("{FOUR_PLATFORMS}{THREE_TOOLS}");
    let scratch = repo(
        &contract,
        &[
            ("codebase.lock", &lock()?),
            ("tools/acme-scan.toml", &manifest()?),
        ],
    )?;
    let (exit, all) = findings(&scratch.0)?;
    assert_eq!(exit, 1);
    assert_eq!(
        all,
        [
            found("CBK-0453", "error", "codebase.lock", None),
            found("CBK-0449", "error", "codebase.lock", Some(39)),
            found("CBK-0452", "info", "codebase.lock", Some(54)),
            found("CBK-0452", "info", "codebase.lock", Some(59)),
        ]
    );
    let output = check(&scratch.0, &[])?;
    assert_eq!(out(&output), expected_text("check-all.txt")?);
    Ok(())
}

#[test]
fn tofu_alone_is_an_info_and_does_not_fail_the_check() -> Test {
    let scratch = repo(
        &format!("{FOUR_PLATFORMS}{TWO_TOOLS}"),
        &[("codebase.lock", &lock()?)],
    )?;
    let (exit, all) = findings(&scratch.0)?;
    assert_eq!(exit, 0, "{all:?}");
    assert_eq!(
        all,
        [
            found("CBK-0452", "info", "codebase.lock", Some(54)),
            found("CBK-0452", "info", "codebase.lock", Some(59)),
        ]
    );
    let output = check(&scratch.0, &[])?;
    assert_eq!(out(&output), expected_text("check-tofu-info.txt")?);
    Ok(())
}

#[test]
fn allow_tofu_false_turns_the_tofu_info_into_an_error() -> Test {
    let contract = format!("[policy.tools]\nallow_tofu = false\n\n{FOUR_PLATFORMS}{TWO_TOOLS}");
    let scratch = repo(&contract, &[("codebase.lock", &lock()?)])?;
    let (exit, all) = findings(&scratch.0)?;
    assert_eq!(exit, 1);
    assert_eq!(
        all,
        [
            found("CBK-0452", "error", "codebase.lock", Some(54)),
            found("CBK-0452", "error", "codebase.lock", Some(59)),
        ]
    );
    let output = check(&scratch.0, &[])?;
    assert_eq!(out(&output), expected_text("check-tofu-error.txt")?);
    Ok(())
}

#[test]
fn a_layer_can_forbid_trust_on_first_use() -> Test {
    let scratch = Scratch::new("tools-layer")?;
    let dir = &scratch.0;
    fs::create_dir_all(dir.join("layers/policy/rules/no-tofu"))?;
    fs::write(
        dir.join("layers/policy/layer.toml"),
        "name = \"policy\"\nversion = \"1.0.0\"\nschema = 1\n",
    )?;
    fs::write(
        dir.join("layers/policy/rules/no-tofu/rule.toml"),
        "schema = 1\n\n[policy.tools]\nallow_tofu = false\n",
    )?;
    // The repository itself says nothing, or even `true`: the layer's `false` wins.
    fs::write(
        dir.join("codebase.toml"),
        format!(
            "schema = 1\nextends = [\"path:layers/policy\"]\n\n[policy.tools]\nallow_tofu = true\n\n{FOUR_PLATFORMS}{TWO_TOOLS}"
        ),
    )?;
    let output = codebase(dir, &["lock"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    // The tools are added to the lock `codebase lock` wrote.
    let written = fs::read_to_string(dir.join("codebase.lock"))?.replace("\r\n", "\n");
    let tools = lock()?;
    let start = tools.find("[[tool]]").ok_or("tools")?;
    let end = tools.find("\n[files.").ok_or("files")?;
    let with_tools = format!("{written}\n{}", tools.get(start..end).ok_or("slice")?);
    fs::write(dir.join("codebase.lock"), with_tools)?;
    init_repository(dir)?;
    let (exit, all) = findings(dir)?;
    assert_eq!(exit, 1, "{all:?}");
    assert_eq!(
        all.iter()
            .map(|f| (f.0.as_str(), f.1.as_str()))
            .collect::<Vec<_>>(),
        [("CBK-0452", "error"), ("CBK-0452", "error")]
    );
    Ok(())
}

#[test]
fn codebase_lock_keeps_the_tools_of_the_lock_it_rewrites() -> Test {
    let scratch = Scratch::new("tools-relock")?;
    let dir = &scratch.0;
    fs::create_dir_all(dir.join("layers/policy"))?;
    fs::write(
        dir.join("layers/policy/layer.toml"),
        "name = \"policy\"\nversion = \"1.0.0\"\nschema = 1\n",
    )?;
    fs::write(
        dir.join("codebase.toml"),
        format!("schema = 1\nextends = [\"path:layers/policy\"]\n\n{TWO_TOOLS}"),
    )?;
    let output = codebase(dir, &["lock"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let tools = lock()?;
    let start = tools.find("[[tool]]").ok_or("tools")?;
    let end = tools.find("\n[files.").ok_or("files")?;
    let part = tools.get(start..end).ok_or("slice")?;
    let written = fs::read_to_string(dir.join("codebase.lock"))?.replace("\r\n", "\n");
    fs::write(dir.join("codebase.lock"), format!("{written}\n{part}"))?;
    let output = codebase(dir, &["lock"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let again = fs::read_to_string(dir.join("codebase.lock"))?.replace("\r\n", "\n");
    assert!(
        again.contains(part),
        "the tools are still in the lock:\n{again}"
    );
    Ok(())
}

#[test]
fn the_default_platforms_are_asked_when_the_contract_names_none() -> Test {
    let scratch = repo(
        TWO_TOOLS,
        &[
            ("codebase.lock", &lock()?),
            ("tools/acme-scan.toml", &manifest()?),
        ],
    )?;
    let (_, all) = findings(&scratch.0)?;
    // `linux-arm64-gnu` is a default platform, the manifest lists it and the lock lacks it.
    assert!(
        all.contains(&found("CBK-0450", "error", "codebase.lock", Some(36))),
        "{all:?}"
    );
    Ok(())
}

#[test]
fn an_entry_of_a_tool_the_contract_no_longer_lists_is_an_error() -> Test {
    let scratch = repo(
        &format!("{FOUR_PLATFORMS}[toolchain.tools]\nacme-fmt = \"2.0.1\"\n"),
        &[("codebase.lock", &lock()?)],
    )?;
    let (exit, all) = findings(&scratch.0)?;
    assert_eq!(exit, 1);
    assert!(
        all.contains(&found("CBK-0454", "error", "codebase.lock", Some(36))),
        "{all:?}"
    );
    // Without any `[toolchain.tools]`, a `[[tool]]` entry is enough to be checked.
    let scratch = repo("", &[("codebase.lock", &lock()?)])?;
    let (_, all) = findings(&scratch.0)?;
    let unlisted = all.iter().filter(|f| f.0 == "CBK-0454").count();
    assert_eq!(unlisted, 2, "{all:?}");
    Ok(())
}

#[test]
fn a_repository_with_no_tool_is_not_checked() -> Test {
    // No table of tools and no entry: nothing is said, with or without a lock.
    let scratch = repo("", &[])?;
    let (exit, all) = findings(&scratch.0)?;
    assert_eq!((exit, all), (0, vec![]));
    let layers = "version = 1\n\n[[layer]]\nname = \"base\"\nversion = \"1.0.0\"\nsource = \"path:x\"\ntree = \"t\"\n";
    let scratch = repo("", &[("codebase.lock", layers)])?;
    let (exit, all) = findings(&scratch.0)?;
    assert_eq!((exit, all), (0, vec![]));
    Ok(())
}

#[test]
fn a_tool_of_the_contract_with_no_lock_at_all_is_a_missing_entry() -> Test {
    let scratch = repo(TWO_TOOLS, &[])?;
    let (exit, all) = findings(&scratch.0)?;
    assert_eq!(exit, 1);
    assert_eq!(
        all,
        [
            found("CBK-0453", "error", "codebase.lock", None),
            found("CBK-0453", "error", "codebase.lock", None),
        ]
    );
    Ok(())
}

#[test]
fn a_tool_installed_from_another_source_has_no_lock_entry() -> Test {
    let contract = "[toolchain.tools]\nacme-wasm = { version = \"0.2.105\", source = \"cargo-binstall:acme-wasm-cli\" }\nacme-tidy = { from = \"acme-tidy.version\" }\n";
    let scratch = repo(contract, &[("acme-tidy.version", "1.0.0\n")])?;
    let (exit, all) = findings(&scratch.0)?;
    assert_eq!((exit, all), (0, vec![]));
    Ok(())
}

#[test]
fn an_unreadable_tool_entry_is_an_error_at_its_line() -> Test {
    let text = lock()?.replacen(
        "version = \"2.0.1\"\n",
        "version = \"2.0.1\"\nchannel = \"stable\"\n",
        1,
    );
    let scratch = repo(
        &format!("{FOUR_PLATFORMS}{TWO_TOOLS}"),
        &[("codebase.lock", &text)],
    )?;
    let (exit, all) = findings(&scratch.0)?;
    assert_eq!(exit, 1);
    assert_eq!(all, [found("CBK-0441", "error", "codebase.lock", Some(14))]);
    Ok(())
}

#[test]
fn an_entry_with_a_value_that_is_wrong_is_reported_with_its_own_code() -> Test {
    let text = lock()?.replacen("version = \"2.0.1\"", "version = \"latest\"", 1);
    let scratch = repo(
        &format!("{FOUR_PLATFORMS}{TWO_TOOLS}"),
        &[("codebase.lock", &text)],
    )?;
    let (exit, all) = findings(&scratch.0)?;
    assert_eq!(exit, 1);
    assert!(
        all.contains(&found("CBK-0446", "error", "codebase.lock", Some(13))),
        "{all:?}"
    );
    Ok(())
}

#[test]
fn a_manifest_that_is_not_valid_is_reported_at_the_manifest() -> Test {
    let scratch = repo(
        &format!("{FOUR_PLATFORMS}{TWO_TOOLS}"),
        &[
            ("codebase.lock", &lock()?),
            ("tools/acme-scan.toml", "schema = 2\n"),
        ],
    )?;
    let (exit, all) = findings(&scratch.0)?;
    assert_eq!(exit, 1);
    assert!(
        all.iter()
            .any(|f| f.0 == "CBK-0433" && f.2 == "tools/acme-scan.toml"),
        "{all:?}"
    );
    Ok(())
}

#[test]
fn the_name_of_a_tool_is_never_read_as_a_path() -> Test {
    // `tools/../outside.toml` is `outside.toml`: a name that is not a plain name finds no
    // manifest, so nothing is compared and nothing outside `tools/` is read.
    let text = lock()?.replacen("name = \"acme-scan\"", "name = \"../outside\"", 1);
    let scratch = repo(
        &format!(
            "{FOUR_PLATFORMS}[toolchain.tools]\nacme-fmt = \"2.0.1\"\n\"../outside\" = \"1.4.2\"\n"
        ),
        &[
            ("codebase.lock", &text),
            ("outside.toml", &manifest()?),
            ("tools/acme-fmt.toml", "this is not a manifest\n"),
        ],
    )?;
    let (_, all) = findings(&scratch.0)?;
    assert!(
        !all.iter().any(|f| f.0 == "CBK-0449" && f.3 == Some(39)),
        "the manifest outside tools/ was compared: {all:?}"
    );
    Ok(())
}

#[test]
fn the_contract_accepts_the_two_keys_and_refuses_an_unknown_platform() -> Test {
    let scratch = repo(
        "[policy.tools]\nallow_tofu = false\n\n[toolchain]\nplatforms = [\"darwin-arm64\", \"linux-x64-gnu\"]\n",
        &[],
    )?;
    let output = codebase(&scratch.0, &["check", "--contract"])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    let scratch = repo("[toolchain]\nplatforms = [\"darwin-riscv\"]\n", &[])?;
    let output = codebase(&scratch.0, &["check", "--contract"])?;
    assert_eq!(code(&output), 2, "{}{}", out(&output), err(&output));
    assert!(err(&output).contains("CBK-0108"), "{}", err(&output));
    Ok(())
}

#[test]
fn the_git_state_of_the_repository_is_not_touched() -> Test {
    let scratch = repo(
        &format!("{FOUR_PLATFORMS}{TWO_TOOLS}"),
        &[("codebase.lock", &lock()?)],
    )?;
    findings(&scratch.0)?;
    assert_eq!(git(&scratch.0, &["status", "--porcelain"])?, "");
    Ok(())
}
