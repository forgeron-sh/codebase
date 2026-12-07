//! What the real-tool tests of the TypeScript formatters share (MIS-0101, `oxfmt_real.rs` and
//! `prettier_real.rs`): a repository with the layers `base` and `ts`, the fixture project of
//! `tests/fixtures/ts-format` as `packages/web`, and the helpers that run `format` and read what
//! it said. They reach the network and run only with `CODEBASE_NETWORK_TESTS=1`.

#![allow(dead_code)]

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::Output;

use serde_json::Value;

use super::toolcli::ToolRepo;
use super::{Test, code, copy_dir, err, init_repository, out, repo_root};

/// What neither tool would write at a width of 80 with double quotes, and the one file that is
/// as both would write it.
pub const DEFECTS: [&str; 2] = ["src/lib/long_line.ts", "src/single_quotes.ts"];

pub fn network(what: &str) -> bool {
    if std::env::var("CODEBASE_NETWORK_TESTS").as_deref() == Ok("1") {
        return true;
    }
    eprintln!("skipped: this test downloads {what}; set CODEBASE_NETWORK_TESTS=1");
    false
}

/// The platform of this machine, as a manifest says it (glibc on Linux).
pub fn host_platform() -> Result<&'static str, Box<dyn Error>> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Ok("linux-x64-gnu"),
        ("linux", "aarch64") => Ok("linux-arm64-gnu"),
        ("macos", "x86_64") => Ok("darwin-x64"),
        ("macos", "aarch64") => Ok("darwin-arm64"),
        (os, arch) => Err(format!("no platform for {os} {arch}").into()),
    }
}

pub fn ok(output: &Output, what: &str) -> Test {
    assert_eq!(
        code(output),
        0,
        "{what}\nstdout:\n{}\nstderr:\n{}",
        out(output),
        err(output)
    );
    Ok(())
}

/// `settings` is the right-hand side of `settings = ...` in `[capabilities.format]`.
fn contract(platform: &str, engine: &str, settings: &str) -> String {
    format!(
        "schema = 1\n\
         extends = [\"path:layers/base\", \"path:layers/ts\"]\n\
         \n\
         [toolchain]\n\
         platforms = [\"{platform}\"]\n\
         \n\
         [policy.tools]\n\
         allow_tofu = true\n\
         \n\
         [kinds.package]\n\
         paths = [\"packages/*\"]\n\
         requires_capabilities = [\"format\"]\n\
         \n\
         [capabilities.format]\n\
         engine = \"{engine}\"\n\
         settings = {settings}\n"
    )
}

pub const SETTINGS: &str = "{ line_width = 80, quotes = \"double\" }";

/// The repository: layers, the fixture project, the manifests of `manifests`
/// (`registry/tools/<name>.toml`), committed and locked. No tool is installed yet.
pub fn repository(
    label: &str,
    engine: &str,
    settings: &str,
    manifests: &[&str],
) -> Result<ToolRepo, Box<dyn Error>> {
    let platform = host_platform()?;
    let repo = ToolRepo::new(label, &contract(platform, engine, settings), &[])?;
    let root = repo_root();
    copy_dir(&root.join("layers"), &repo.dir.join("layers"))?;
    copy_dir(
        &root.join("tests/fixtures/ts-format/src"),
        &repo.dir.join("packages/web/src"),
    )?;
    repo.write(
        "package.json",
        "{ \"name\": \"swap\", \"private\": true, \"workspaces\": [\"packages/*\"] }\n",
    )?;
    repo.write(
        "packages/web/package.json",
        "{ \"name\": \"@swap/web\", \"version\": \"1.0.0\" }\n",
    )?;
    for name in manifests {
        repo.write(
            &format!("tools/{name}.toml"),
            &fs::read_to_string(root.join(format!("registry/tools/{name}.toml")))?,
        )?;
    }
    init_repository(&repo.dir)?;
    Ok(repo)
}

/// `tool add <tool>@<version>`, `lock` and `setup`: the tool is in the store of the repository.
pub fn install(repo: &ToolRepo, tools: &[(&str, &str)]) -> Test {
    // The layers are pinned first: `tool add` refuses a contract that extends unpinned layers.
    ok(&repo.run(None, &["lock"], &[])?, "lock the layers")?;
    for (name, version) in tools {
        let added = repo.run(None, &["tool", "add", &format!("{name}@{version}")], &[])?;
        ok(&added, &format!("tool add {name}@{version}"))?;
    }
    ok(&repo.run(None, &["setup"], &[])?, "setup")?;
    Ok(())
}

/// The lock holds `name` at `version` for this platform, from `url`, by trust on first use (the
/// vendor publishes no checksum file), with the SHA-256 that the table written by hand
/// (`tests/expect/registry/<table>`) says for that URL.
pub fn assert_locked(repo: &ToolRepo, name: &str, version: &str, url: &str, table: &str) -> Test {
    let lock = super::parse_toml(&repo.read("codebase.lock").ok_or("no codebase.lock")?)?;
    let tool = lock
        .get("tool")
        .and_then(toml::Value::as_array)
        .and_then(|tools| {
            tools
                .iter()
                .find(|tool| tool.get("name").and_then(toml::Value::as_str) == Some(name))
        })
        .ok_or_else(|| format!("no {name} in the lock"))?;
    assert_eq!(
        tool.get("version").and_then(toml::Value::as_str),
        Some(version)
    );
    let entry = tool
        .get("platform")
        .and_then(|platforms| platforms.get(host_platform().ok()?))
        .ok_or("no lock entry for this platform")?;
    assert_eq!(entry.get("url").and_then(toml::Value::as_str), Some(url));
    let verified: Vec<&str> = entry
        .get("verified")
        .and_then(toml::Value::as_array)
        .map(|v| v.iter().filter_map(toml::Value::as_str).collect())
        .unwrap_or_default();
    assert_eq!(verified, ["tofu"], "no checksum file, no signature");
    let digest = entry
        .get("sha256")
        .and_then(toml::Value::as_str)
        .unwrap_or_default();
    let expected = fs::read_to_string(repo_root().join("tests/expect/registry").join(table))?;
    assert!(
        expected
            .lines()
            .any(|line| line.contains(url) && line.ends_with(digest)),
        "{url} {digest}"
    );
    Ok(())
}

/// The diagnostics of the task `packages/web#format` of `codebase run format`, and its exit
/// code.
pub fn run_format(repo: &ToolRepo) -> Result<(i32, Vec<Value>, Output), Box<dyn Error>> {
    let file = repo.dir.join("run.json");
    drop(fs::remove_file(&file));
    let output = repo.run(
        None,
        &[
            "run",
            "format",
            "--no-cache",
            "--json",
            &file.display().to_string(),
        ],
        &[],
    )?;
    let document: Value = serde_json::from_str(&fs::read_to_string(&file).map_err(|e| {
        format!(
            "no run.json ({e})\nstdout:\n{}\nstderr:\n{}",
            out(&output),
            err(&output)
        )
    })?)?;
    let task = document
        .get("tasks")
        .and_then(Value::as_array)
        .and_then(|tasks| {
            tasks
                .iter()
                .find(|task| task["id"] == "packages/web#format")
        })
        .ok_or_else(|| {
            format!(
                "no task packages/web#format\nstdout:\n{}\nstderr:\n{}",
                out(&output),
                err(&output)
            )
        })?;
    let diagnostics = task["diagnostics"].as_array().cloned().unwrap_or_default();
    Ok((code(&output), diagnostics, output))
}

/// The `(path, severity)` pairs of the diagnostics.
pub fn paths(diagnostics: &[Value]) -> BTreeSet<(String, String)> {
    diagnostics
        .iter()
        .map(|d| {
            (
                d["path"].as_str().unwrap_or_default().to_owned(),
                d["severity"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

/// The two defects, as a width of 80 and double quotes give them.
pub fn expected() -> BTreeSet<(String, String)> {
    DEFECTS
        .iter()
        .map(|path| ((*path).to_owned(), "warning".to_owned()))
        .collect()
}

/// The two files written as both tools write them at a width of 80 with double quotes.
pub fn format_the_defects(dir: &Path) -> Test {
    fs::write(
        dir.join("packages/web/src/single_quotes.ts"),
        "export const greeting = \"hello\";\n\nexport function shout(text: string) {\n  return text.toUpperCase() + \"!\";\n}\n",
    )?;
    fs::write(
        dir.join("packages/web/src/lib/long_line.ts"),
        "export const names = [\n  \"alpha\",\n  \"bravo\",\n  \"charlie\",\n  \"delta\",\n  \"echo\",\n  \"foxtrot\",\n  \"golf\",\n  \"hotel\",\n];\n",
    )?;
    Ok(())
}

/// What `codebase run format` says for the fixture, whatever the engine: the two defects at a
/// width of 80, then nothing once they are written as the tool writes them, and the settings
/// are what decides (a width of 100 accepts the long line, a stray config of the tree is not
/// read).
pub fn the_settings_decide(repo: &ToolRepo, engine: &str, version: &str) -> Test {
    // 1. The two defects, at a width of 80 with double quotes.
    let (exit, found, output) = run_format(repo)?;
    assert_eq!(exit, 1, "{}{}", out(&output), err(&output));
    assert_eq!(
        paths(&found),
        expected(),
        "{}{}",
        out(&output),
        err(&output)
    );
    for d in &found {
        assert_eq!(d["engine"], engine);
        assert_eq!(d["engine_version"], version);
        assert_eq!(d["capability"], "format");
    }
    let text = format!("{}{}", out(&output), err(&output));
    assert!(text.contains("CBK-0664"), "{text}");
    assert!(text.contains(engine), "the engine is named: {text}");
    assert!(!text.contains("src/clean.ts"), "{text}");

    // 2. A width of 100 accepts the line of 96 columns: only the quotes and the layout of the
    // other file remain.
    let contract = repo.read("codebase.toml").ok_or("no codebase.toml")?;
    repo.write(
        "codebase.toml",
        &contract.replace("line_width = 80", "line_width = 100"),
    )?;
    let (exit, found, output) = run_format(repo)?;
    assert_eq!(exit, 1, "{}{}", out(&output), err(&output));
    let wanted = BTreeSet::from([("src/single_quotes.ts".to_owned(), "warning".to_owned())]);
    assert_eq!(paths(&found), wanted, "{}{}", out(&output), err(&output));
    repo.write("codebase.toml", &contract)?;

    // 3. Written as the tool writes them, at a width of 80, the project passes. The stray
    // config of the tree, at a width of 10, is not read: the rendered one is.
    format_the_defects(&repo.dir)?;
    for stray in [".oxfmtrc.json", ".prettierrc"] {
        repo.write(&format!("packages/web/{stray}"), "{ \"printWidth\": 10 }\n")?;
    }
    let (exit, found, output) = run_format(repo)?;
    assert_eq!(exit, 0, "{}{}", out(&output), err(&output));
    assert!(found.is_empty(), "{found:?}");
    Ok(())
}
