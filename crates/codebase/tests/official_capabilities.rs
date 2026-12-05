//! MIS-0099 K4: the base layer defines the official capabilities `format`, `lint` and `test`,
//! and a repository that extends it can require them (DEC-0071). No official kind requires one
//! yet, and no capability recommends an engine: this repository stays strict-clean.

mod support;

use std::fs;

use serde_json::Value;
use support::{Scratch, Test, code, codebase, err, git, out, repo_root};

#[test]
fn the_base_layer_defines_format_lint_and_test() -> Test {
    let dir = repo_root().join("layers/base/capabilities");
    let mut names: Vec<String> = fs::read_dir(&dir)?
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["format.toml", "lint.toml", "test.toml"]);
    // The model reads them with the rest of the contract: a repository that extends `base`
    // and requires the three has a line for each, with no engine.
    let scratch = Scratch::new("official-caps")?;
    let root = &scratch.0;
    fs::write(
        root.join("package.json"),
        "{ \"name\": \"x\", \"private\": true, \"workspaces\": [\"packages/*\"] }\n",
    )?;
    fs::create_dir_all(root.join("packages/a"))?;
    fs::write(
        root.join("packages/a/package.json"),
        "{ \"name\": \"@x/a\", \"version\": \"1.0.0\" }\n",
    )?;
    let layers = root.join("layers");
    fs::create_dir_all(&layers)?;
    support::copy_dir(&repo_root().join("layers/base"), &layers.join("base"))?;
    fs::write(
        root.join("codebase.toml"),
        "schema = 1\nextends = [\"path:layers/base\"]\n\n[kinds.lib]\npaths = [\"packages/*\"]\n\
         requires_capabilities = [\"format\", \"lint\", \"test\"]\n",
    )?;
    git(root, &["init", "-q"])?;
    let locked = codebase(root, &["lock"])?;
    assert_eq!(code(&locked), 0, "{}", err(&locked));
    git(root, &["add", "-A"])?;
    git(root, &["commit", "-q", "-m", "fixture"])?;
    let output = codebase(root, &["capabilities", "--json", "--today", "2027-01-10"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let report: Value = serde_json::from_str(&out(&output))?;
    let lines = report["projects"]
        .as_array()
        .and_then(|all| all.iter().find(|p| p["project"] == "packages/a"))
        .and_then(|p| p["capabilities"].as_array())
        .ok_or("no capabilities of packages/a")?;
    let found: Vec<(&str, &str)> = lines
        .iter()
        .filter_map(|l| Some((l["capability"].as_str()?, l["status"].as_str()?)))
        .collect();
    assert_eq!(
        found,
        [
            ("format", "no-engine"),
            ("lint", "no-engine"),
            ("test", "no-engine")
        ]
    );
    // And `check` says so, as a warning, with the three codes the user needs.
    let output = codebase(root, &["check", "--today", "2027-01-10"])?;
    assert_eq!(code(&output), 0, "a warning: {}", out(&output));
    assert_eq!(
        out(&output).matches("CBK-0326").count(),
        3,
        "{}",
        out(&output)
    );
    Ok(())
}
