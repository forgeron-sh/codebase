//! Milestone J3 acceptance check (MIS-0029): Node.js installs and runs from the real downloads
//! of nodejs.org, through `registry/tools/node.toml` copied into a temporary repository. It
//! reaches the network, so it runs only with `CODEBASE_NETWORK_TESTS=1` (the CI job of
//! `.github/workflows/tools-real.yml`) and is skipped, with a message, otherwise.
//!
//! The repository and the store home (`CODEBASE_HOME`) are both inside the test's own temporary
//! directory, removed at the end. `tool add` downloads the archive of each of the seven
//! platforms (about 360 MB) to hash it; `setup` downloads the one of the host again.
//!
//! Milestone J2 (MIS-0030): `exec --strict` runs `node` (with its cryptography), `npm` and `npx`,
//! and a task of `codebase run` runs `node`, on the three systems.

mod support;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use support::toolcli::ToolRepo;
use support::{Test, code, err, init_repository, out};

const VERSION: &str = "24.22.3";
/// The `npm` of v24.22.3, as `https://nodejs.org/dist/index.json` lists it.
const NPM: &str = "11.19.1";
const PLATFORMS: [&str; 7] = [
    "darwin-arm64",
    "darwin-x64",
    "linux-x64-gnu",
    "linux-x64-musl",
    "linux-arm64-gnu",
    "windows-x64",
    "windows-arm64",
];

fn network() -> bool {
    if std::env::var("CODEBASE_NETWORK_TESTS").as_deref() == Ok("1") {
        return true;
    }
    eprintln!("skipped: this test downloads Node.js from nodejs.org; set CODEBASE_NETWORK_TESTS=1");
    false
}

/// A task of `codebase run` (always a strict environment) that runs the node of the store.
const TASK: &str = "[tasks.uuid]\nfor = \"*\"\nrun = '''node -e \"process.stdout.write(require('crypto').randomUUID())\"'''\n";

fn contract() -> String {
    let platforms: Vec<String> = PLATFORMS.iter().map(|p| format!("\"{p}\"")).collect();
    format!(
        "schema = 1\n\n[toolchain]\nplatforms = [{}]\n\n[policy.tools]\nallow_tofu = true\n\n{TASK}",
        platforms.join(", ")
    )
}

fn ok(output: &Output, what: &str) -> Test {
    assert_eq!(
        code(output),
        0,
        "{what}\nstdout:\n{}\nstderr:\n{}",
        out(output),
        err(output)
    );
    Ok(())
}

fn exec(repo: &ToolRepo, args: &[&str]) -> Result<Output, Box<dyn Error>> {
    let mut all = vec!["exec"];
    all.extend_from_slice(args);
    repo.run(None, &all, &[])
}

/// The path `node` printed is inside the tree of the store.
fn assert_in_store(printed: &str, store: &Path) -> Test {
    let exec_path = fs::canonicalize(PathBuf::from(printed.trim()))?;
    assert!(
        exec_path.starts_with(store),
        "{} is not in {}",
        exec_path.display(),
        store.display()
    );
    Ok(())
}

/// Every path under `dir`, files and directories, sorted.
fn listing(dir: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut out = Vec::new();
    if dir.exists() {
        for entry in fs::read_dir(dir)? {
            out.push(entry?.path());
        }
    }
    out.sort();
    Ok(out)
}

#[test]
fn node_npm_and_npx_install_and_run_from_the_real_downloads() -> Test {
    if !network() {
        return Ok(());
    }
    let repo = ToolRepo::new("node", &contract(), &[])?;
    // One project, `packages/a`, for the task of `codebase run`.
    repo.write(
        "package.json",
        "{\n  \"name\": \"node-real\",\n  \"private\": true,\n  \"workspaces\": [\"packages/*\"]\n}\n",
    )?;
    fs::create_dir_all(repo.dir.join("packages/a"))?;
    repo.write(
        "packages/a/package.json",
        "{\n  \"name\": \"a\",\n  \"version\": \"1.0.0\"\n}\n",
    )?;
    init_repository(&repo.dir)?;
    repo.write(
        "tools/node.toml",
        &fs::read_to_string(support::repo_root().join("registry/tools/node.toml"))?,
    )?;

    // Locked for every platform of the manifest, each checked against SHASUMS256.txt.
    let added = repo.run(None, &["tool", "add", &format!("node@{VERSION}")], &[])?;
    ok(&added, "tool add")?;
    let lock = support::parse_toml(&repo.read("codebase.lock").ok_or("no codebase.lock")?)?;
    let tools = lock
        .get("tool")
        .and_then(toml::Value::as_array)
        .ok_or("no [[tool]]")?;
    let node = tools.first().ok_or("an empty [[tool]]")?;
    assert_eq!(
        node.get("version").and_then(toml::Value::as_str),
        Some(VERSION)
    );
    for platform in PLATFORMS {
        let entry = node
            .get("platform")
            .and_then(|table| table.get(platform))
            .ok_or_else(|| format!("no lock entry for {platform}"))?;
        let verified = entry.get("verified").and_then(toml::Value::as_array);
        assert_eq!(
            verified.map(|v| v.iter().filter_map(toml::Value::as_str).collect::<Vec<_>>()),
            Some(vec!["checksums:sha256sum"]),
            "{platform}"
        );
        let url = entry.get("url").and_then(toml::Value::as_str).unwrap_or("");
        assert!(
            url.starts_with(&format!(
                "https://nodejs.org/dist/v{VERSION}/node-v{VERSION}-"
            )),
            "{platform}: {url}"
        );
    }

    ok(&repo.run(None, &["setup"], &[])?, "setup")?;

    let version = exec(&repo, &["--", "node", "--version"])?;
    ok(&version, "node --version")?;
    assert_eq!(out(&version).trim(), format!("v{VERSION}"));

    // npm and npx are the links of `bin/` (Unix) or the `.cmd` files (Windows) next to `node`.
    let npm = exec(&repo, &["--", "npm", "--version"])?;
    ok(&npm, "npm --version")?;
    let npx = exec(&repo, &["--", "npx", "--version"])?;
    ok(&npx, "npx --version")?;
    assert_eq!(out(&npm).trim(), NPM);
    assert_eq!(out(&npx).trim(), NPM);

    // The node that runs is the one of the store: without --strict on every system, and with
    // --strict where it can start (below).
    let store = fs::canonicalize(repo.home.join("tools").join("node").join(VERSION))?;
    let script = "process.stdout.write(process.execPath)";
    let plain = exec(&repo, &["--", "node", "-e", script])?;
    ok(&plain, "exec node -e")?;
    assert_in_store(&out(&plain), &store)?;

    // The strict environment, on every system (MIS-0030: on Windows it keeps `SystemRoot`,
    // without which Node aborts at start-up): node starts, has its cryptography, and is the one
    // of the store; npm and npx start.
    let script = "process.stdout.write(process.execPath + '\\n' + require('crypto').randomUUID())";
    let strict = exec(&repo, &["--strict", "--", "node", "-e", script])?;
    ok(&strict, "exec --strict node")?;
    let printed = out(&strict);
    let mut lines = printed.lines();
    assert_in_store(lines.next().unwrap_or_default(), &store)?;
    let uuid = lines.next().unwrap_or_default();
    assert!(is_uuid(uuid), "not a UUID: {printed}");
    let npm = exec(&repo, &["--strict", "--", "npm", "--version"])?;
    ok(&npm, "exec --strict npm --version")?;
    assert_eq!(out(&npm).trim(), NPM);
    let npx = exec(&repo, &["--strict", "--", "npx", "--version"])?;
    ok(&npx, "exec --strict npx --version")?;
    assert_eq!(out(&npx).trim(), NPM);

    // A task of `codebase run`, whose environment is always strict, runs node.
    let run = repo.run(None, &["run", "uuid"], &[])?;
    ok(&run, "codebase run uuid")?;
    let printed = out(&run);
    let task_uuid = printed
        .lines()
        .find_map(|line| line.strip_prefix("packages/a#uuid | "))
        .unwrap_or_default()
        .trim();
    assert!(is_uuid(task_uuid), "no UUID from the task: {printed}");

    // Frozen and offline: everything is there, nothing is downloaded. A proxy that refuses every
    // connection stands behind `--offline`, so that a request would fail the run.
    let kept = listing(&repo.home.join("tools").join(".downloads"))?;
    let frozen = repo.run(
        None,
        &["setup", "--frozen", "--offline"],
        &[
            ("HTTPS_PROXY", "http://127.0.0.1:9"),
            ("https_proxy", "http://127.0.0.1:9"),
            ("NO_PROXY", ""),
            ("no_proxy", ""),
        ],
    )?;
    ok(&frozen, "setup --frozen --offline")?;
    assert_eq!(listing(&repo.home.join("tools").join(".downloads"))?, kept);
    Ok(())
}

/// True when `text` is a UUID as `crypto.randomUUID()` writes it: 8-4-4-4-12 hexadecimal digits.
fn is_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.iter().map(|group| group.len()).eq([8, 4, 4, 4, 12])
        && groups
            .iter()
            .all(|group| group.chars().all(|c| c.is_ascii_hexdigit()))
}
