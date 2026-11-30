//! Milestone J3 acceptance check (MIS-0032): Bun installs and runs from the real downloads of
//! its GitHub releases, through `registry/tools/bun.toml` copied into a temporary repository,
//! and `latest` is read from the real tags of its repository with `git ls-remote`. It reaches
//! the network, so it runs only with `CODEBASE_NETWORK_TESTS=1` (the CI job of
//! `.github/workflows/tools-real.yml`) and is skipped, with a message, otherwise.
//!
//! The repositories and the store homes (`CODEBASE_HOME`) are all inside the test's own
//! temporary directory, removed at the end. `tool add bun@latest` downloads the zip of one
//! platform (about 50 MB) to hash it; `tool add bun@1.4.5` the zips of the eight platforms
//! (about 390 MB); `setup` the one of the host again.

mod support;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use support::toolcli::ToolRepo;
use support::{Test, code, err, init_repository, out};

/// The newest release on the day the manifest was written (registry/tools/README.md).
const VERSION: &str = "1.4.5";
const PLATFORMS: [&str; 8] = [
    "darwin-arm64",
    "darwin-x64",
    "linux-x64-gnu",
    "linux-x64-musl",
    "linux-arm64-gnu",
    "linux-arm64-musl",
    "windows-x64",
    "windows-arm64",
];
const RELEASES: &str = "https://github.com/oven-sh/bun/releases/download/";
const REPOSITORY: &str = "https://github.com/oven-sh/bun.git";

fn network() -> bool {
    if std::env::var("CODEBASE_NETWORK_TESTS").as_deref() == Ok("1") {
        return true;
    }
    eprintln!(
        "skipped: this test downloads Bun from its GitHub releases; set CODEBASE_NETWORK_TESTS=1"
    );
    false
}

/// A task of `codebase run` (always a strict environment) that runs the bun of the store.
const TASK: &str =
    "[tasks.uuid]\nfor = \"*\"\nrun = '''bun -e \"process.stdout.write(crypto.randomUUID())\"'''\n";

fn contract(platforms: &[&str], task: bool) -> String {
    let platforms: Vec<String> = platforms.iter().map(|p| format!("\"{p}\"")).collect();
    let mut text = format!(
        "schema = 1\n\n[toolchain]\nplatforms = [{}]\n\n[policy.tools]\nallow_tofu = true\n",
        platforms.join(", ")
    );
    if task {
        text.push('\n');
        text.push_str(TASK);
    }
    text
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

fn copy_manifest(repo: &ToolRepo) -> Test {
    repo.write(
        "tools/bun.toml",
        &fs::read_to_string(support::repo_root().join("registry/tools/bun.toml"))?,
    )
}

/// `X.Y.Z` as three numbers, or `None`.
fn numbers(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.split('.').map(|part| part.parse::<u64>().ok());
    let numbers = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(numbers)
}

/// The path `bun` printed is inside the tree of the store.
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

/// `latest` is read from the real tags `bun-v<version>` through `git ls-remote`, never the old
/// `v0.1.1` of the repository (NB-0049). One platform only is locked: the version is the point.
#[test]
fn latest_of_bun_is_its_newest_bun_v_tag() -> Test {
    if !network() {
        return Ok(());
    }
    let repo = ToolRepo::new("bun-latest", &contract(&["linux-x64-gnu"], false), &[])?;
    init_repository(&repo.dir)?;
    copy_manifest(&repo)?;
    let added = repo.run(None, &["tool", "add", "bun@latest"], &[])?;
    ok(&added, "tool add bun@latest")?;
    let printed = out(&added);
    let first = printed.lines().next().unwrap_or_default();
    let latest = first
        .strip_prefix("bun: `latest` is ")
        .and_then(|rest| rest.split_once(' '))
        .map(|(version, _)| version)
        .ok_or_else(|| format!("not the line of `latest`: {printed}"))?;
    assert_eq!(
        first,
        format!("bun: `latest` is {latest} (tag `bun-v{latest}` of {REPOSITORY})")
    );
    let found = numbers(latest).ok_or_else(|| format!("not X.Y.Z: {latest}"))?;
    let floor = numbers(VERSION).ok_or("VERSION is not X.Y.Z")?;
    assert!(found >= floor, "`latest` is {latest}, older than {VERSION}");
    let contract = repo.read("codebase.toml").ok_or("no codebase.toml")?;
    assert!(
        contract.contains(&format!("bun = \"{latest}\"")),
        "{contract}"
    );
    Ok(())
}

#[test]
fn bun_installs_and_runs_from_the_real_downloads() -> Test {
    if !network() {
        return Ok(());
    }
    let repo = ToolRepo::new("bun", &contract(&PLATFORMS, true), &[])?;
    // One project, `packages/a`, for the task of `codebase run`.
    repo.write(
        "package.json",
        "{\n  \"name\": \"bun-real\",\n  \"private\": true,\n  \"workspaces\": [\"packages/*\"]\n}\n",
    )?;
    fs::create_dir_all(repo.dir.join("packages/a"))?;
    repo.write(
        "packages/a/package.json",
        "{\n  \"name\": \"a\",\n  \"version\": \"1.0.0\"\n}\n",
    )?;
    init_repository(&repo.dir)?;
    copy_manifest(&repo)?;

    // Locked for every platform of the manifest, each checked against SHASUMS256.txt.
    let added = repo.run(None, &["tool", "add", &format!("bun@{VERSION}")], &[])?;
    ok(&added, "tool add")?;
    let lock = support::parse_toml(&repo.read("codebase.lock").ok_or("no codebase.lock")?)?;
    let tools = lock
        .get("tool")
        .and_then(toml::Value::as_array)
        .ok_or("no [[tool]]")?;
    let bun = tools.first().ok_or("an empty [[tool]]")?;
    assert_eq!(
        bun.get("version").and_then(toml::Value::as_str),
        Some(VERSION)
    );
    for platform in PLATFORMS {
        let entry = bun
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
            url.starts_with(&format!("{RELEASES}bun-v{VERSION}/bun-")),
            "{platform}: {url}"
        );
    }

    ok(&repo.run(None, &["setup"], &[])?, "setup")?;

    let version = exec(&repo, &["--", "bun", "--version"])?;
    ok(&version, "bun --version")?;
    assert_eq!(out(&version).trim(), VERSION);

    // The bun that runs is the one of the store.
    let store = fs::canonicalize(repo.home.join("tools").join("bun").join(VERSION))?;
    let script = "process.stdout.write(process.execPath)";
    let plain = exec(&repo, &["--", "bun", "-e", script])?;
    ok(&plain, "exec bun -e")?;
    assert_in_store(&out(&plain), &store)?;

    // The strict environment: bun starts, has its cryptography, and is the one of the store.
    let strict = exec(
        &repo,
        &[
            "--strict",
            "--",
            "bun",
            "-e",
            "console.log(crypto.randomUUID())",
        ],
    )?;
    ok(&strict, "exec --strict bun -e")?;
    let uuid = out(&strict);
    assert!(is_uuid(uuid.trim()), "not a UUID: {uuid}");
    let strict = exec(&repo, &["--strict", "--", "bun", "-e", script])?;
    ok(&strict, "exec --strict bun -e execPath")?;
    assert_in_store(&out(&strict), &store)?;

    // A task of `codebase run`, whose environment is always strict, runs bun.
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
