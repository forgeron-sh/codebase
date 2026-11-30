//! Milestone J3 acceptance check (MIS-0022): `codebase setup --frozen` installs from the lock as
//! it is and fails, naming the tool and the platform, on what it lacks; `codebase.toml` and
//! `codebase.lock` are byte for byte the same after every `setup`, `tool outdated` and failed
//! `tool add`; `codebase tool outdated` says when the latest release differs from the pin, when
//! it is the pin, and when its answer was cached, for a `github-releases` and a `json-index`
//! source (the latter "not checked" before MIS-0031).

mod support;

use std::error::Error;
use std::fs;
use std::process::Output;

use support::toolcli::{
    ACME_B_INDEX_PATH, ACME_LATEST_PATH, Routes, Server, ToolRepo, acme_b_lock, acme_lock,
    acme_routes, all_routes, expected, fixture, no_loopback, release_json,
};
use support::{Test, code, err, out};

const PLATFORMS: [&str; 5] = [
    "darwin-arm64",
    "darwin-x64",
    "linux-x64-gnu",
    "linux-arm64-gnu",
    "windows-x64",
];

const CONTRACT: &str = "schema = 1\n\n# Pinned by hand.\n[toolchain.tools]\nacme = \"1.2.0\" # the scanner\nacme-b = \"2.0.0\"\n";

const ACME_C_LATEST_PATH: &str = "/api.github.com/repos/acme/acme-c/releases/latest";

/// The bytes of the contract and of the lock (`None` when absent).
type Files = (Option<Vec<u8>>, Option<Vec<u8>>);

/// The arguments of a run, and its variables.
type Run<'a> = (&'a [&'a str], &'a [(&'a str, &'a str)]);

fn files(repo: &ToolRepo) -> Files {
    (
        fs::read(repo.dir.join("codebase.toml")).ok(),
        fs::read(repo.dir.join("codebase.lock")).ok(),
    )
}

fn full_lock() -> Result<String, Box<dyn Error>> {
    Ok(format!(
        "version = 1\n\n{}\n{}",
        acme_lock("1.2.0", &PLATFORMS)?,
        acme_b_lock("2.0.0", &PLATFORMS)?
    ))
}

fn repo(label: &str, contract: &str, lock: Option<&str>) -> Result<ToolRepo, Box<dyn Error>> {
    let repo = ToolRepo::new(label, contract, &["acme", "acme-b", "acme-c"])?;
    if let Some(lock) = lock {
        repo.write("codebase.lock", lock)?;
    }
    Ok(repo)
}

/// Every route, the latest release of `acme-c`, and the index of `acme-b`, whose newest stable
/// version is its pin (a release candidate of the next one is listed first).
fn routes() -> Result<Routes, Box<dyn Error>> {
    let mut routes = all_routes()?;
    routes.push((ACME_C_LATEST_PATH.to_owned(), release_json("acme-c-3.1.0")));
    routes.push((
        ACME_B_INDEX_PATH.to_owned(),
        br#"[{"version": "v2.1.0-rc.1"}, {"version": "v2.0.0"}, {"version": "v1.0.0"}]"#.to_vec(),
    ));
    Ok(routes)
}

fn first_error_line(output: &Output) -> String {
    err(output).lines().next().unwrap_or_default().to_owned() + "\n"
}

#[test]
fn frozen_with_a_tool_missing_from_the_lock_names_it_and_changes_nothing() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(routes()?)?;
    let only_acme = format!("version = 1\n\n{}", acme_lock("1.2.0", &PLATFORMS)?);
    let repo = repo("frozen-tool", CONTRACT, Some(&only_acme))?;
    let before = files(&repo);
    let output = repo.run(
        Some(&server),
        &["setup", "--frozen", "--platform", "linux-x64-gnu"],
        &[],
    )?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert_eq!(
        first_error_line(&output),
        expected("frozen-missing-tool.txt")?
    );
    assert!(
        err(&output).contains("nothing was installed"),
        "{}",
        err(&output)
    );
    assert_eq!(files(&repo), before);
    assert_eq!(server.total(), 0, "nothing is downloaded");
    assert_eq!(repo.home_files("tools/acme")?, Vec::<String>::new());
    Ok(())
}

#[test]
fn frozen_with_a_platform_missing_from_the_lock_names_it_and_changes_nothing() -> Test {
    let contract = "schema = 1\n\n[toolchain.tools]\nacme = \"1.2.0\"\n";
    let lock = format!("version = 1\n\n{}", acme_lock("1.2.0", &["linux-x64-gnu"])?);
    let repo = repo("frozen-platform", contract, Some(&lock))?;
    let before = files(&repo);
    let output = repo.run(
        None,
        &["install", "--frozen", "--platform", "windows-x64"],
        &[],
    )?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert_eq!(
        first_error_line(&output),
        expected("frozen-missing-platform.txt")?
    );
    assert_eq!(files(&repo), before);
    Ok(())
}

#[test]
fn frozen_with_a_complete_lock_installs_and_writes_nothing() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(routes()?)?;
    let repo = repo("frozen-ok", CONTRACT, Some(&full_lock()?))?;
    let before = files(&repo);
    let output = repo.run(
        Some(&server),
        &["setup", "--frozen", "--platform", "linux-x64-gnu"],
        &[("CI", "true")],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        out(&output),
        expected("setup-first.txt")?.replace("{platform}", "linux-x64-gnu")
    );
    assert_eq!(files(&repo), before);
    // The downloads of the URLs of the lock, and nothing else.
    assert_eq!(server.total(), 2);
    Ok(())
}

/// A guard of J2 (it passes on the code of J2): what `--frozen` refuses, `setup` without it
/// locks, writing the lock.
#[test]
fn without_frozen_a_tool_missing_from_the_lock_is_locked_first() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(routes()?)?;
    let only_acme = format!("version = 1\n\n{}", acme_lock("1.2.0", &PLATFORMS)?);
    let repo = repo("unfrozen", CONTRACT, Some(&only_acme))?;
    let output = repo.run(
        Some(&server),
        &["setup", "--platform", "linux-x64-gnu"],
        &[],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(repo.read("codebase.lock"), Some(full_lock()?));
    assert_eq!(repo.read("codebase.toml"), Some(CONTRACT.to_owned()));
    Ok(())
}

#[test]
fn outdated_says_newer_equal_and_cached() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(routes()?)?;
    let contract = format!("{CONTRACT}acme-c = \"3.1.0\"\n");
    let repo = repo("outdated", &contract, None)?;
    let before = files(&repo);

    let first = repo.run(Some(&server), &["tool", "outdated"], &[])?;
    assert_eq!(code(&first), 10, "{}", err(&first));
    assert_eq!(out(&first), expected("outdated-first.txt")?);
    assert_eq!(server.count(ACME_LATEST_PATH), 1);
    assert_eq!(server.count(ACME_C_LATEST_PATH), 1);
    assert_eq!(server.count(ACME_B_INDEX_PATH), 1);
    assert_eq!(files(&repo), before);

    // Within 24 hours the answers come from `CODEBASE_HOME`, and the output says so.
    let cached = repo.run(Some(&server), &["tool", "outdated"], &[])?;
    assert_eq!(code(&cached), 10, "{}", err(&cached));
    assert_eq!(out(&cached), expected("outdated-cached.txt")?);
    assert_eq!(server.total(), 3);
    assert_eq!(files(&repo), before);

    // Every pin the latest release: exit 0.
    let current = contract.replace("acme = \"1.2.0\"", "acme = \"1.3.0\"");
    repo.write("codebase.toml", &current)?;
    let output = repo.run(Some(&server), &["tool", "outdated"], &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(out(&output), expected("outdated-current.txt")?);
    assert_eq!(server.total(), 3);
    assert_eq!(repo.read("codebase.toml"), Some(current));
    assert_eq!(repo.read("codebase.lock"), None);
    Ok(())
}

#[test]
fn the_contract_and_the_lock_are_unchanged_after_setup_outdated_and_failed_adds() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let mut routes: Routes = acme_routes(&["1.2.0", "1.3.0"], &["1.3.0"])?;
    routes.push((ACME_LATEST_PATH.to_owned(), release_json("v1.3.0")));
    routes.push((
        "/downloads.acme.example/acme-b/2.0.0/acme-b.zip".to_owned(),
        fixture("acme-b.zip")?,
    ));
    let server = Server::start(routes)?;
    let repo = repo("unchanged", CONTRACT, Some(&full_lock()?))?;
    let before = files(&repo);
    let runs: [Run<'_>; 7] = [
        (&["setup", "--platform", "linux-x64-gnu"], &[]),
        (&["setup", "--frozen", "--platform", "linux-x64-gnu"], &[]),
        (
            &[
                "install",
                "--frozen",
                "--offline",
                "--platform",
                "windows-x64",
            ],
            &[],
        ),
        (&["tool", "outdated"], &[]),
        (&["tool", "add", "acme@lts"], &[]),
        // The checksum file of 1.3.0 names another hash.
        (&["tool", "add", "acme@1.3.0"], &[]),
        (
            &["tool", "add", "acme@latest"],
            &[("CODEBASE_OFFLINE", "1")],
        ),
    ];
    for (args, env) in runs {
        let output = repo.run(Some(&server), args, env)?;
        assert_eq!(files(&repo), before, "after {args:?}: {}", err(&output));
    }
    Ok(())
}
