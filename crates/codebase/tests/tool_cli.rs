//! Milestone J1 acceptance check (MIS-0022): `codebase tool add` pins a tool in
//! `codebase.toml`, keeping its comments, and writes its lock entry for every platform of the
//! contract that the manifest lists, against a loopback server that stands in for the releases
//! API, the artifacts and the checksum file. What it refuses, it refuses with nothing written.
//!
//! The contract is `tests/fixtures/toolcli/contract.toml`: four platforms, one of them
//! (`linux-x64-musl`) not listed by the manifest of `acme`. The expected outputs are in
//! `tests/expect/toolcli/add-*`.

mod support;

use std::error::Error;
use std::process::Output;

use codebase_fetch::codes as fetch_codes;
use codebase_store::codes as store_codes;
use support::toolcli::{
    ACME_JSON_INDEX_PATH, ACME_LATEST_PATH, Server, ToolRepo, acme_json_routes, acme_lock,
    acme_routes, all_routes, expected, fixture, no_loopback, release_json, status_route, zip_lock,
};
use support::{Test, code, err, init_repository, out};

const LOCKED: [&str; 3] = ["darwin-arm64", "linux-x64-gnu", "windows-x64"];

fn contract() -> Result<String, Box<dyn Error>> {
    Ok(String::from_utf8(fixture("contract.toml")?)?.replace("\r\n", "\n"))
}

/// A git repository with the contract and both manifests.
fn repo(label: &str, contract: &str) -> Result<ToolRepo, Box<dyn Error>> {
    let repo = ToolRepo::new(label, contract, &["acme", "acme-b"])?;
    init_repository(&repo.dir)?;
    Ok(repo)
}

fn add(repo: &ToolRepo, server: Option<&Server>, tool: &str) -> Result<Output, Box<dyn Error>> {
    repo.run(server, &["tool", "add", tool], &[])
}

/// The first line of what the command printed on stderr.
fn first_error_line(output: &Output) -> String {
    err(output).lines().next().unwrap_or_default().to_owned() + "\n"
}

/// `codebase check` on the repository passes.
fn check_is_clean(repo: &ToolRepo) -> Test {
    let output = repo.run(None, &["check", "--today", "2026-11-28"], &[])?;
    assert_eq!(code(&output), 0, "{}{}", out(&output), err(&output));
    Ok(())
}

fn lock_of(version: &str) -> Result<String, Box<dyn Error>> {
    Ok(format!("version = 1\n\n{}", acme_lock(version, &LOCKED)?))
}

#[test]
fn an_exact_version_is_pinned_and_locked_for_the_platforms_the_manifest_lists() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(all_routes()?)?;
    let repo = repo("exact", &contract()?)?;
    let output = add(&repo, Some(&server), "acme@1.2.0")?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(out(&output), expected("add-exact.txt")?);
    // The comments and the order of the contract are kept; the table is added after
    // `[toolchain]`.
    assert_eq!(
        repo.read("codebase.toml"),
        Some(expected("add-exact.toml")?)
    );
    assert_eq!(repo.read("codebase.lock"), Some(lock_of("1.2.0")?));
    // No request to the releases API for an exact version.
    assert_eq!(server.count(ACME_LATEST_PATH), 0);
    check_is_clean(&repo)
}

#[test]
fn latest_is_resolved_by_the_releases_api_and_written_as_the_exact_version() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(all_routes()?)?;
    let repo = repo("latest", &contract()?)?;
    let output = add(&repo, Some(&server), "acme@latest")?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(out(&output), expected("add-latest.txt")?);
    assert_eq!(server.count(ACME_LATEST_PATH), 1);
    assert_eq!(
        repo.read("codebase.toml"),
        Some(expected("add-exact.toml")?.replace("1.2.0", "1.3.0"))
    );
    assert_eq!(repo.read("codebase.lock"), Some(lock_of("1.3.0")?));
    check_is_clean(&repo)
}

#[test]
fn the_api_base_comes_from_the_option_or_the_environment() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let mut routes = acme_routes(&["1.2.0"], &[])?;
    routes.push((
        "/ghe.acme.example/api/v3/repos/acme/acme/releases/latest".to_owned(),
        release_json("v1.2.0"),
    ));
    routes.push((
        "/api.acme.example/repos/acme/acme/releases/latest".to_owned(),
        release_json("v1.2.0"),
    ));
    let server = Server::start(routes)?;

    let repo_env = repo("api-env", &contract()?)?;
    let output = repo_env.run(
        Some(&server),
        &["tool", "add", "acme@latest"],
        &[("CODEBASE_GITHUB_API", "https://ghe.acme.example/api/v3/")],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        server.count("/ghe.acme.example/api/v3/repos/acme/acme/releases/latest"),
        1
    );
    assert_eq!(repo_env.read("codebase.lock"), Some(lock_of("1.2.0")?));

    // The option wins over the environment.
    let repo_option = repo("api-option", &contract()?)?;
    let output = repo_option.run(
        Some(&server),
        &[
            "tool",
            "add",
            "acme@latest",
            "--github-api",
            "https://api.acme.example",
        ],
        &[("CODEBASE_GITHUB_API", "https://ghe.acme.example/api/v3")],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        server.count("/api.acme.example/repos/acme/acme/releases/latest"),
        1
    );
    assert_eq!(
        server.count("/ghe.acme.example/api/v3/repos/acme/acme/releases/latest"),
        1
    );
    assert_eq!(server.count(ACME_LATEST_PATH), 0);
    Ok(())
}

#[test]
fn adding_the_same_version_twice_is_a_no_op() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(all_routes()?)?;
    let repo = repo("twice", &contract()?)?;
    let first = add(&repo, Some(&server), "acme@1.2.0")?;
    assert_eq!(code(&first), 0, "{}", err(&first));
    let contract_after = repo.read("codebase.toml");
    let lock_after = repo.read("codebase.lock");
    let requests = server.total();

    let second = add(&repo, Some(&server), "acme@1.2.0")?;
    assert_eq!(code(&second), 0, "{}", err(&second));
    assert_eq!(out(&second), expected("add-again.txt")?);
    assert_eq!(repo.read("codebase.toml"), contract_after);
    assert_eq!(repo.read("codebase.lock"), lock_after);
    assert_eq!(server.total(), requests, "a no-op downloads nothing");
    Ok(())
}

#[test]
fn another_version_replaces_the_pin_and_the_entry() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(all_routes()?)?;
    let repo = repo("replace", &contract()?)?;
    let first = add(&repo, Some(&server), "acme@1.2.0")?;
    assert_eq!(code(&first), 0, "{}", err(&first));
    let second = add(&repo, Some(&server), "acme@1.3.0")?;
    assert_eq!(code(&second), 0, "{}", err(&second));
    assert_eq!(out(&second), expected("add-replace.txt")?);
    assert_eq!(
        repo.read("codebase.toml"),
        Some(expected("add-exact.toml")?.replace("1.2.0", "1.3.0"))
    );
    assert_eq!(repo.read("codebase.lock"), Some(lock_of("1.3.0")?));
    check_is_clean(&repo)
}

#[test]
fn a_failing_checksum_stops_the_command_with_nothing_written() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(acme_routes(&["1.2.0"], &["1.2.0"])?)?;
    let repo = repo("bad-sum", &contract()?)?;
    let output = add(&repo, Some(&server), "acme@1.2.0")?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert_eq!(
        first_error_line(&output),
        expected("add-checksum-fails.txt")?
    );
    assert!(
        err(&output).contains("nothing was written"),
        "{}",
        err(&output)
    );
    assert_eq!(repo.read("codebase.toml"), Some(contract()?));
    assert_eq!(repo.read("codebase.lock"), None);
    Ok(())
}

#[test]
fn an_alias_other_than_latest_is_refused_with_nothing_written() -> Test {
    // No server: a refused alias reaches no network. (`latest` of a `json-index` source was
    // refused here before MIS-0031; it is resolved now, below.)
    let repo = repo("alias", &contract()?)?;
    for (tool, file) in [
        ("acme@lts", "add-alias-lts.txt"),
        ("acme@^1.2", "add-alias-range.txt"),
        ("acme-b@lts", "add-alias-lts.txt"),
    ] {
        let expected_line = expected(file)?.replace(
            "`acme`",
            &format!("`{}`", tool.split('@').next().unwrap_or_default()),
        );
        let output = add(&repo, None, tool)?;
        assert_eq!(code(&output), 1, "{tool}: {}", err(&output));
        assert_eq!(first_error_line(&output), expected_line, "{tool}");
        assert_eq!(repo.read("codebase.toml"), Some(contract()?), "{tool}");
        assert_eq!(repo.read("codebase.lock"), None, "{tool}");
    }
    Ok(())
}

#[test]
fn a_contract_whose_platforms_the_manifest_lacks_gets_nothing_written() -> Test {
    let only_musl = contract()?.replace(
        "[\"darwin-arm64\", \"linux-x64-gnu\", \"linux-x64-musl\", \"windows-x64\"]",
        "[\"linux-x64-musl\"]",
    );
    let repo = repo("musl", &only_musl)?;
    let output = add(&repo, None, "acme@1.2.0")?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert_eq!(first_error_line(&output), expected("add-no-platform.txt")?);
    assert_eq!(repo.read("codebase.toml"), Some(only_musl));
    assert_eq!(repo.read("codebase.lock"), None);
    Ok(())
}

#[test]
fn trust_on_first_use_is_said_and_refused_when_the_policy_forbids_it() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(all_routes()?)?;
    let repo = repo("tofu", &contract()?)?;
    let output = add(&repo, Some(&server), "acme-b@2.0.0")?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(out(&output), expected("add-tofu.txt")?);
    // Trust on first use is an `info` of `codebase check`, which passes.
    check_is_clean(&repo)?;

    let forbidden = contract()?.replace("allow_tofu = true", "allow_tofu = false");
    let strict = self::repo("tofu-refused", &forbidden)?;
    let requests = server.total();
    let output = add(&strict, Some(&server), "acme-b@2.0.0")?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert_eq!(first_error_line(&output), expected("add-tofu-refused.txt")?);
    assert_eq!(strict.read("codebase.toml"), Some(forbidden));
    assert_eq!(strict.read("codebase.lock"), None);
    assert_eq!(server.total(), requests, "refused before any download");
    Ok(())
}

#[test]
fn a_version_with_an_empty_component_is_refused_before_any_request() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(all_routes()?)?;
    let repo = repo("empty-part", &contract()?)?;
    for version in ["1.2.0.", "1..2", ".1"] {
        let output = add(&repo, Some(&server), &format!("acme@{version}"))?;
        assert_eq!(code(&output), 1, "{version}: {}", err(&output));
        assert_eq!(
            first_error_line(&output),
            expected("add-alias-lts.txt")?.replace("`lts`", &format!("`{version}`")),
            "{version}"
        );
        assert_eq!(repo.read("codebase.toml"), Some(contract()?), "{version}");
        assert_eq!(repo.read("codebase.lock"), None, "{version}");
    }
    assert_eq!(server.total(), 0, "refused before any request");
    Ok(())
}

#[test]
fn control_characters_from_the_server_are_escaped_before_they_reach_the_terminal() -> Test {
    if no_loopback() {
        return Ok(());
    }
    // The JSON escapes decode to an ESC, a newline and a NUL in `tag_name`.
    let mut routes = acme_routes(&["1.2.0"], &[])?;
    routes.push((
        ACME_LATEST_PATH.to_owned(),
        release_json("v1.2.0\\u001b[31mRED\\nforged line\\u0000"),
    ));
    let server = Server::start(routes)?;
    let repo = repo("escape", &contract()?)?;
    for args in [
        &["tool", "add", "acme@latest"][..],
        &["tool", "outdated"][..],
    ] {
        if args.len() == 2 {
            repo.write("codebase.toml", &expected("add-exact.toml")?)?;
        }
        let output = repo.run(Some(&server), args, &[])?;
        assert_ne!(code(&output), 0, "{args:?}");
        let text = format!("{}{}", out(&output), err(&output));
        assert!(!text.contains('\u{1b}'), "{args:?}: {text:?}");
        assert!(!text.contains('\u{0}'), "{args:?}: {text:?}");
        assert!(!text.contains("RED\nforged"), "{args:?}: {text:?}");
        assert!(
            text.contains("v1.2.0\\u{1b}[31mRED\\u{a}forged line\\u{0}"),
            "{args:?}: {text:?}"
        );
    }
    Ok(())
}

/// MIS-0038 J2: the latest release of a `github-releases` source whose version, read through
/// the template, has build metadata that is not semantic versioning's (`v2.0.0+a+b`) is
/// refused as a prerelease is: `NO_RELEASE` naming the tag, the same exit code, both files
/// unchanged and no download asked. Before MIS-0038 it was pinned as `2.0.0+a+b`.
#[test]
fn a_latest_release_with_build_metadata_outside_semver_is_refused_as_a_prerelease_is() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let prerelease = br#"{"tag_name":"v2.0.0-rc.1","draft":false,"prerelease":true}"#.to_vec();
    let mut codes = Vec::new();
    for (label, answer, tag) in [
        ("latest-pre", prerelease, "v2.0.0-rc.1"),
        ("latest-build", release_json("v2.0.0+a+b"), "v2.0.0+a+b"),
    ] {
        let mut routes = acme_routes(&["1.2.0"], &[])?;
        routes.push((ACME_LATEST_PATH.to_owned(), answer));
        let server = Server::start(routes)?;
        let repo = repo(label, &contract()?)?;
        let output = add(&repo, Some(&server), "acme@latest")?;
        let first = first_error_line(&output);
        assert!(
            first.starts_with(&format!("error[{}]: ", store_codes::NO_RELEASE)),
            "{label}: {}",
            err(&output)
        );
        assert!(first.contains(&format!("`{tag}`")), "{label}: {first}");
        assert!(first.contains("acme/acme"), "{label}: {first}");
        assert_eq!(repo.read("codebase.toml"), Some(contract()?), "{label}");
        assert_eq!(repo.read("codebase.lock"), None, "{label}");
        assert_eq!(server.total(), 1, "{label}: the releases API only");
        codes.push(code(&output));
    }
    assert_ne!(codes.first(), Some(&0));
    assert_eq!(codes.first(), codes.get(1), "the exit code of a prerelease");
    Ok(())
}

#[test]
fn a_status_error_of_the_api_or_of_a_download_is_an_environment_failure() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let mut routes = vec![status_route(ACME_LATEST_PATH, 503)];
    routes.push(status_route(
        "/downloads.acme.example/acme/v1.2.0/acme-1.2.0.tar.gz",
        500,
    ));
    let server = Server::start(routes)?;
    let repo = repo("status", &contract()?)?;
    for tool in ["acme@latest", "acme@1.2.0"] {
        let output = add(&repo, Some(&server), tool)?;
        assert_eq!(code(&output), 4, "{tool}: {}", err(&output));
        assert_eq!(repo.read("codebase.lock"), None, "{tool}");
    }
    Ok(())
}

#[test]
fn an_inline_table_is_named_as_such_and_nothing_is_written() -> Test {
    let inline = format!(
        "{}\n[toolchain.tools]\nacme = {{ version = \"1.0.0\" }}\n",
        contract()?
    );
    let repo = repo("inline", &inline)?;
    let output = add(&repo, None, "acme@1.2.0")?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert_eq!(first_error_line(&output), expected("add-inline-table.txt")?);
    assert_eq!(repo.read("codebase.toml"), Some(inline));
    assert_eq!(repo.read("codebase.lock"), None);
    Ok(())
}

/// MIS-0024: the lock and the contract are prepared under temporary names before either is
/// renamed; the contract's directory made read-only once every download has passed stops the
/// command with both files as they were and no temporary file.
#[cfg(unix)]
#[test]
fn a_read_only_directory_leaves_both_files_and_no_temporary_file() -> Test {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    /// Gives the directory its write permission back, also when an assert fails.
    struct Writable<'a>(&'a std::path::Path);
    impl Drop for Writable<'_> {
        fn drop(&mut self) {
            drop(fs::set_permissions(
                self.0,
                fs::Permissions::from_mode(0o755),
            ));
        }
    }
    fn names(dir: &std::path::Path) -> Result<Vec<String>, Box<dyn Error>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(dir)? {
            out.push(entry?.file_name().to_string_lossy().into_owned());
        }
        out.sort();
        Ok(out)
    }

    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(acme_routes(&["1.2.0", "1.3.0"], &[])?)?;
    let repo = repo("ro-dir", &contract()?)?;
    let first = add(&repo, Some(&server), "acme@1.2.0")?;
    assert_eq!(code(&first), 0, "{}", err(&first));
    let contract_before = fs::read(repo.dir.join("codebase.toml"))?;
    let lock_before = fs::read(repo.dir.join("codebase.lock"))?;
    let names_before = names(&repo.dir)?;

    fs::set_permissions(&repo.dir, fs::Permissions::from_mode(0o555))?;
    let _writable = Writable(&repo.dir);
    let probe = repo.dir.join("probe");
    if fs::write(&probe, "").is_ok() {
        drop(fs::remove_file(&probe));
        eprintln!("skipped: this user writes in a read-only directory (root)");
        return Ok(());
    }
    let output = add(&repo, Some(&server), "acme@1.3.0")?;
    assert_eq!(code(&output), 4, "{}", err(&output));
    assert!(
        err(&output).contains("nothing was written"),
        "{}",
        err(&output)
    );
    assert_eq!(fs::read(repo.dir.join("codebase.toml"))?, contract_before);
    assert_eq!(fs::read(repo.dir.join("codebase.lock"))?, lock_before);
    assert_eq!(names(&repo.dir)?, names_before);
    Ok(())
}

#[cfg(not(unix))]
#[test]
fn a_read_only_directory_leaves_both_files_and_no_temporary_file() {
    eprintln!("skipped: a read-only directory is a Unix permission");
}

/// MIS-0024: the lock is prepared, then the contract cannot be (a read-only `codebase.toml`,
/// refused for every user, root included, on every system): the prepared lock is removed,
/// and both files are as they were.
#[test]
fn a_read_only_contract_leaves_both_files_and_no_temporary_file() -> Test {
    fn names(dir: &std::path::Path) -> Result<Vec<String>, Box<dyn Error>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            out.push(entry?.file_name().to_string_lossy().into_owned());
        }
        out.sort();
        Ok(out)
    }

    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(acme_routes(&["1.2.0", "1.3.0"], &[])?)?;
    let repo = repo("ro-contract", &contract()?)?;
    let first = add(&repo, Some(&server), "acme@1.2.0")?;
    assert_eq!(code(&first), 0, "{}", err(&first));
    let contract_path = repo.dir.join("codebase.toml");
    let contract_before = std::fs::read(&contract_path)?;
    let lock_before = std::fs::read(repo.dir.join("codebase.lock"))?;
    let names_before = names(&repo.dir)?;

    let mut permissions = std::fs::metadata(&contract_path)?.permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&contract_path, permissions.clone())?;
    let output = add(&repo, Some(&server), "acme@1.3.0");
    // Windows refuses to remove a read-only file: the attribute is cleared before any assert.
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "the file is the test's own, made writable again so that it can be removed"
    )]
    permissions.set_readonly(false);
    std::fs::set_permissions(&contract_path, permissions)?;
    let output = output?;
    assert_eq!(code(&output), 4, "{}", err(&output));
    assert!(
        err(&output).contains("nothing was written"),
        "{}",
        err(&output)
    );
    assert_eq!(std::fs::read(&contract_path)?, contract_before);
    assert_eq!(std::fs::read(repo.dir.join("codebase.lock"))?, lock_before);
    assert_eq!(names(&repo.dir)?, names_before);
    Ok(())
}

/// MIS-0029 J2: an artifact that `codebase setup` cannot extract (a `tar.xz`) is refused for each
/// platform being locked, with exit 1, before any request, and both files unchanged byte for
/// byte. Before the refusal existed, the lock was written (exit 0) from the bytes served.
#[test]
fn an_artifact_setup_cannot_extract_is_refused_with_both_files_unchanged() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let tar = support::toolcli::store_fixture("acme-hello.tar.gz")?;
    let zip = support::toolcli::store_fixture("acme-hello.zip")?;
    let base = "/downloads.acme.example/acme-xz/v1.2.0";
    let sums = format!(
        "{}  acme-1.2.0.tar.xz\n{}  acme-1.2.0-windows.zip\n",
        support::sha256(&tar),
        support::sha256(&zip)
    );
    let server = Server::start(vec![
        (format!("{base}/acme-1.2.0.tar.xz"), tar),
        (format!("{base}/acme-1.2.0-windows.zip"), zip),
        (format!("{base}/checksums.txt"), sums.into_bytes()),
    ])?;
    let repo = ToolRepo::new("xz", &contract()?, &["acme-xz"])?;
    init_repository(&repo.dir)?;
    let contract_before = std::fs::read(repo.dir.join("codebase.toml"))?;
    let output = add(&repo, Some(&server), "acme-xz@1.2.0")?;
    assert_eq!(code(&output), 1, "{}{}", out(&output), err(&output));
    assert_eq!(err(&output), expected("add-unextractable.txt")?);
    assert_eq!(out(&output), "");
    assert_eq!(
        std::fs::read(repo.dir.join("codebase.toml"))?,
        contract_before
    );
    assert!(!repo.dir.join("codebase.lock").exists());
    assert_eq!(server.total(), 0, "refused before any download");

    // MIS-0031 (NB-0046): with a `codebase.lock` already there, it stays byte for byte too.
    let lock_before = lock_of("1.2.0")?.into_bytes();
    std::fs::write(repo.dir.join("codebase.lock"), &lock_before)?;
    let output = add(&repo, Some(&server), "acme-xz@1.2.0")?;
    assert_eq!(code(&output), 1, "{}{}", out(&output), err(&output));
    assert_eq!(err(&output), expected("add-unextractable.txt")?);
    assert_eq!(
        std::fs::read(repo.dir.join("codebase.toml"))?,
        contract_before
    );
    assert_eq!(std::fs::read(repo.dir.join("codebase.lock"))?, lock_before);
    assert_eq!(server.total(), 0, "refused before any download");
    Ok(())
}

/// MIS-0031 J1: a repository with the contract and the manifest of `acme-json`, whose versions
/// come from a JSON index.
fn json_repo(label: &str, contract: &str) -> Result<ToolRepo, Box<dyn Error>> {
    let repo = ToolRepo::new(label, contract, &["acme-json"])?;
    init_repository(&repo.dir)?;
    Ok(repo)
}

const JSON_LOCKED: [&str; 4] = [
    "darwin-arm64",
    "linux-x64-gnu",
    "linux-x64-musl",
    "windows-x64",
];

/// MIS-0031 J1: `latest` of a `json-index` source is the newest stable version of the index,
/// written without its `v`, whatever the order of the index: the alphas and release candidates
/// listed first, the build metadata and the entries without a string version are passed over.
/// Before MIS-0031 the command was refused as an alias that cannot be resolved.
#[test]
fn latest_of_a_json_index_is_its_newest_stable_version_without_the_v() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(acme_json_routes(
        fixture("acme-json-index.json")?,
        &["2.10.0"],
    )?)?;
    let repo = json_repo("json-latest", &contract()?)?;
    let output = add(&repo, Some(&server), "acme-json@latest")?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(out(&output), expected("add-latest-json.txt")?);
    assert_eq!(server.count(ACME_JSON_INDEX_PATH), 1);
    assert_eq!(
        repo.read("codebase.toml"),
        Some(expected("add-exact.toml")?.replace("acme = \"1.2.0\"", "acme-json = \"2.10.0\""))
    );
    assert_eq!(
        repo.read("codebase.lock"),
        Some(format!(
            "version = 1\n\n{}",
            zip_lock("acme-json", "2.10.0", &JSON_LOCKED)?
        ))
    );
    check_is_clean(&repo)
}

/// MIS-0031 J1: an index with no stable version (empty, or only pre-releases), one that is not
/// an array of objects, and one over `MAX_INDEX_BYTES` are errors that name the index, with
/// nothing written and nothing downloaded but the index.
#[test]
fn a_json_index_without_a_stable_version_is_an_error_naming_it() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let url = "https://acme.example/json/index.json";
    let mut over = b"[".to_vec();
    over.resize(8 * 1024 * 1024 + 1, b' ');
    let cases: [(&str, Vec<u8>, &str); 4] = [
        ("json-empty", b"[]".to_vec(), store_codes::NO_RELEASE),
        (
            "json-pre",
            br#"[{"version": "v3.0.0-alpha.1"}, {"version": "v2.0.0-rc.1"}, {"date": "x"}]"#
                .to_vec(),
            store_codes::NO_RELEASE,
        ),
        (
            "json-object",
            br#"{"version": "1.0.0"}"#.to_vec(),
            store_codes::RELEASE_UNREADABLE,
        ),
        ("json-over", over, fetch_codes::LIMIT_DOWNLOAD),
    ];
    for (label, index, code_expected) in cases {
        let server = Server::start(acme_json_routes(index, &["1.0.0"])?)?;
        let repo = json_repo(label, &contract()?)?;
        let output = add(&repo, Some(&server), "acme-json@latest")?;
        assert_eq!(code(&output), 1, "{label}: {}", err(&output));
        let first = first_error_line(&output);
        assert!(
            first.starts_with(&format!("error[{code_expected}]: ")),
            "{label}: {}",
            err(&output)
        );
        assert!(first.contains(url), "{label}: {first}");
        if label == "json-over" {
            assert!(first.contains("MAX_INDEX_BYTES"), "{label}: {first}");
        }
        assert!(
            err(&output).contains("nothing was written"),
            "{label}: {}",
            err(&output)
        );
        assert_eq!(repo.read("codebase.toml"), Some(contract()?), "{label}");
        assert_eq!(repo.read("codebase.lock"), None, "{label}");
        assert_eq!(server.total(), 1, "{label}: the index only");
    }
    Ok(())
}

/// MIS-0031 J1: `tool outdated` compares the pin of a `json-index` tool with the newest stable
/// version of its index: 10 when it differs, 0 when it is the pin; the answer is kept as the
/// one of the releases API is. Before MIS-0031 the line was "not checked".
#[test]
fn outdated_reads_a_json_index() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(acme_json_routes(fixture("acme-json-index.json")?, &[])?)?;
    let behind = "schema = 1\n\n[toolchain.tools]\nacme-json = \"2.9.1\"\n";
    let repo = json_repo("json-outdated", behind)?;
    let first = repo.run(Some(&server), &["tool", "outdated"], &[])?;
    assert_eq!(code(&first), 10, "{}", err(&first));
    assert_eq!(
        out(&first),
        "acme-json 2.9.1: latest release 2.10.0, differs from the pin\n"
    );
    let cached = repo.run(Some(&server), &["tool", "outdated"], &[])?;
    assert_eq!(code(&cached), 10, "{}", err(&cached));
    assert_eq!(
        out(&cached),
        "acme-json 2.9.1: latest release 2.10.0, differs from the pin (cached answer)\n"
    );
    assert_eq!(
        server.count(ACME_JSON_INDEX_PATH),
        1,
        "the second run uses the kept answer"
    );
    assert_eq!(repo.home_files("cache/releases")?.len(), 1);

    let current = behind.replace("2.9.1", "2.10.0");
    repo.write("codebase.toml", &current)?;
    let output = repo.run(Some(&server), &["tool", "outdated"], &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        out(&output),
        "acme-json 2.10.0: latest release 2.10.0, same as the pin (cached answer)\n"
    );
    assert_eq!(repo.read("codebase.toml"), Some(current));
    assert_eq!(repo.read("codebase.lock"), None);
    Ok(())
}

/// MIS-0031 J1: an index with no stable version is not a silent "same as the pin": the tool is
/// not checked, the line and the error name the index, and the exit is the one of the error.
#[test]
fn outdated_with_an_index_without_a_stable_version_says_so() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(acme_json_routes(
        br#"[{"version": "v3.0.0-alpha.1"}]"#.to_vec(),
        &[],
    )?)?;
    let repo = json_repo(
        "json-outdated-none",
        "schema = 1\n\n[toolchain.tools]\nacme-json = \"2.9.1\"\n",
    )?;
    let output = repo.run(Some(&server), &["tool", "outdated"], &[])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert!(
        out(&output).starts_with("acme-json 2.9.1: not checked: "),
        "{}",
        out(&output)
    );
    assert!(
        out(&output).contains("https://acme.example/json/index.json"),
        "{}",
        out(&output)
    );
    assert!(
        err(&output).starts_with(&format!("error[{}]: ", store_codes::NO_RELEASE)),
        "{}",
        err(&output)
    );
    Ok(())
}

/// MIS-0031 J2: a repository with the contract and the manifest of `acme-git`, whose versions
/// are the tags of `https://git.acme.example/acme-git.git`.
fn git_repo(label: &str, contract: &str) -> Result<ToolRepo, Box<dyn Error>> {
    let repo = ToolRepo::new(label, contract, &["acme-git"])?;
    init_repository(&repo.dir)?;
    Ok(repo)
}

/// The URL of the manifest of `acme-git`.
const ACME_GIT_URL: &str = "https://git.acme.example/acme-git.git";

/// Lightweight and annotated tags (`true`): the newest stable version is 1.10.0, below a
/// release candidate of 2.0.0, and beside a tag that is not a version and one of another
/// scheme.
const ACME_GIT_TAGS: [(&str, bool); 7] = [
    ("v1.0.0", true),
    ("v1.2.0", false),
    ("v1.9.0", false),
    ("v1.10.0", true),
    ("v2.0.0-rc.1", true),
    ("latest", false),
    ("bun-v9.9.9", false),
];

/// A bare repository at `<root>/git.acme.example/acme-git.git` beside the test repository,
/// with `tags`, one commit each; returns `<root>`, the value of `CODEBASE_TEST_GIT_ROOT`.
fn tags_server(repo: &ToolRepo, tags: &[(&str, bool)]) -> Result<String, Box<dyn Error>> {
    let root = repo.beside("git");
    let work = repo.beside("git-work");
    std::fs::create_dir_all(&work)?;
    support::git(&work, &["init", "-q"])?;
    for (tag, annotated) in tags {
        std::fs::write(work.join("file.txt"), tag)?;
        support::git(&work, &["add", "-A"])?;
        support::git(&work, &["commit", "-q", "-m", tag])?;
        if *annotated {
            support::git(&work, &["tag", "-a", "-m", "release", tag])?;
        } else {
            support::git(&work, &["tag", tag])?;
        }
    }
    let host = root.join("git.acme.example");
    std::fs::create_dir_all(&host)?;
    support::git(
        &host,
        &[
            "clone",
            "-q",
            "--bare",
            &work.to_string_lossy().replace('\\', "/"),
            "acme-git.git",
        ],
    )?;
    Ok(root.to_string_lossy().into_owned())
}

/// MIS-0031 J2: `latest` of a `git-tags` source is the newest stable version among the tags of
/// the repository, read with `git ls-remote`, its `v` removed; the peeled lines of the annotated
/// tags, the release candidate and the tags that are not versions are passed over. Before
/// MIS-0031 the command was refused as an alias that cannot be resolved.
#[test]
fn latest_of_git_tags_is_the_newest_stable_tag() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(vec![(
        "/downloads.acme.example/acme-git/1.10.0/acme-b.zip".to_owned(),
        fixture("acme-b.zip")?,
    )])?;
    let repo = git_repo("git-latest", &contract()?)?;
    let root = tags_server(&repo, &ACME_GIT_TAGS)?;
    let output = repo.run(
        Some(&server),
        &["tool", "add", "acme-git@latest"],
        &[("CODEBASE_TEST_GIT_ROOT", &root)],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        out(&output).lines().next().unwrap_or_default(),
        format!("acme-git: `latest` is 1.10.0 (tag `v1.10.0` of {ACME_GIT_URL})")
    );
    assert_eq!(
        repo.read("codebase.toml"),
        Some(expected("add-exact.toml")?.replace("acme = \"1.2.0\"", "acme-git = \"1.10.0\""))
    );
    assert_eq!(
        repo.read("codebase.lock"),
        Some(format!(
            "version = 1\n\n{}",
            zip_lock("acme-git", "1.10.0", &JSON_LOCKED)?
        ))
    );
    check_is_clean(&repo)
}

/// MIS-0031 J2: tags with no stable version are an error naming the repository, with nothing
/// written and nothing downloaded.
#[test]
fn git_tags_without_a_stable_version_are_an_error_naming_the_repository() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(Vec::new())?;
    let repo = git_repo("git-none", &contract()?)?;
    let root = tags_server(&repo, &[("v2.0.0-rc.1", true), ("latest", false)])?;
    let output = repo.run(
        Some(&server),
        &["tool", "add", "acme-git@latest"],
        &[("CODEBASE_TEST_GIT_ROOT", &root)],
    )?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    let first = first_error_line(&output);
    assert!(
        first.starts_with(&format!("error[{}]: ", store_codes::NO_RELEASE)),
        "{}",
        err(&output)
    );
    assert!(first.contains(ACME_GIT_URL), "{first}");
    assert!(
        err(&output).contains("nothing was written"),
        "{}",
        err(&output)
    );
    assert_eq!(repo.read("codebase.toml"), Some(contract()?));
    assert_eq!(repo.read("codebase.lock"), None);
    assert_eq!(server.total(), 0);
    Ok(())
}

/// MIS-0031 J2: `tool outdated` reads the tags: 10 when the newest differs from the pin, the
/// answer kept (the second run reads no repository: it is removed), 0 when it is the pin.
/// Before MIS-0031 the line was "not checked".
#[test]
fn outdated_reads_git_tags_and_keeps_the_answer() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(Vec::new())?;
    let behind = "schema = 1\n\n[toolchain.tools]\nacme-git = \"1.9.0\"\n";
    let repo = git_repo("git-outdated", behind)?;
    let root = tags_server(&repo, &ACME_GIT_TAGS)?;
    let env = [("CODEBASE_TEST_GIT_ROOT", root.as_str())];
    let first = repo.run(Some(&server), &["tool", "outdated"], &env)?;
    assert_eq!(code(&first), 10, "{}", err(&first));
    assert_eq!(
        out(&first),
        "acme-git 1.9.0: latest release 1.10.0, differs from the pin\n"
    );

    support::toolcli::remove_tree(&repo.beside("git"))?;
    let cached = repo.run(Some(&server), &["tool", "outdated"], &env)?;
    assert_eq!(code(&cached), 10, "{}", err(&cached));
    assert_eq!(
        out(&cached),
        "acme-git 1.9.0: latest release 1.10.0, differs from the pin (cached answer)\n"
    );

    let current = behind.replace("1.9.0", "1.10.0");
    repo.write("codebase.toml", &current)?;
    let output = repo.run(Some(&server), &["tool", "outdated"], &env)?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        out(&output),
        "acme-git 1.10.0: latest release 1.10.0, same as the pin (cached answer)\n"
    );
    assert_eq!(repo.read("codebase.lock"), None);
    assert_eq!(server.total(), 0);
    Ok(())
}

/// MIS-0031 J2: a repository that cannot be reached, or the network off with no kept answer,
/// is an environment failure (exit 4) said on the line of the tool.
#[test]
fn outdated_with_unreachable_tags_or_offline_is_an_environment_failure() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(Vec::new())?;
    let pinned = "schema = 1\n\n[toolchain.tools]\nacme-git = \"1.9.0\"\n";
    let repo = git_repo("git-unreachable", pinned)?;
    // No repository under the root.
    let root = repo.beside("git").to_string_lossy().into_owned();
    std::fs::create_dir_all(&root)?;
    for (env, code_expected) in [
        (
            vec![("CODEBASE_TEST_GIT_ROOT", root.as_str())],
            fetch_codes::NETWORK,
        ),
        (
            vec![
                ("CODEBASE_TEST_GIT_ROOT", root.as_str()),
                ("CODEBASE_OFFLINE", "1"),
            ],
            fetch_codes::OFFLINE,
        ),
    ] {
        let output = repo.run(Some(&server), &["tool", "outdated"], &env)?;
        assert_eq!(code(&output), 4, "{env:?}: {}", err(&output));
        assert!(
            out(&output).starts_with("acme-git 1.9.0: not checked: "),
            "{env:?}: {}",
            out(&output)
        );
        assert!(
            err(&output).starts_with(&format!("error[{code_expected}]: ")),
            "{env:?}: {}",
            err(&output)
        );
        assert!(err(&output).contains(ACME_GIT_URL), "{}", err(&output));
    }
    assert_eq!(repo.home_files("cache/releases")?, Vec::<String>::new());
    Ok(())
}

/// MIS-0032 J1: the kinds of tags Bun's repository holds (NB-0049): an old `v0.1.1`, tags that
/// are not versions, the releases `bun-v<version>` and a canary pre-release.
const BUN_LIKE_TAGS: [(&str, bool); 6] = [
    ("v0.1.1", true),
    ("canary", false),
    ("bun-build-8", false),
    ("bun-v1.4.4", true),
    ("bun-v1.4.5", false),
    ("bun-v1.5.0-canary.1", true),
];

/// MIS-0032 J1: a repository with the manifests of `acme-bun` (`tag = "bun-v{version}"`) and
/// `acme-git` (no template), both reading the tags of the same repository.
fn tagged_repo(label: &str, contract: &str) -> Result<ToolRepo, Box<dyn Error>> {
    let repo = ToolRepo::new(label, contract, &["acme-bun", "acme-git"])?;
    init_repository(&repo.dir)?;
    Ok(repo)
}

/// MIS-0032 J1: with the tag template, `latest` is the newest tag the template makes, `1.4.5`;
/// without it, the tags are taken whole as MIS-0031 does, and the only version is the old
/// `v0.1.1`. Before MIS-0032 the manifest with `tag` was refused (an unknown key).
#[test]
fn latest_of_git_tags_reads_the_tags_through_the_template() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(vec![
        (
            "/downloads.acme.example/acme-bun/1.4.5/acme-b.zip".to_owned(),
            fixture("acme-b.zip")?,
        ),
        (
            "/downloads.acme.example/acme-git/0.1.1/acme-b.zip".to_owned(),
            fixture("acme-b.zip")?,
        ),
    ])?;
    let repo = tagged_repo("git-template", &contract()?)?;
    let root = tags_server(&repo, &BUN_LIKE_TAGS)?;
    let env = [("CODEBASE_TEST_GIT_ROOT", root.as_str())];

    let output = repo.run(Some(&server), &["tool", "add", "acme-bun@latest"], &env)?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        out(&output).lines().next().unwrap_or_default(),
        format!("acme-bun: `latest` is 1.4.5 (tag `bun-v1.4.5` of {ACME_GIT_URL})")
    );
    assert_eq!(
        repo.read("codebase.toml"),
        Some(expected("add-exact.toml")?.replace("acme = \"1.2.0\"", "acme-bun = \"1.4.5\""))
    );
    assert_eq!(
        repo.read("codebase.lock"),
        Some(format!(
            "version = 1\n\n{}",
            zip_lock("acme-bun", "1.4.5", &JSON_LOCKED)?
        ))
    );

    let output = repo.run(Some(&server), &["tool", "add", "acme-git@latest"], &env)?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        out(&output).lines().next().unwrap_or_default(),
        format!("acme-git: `latest` is 0.1.1 (tag `v0.1.1` of {ACME_GIT_URL})")
    );
    check_is_clean(&repo)
}

/// MIS-0032 J1: `tool outdated` compares the pin with the newest tag the template makes.
#[test]
fn outdated_reads_git_tags_through_the_template() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(Vec::new())?;
    let behind = "schema = 1\n\n[toolchain.tools]\nacme-bun = \"1.4.4\"\n";
    let repo = tagged_repo("git-template-outdated", behind)?;
    let root = tags_server(&repo, &BUN_LIKE_TAGS)?;
    let env = [("CODEBASE_TEST_GIT_ROOT", root.as_str())];
    let first = repo.run(Some(&server), &["tool", "outdated"], &env)?;
    assert_eq!(code(&first), 10, "{}", err(&first));
    assert_eq!(
        out(&first),
        "acme-bun 1.4.4: latest release 1.4.5, differs from the pin\n"
    );

    repo.write("codebase.toml", &behind.replace("1.4.4", "1.4.5"))?;
    let output = repo.run(Some(&server), &["tool", "outdated"], &env)?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        out(&output),
        "acme-bun 1.4.5: latest release 1.4.5, same as the pin (cached answer)\n"
    );
    assert_eq!(server.total(), 0);
    Ok(())
}

/// MIS-0034 H2 (NB-0049): a version whose core number is above `u64::MAX` is ranked by its
/// value, in an index and among tags: `tool outdated` reports it as the latest release of a
/// tool pinned at 1.0.0. Before MIS-0034 it was dropped without a trace and 1.0.0 was "same as
/// the pin".
#[test]
fn outdated_ranks_a_version_above_u64_by_its_value() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let huge = "99999999999999999999.0.0";
    let server = Server::start(acme_json_routes(
        format!(r#"[{{"version": "v1.0.0"}}, {{"version": "v{huge}"}}]"#).into_bytes(),
        &[],
    )?)?;
    let pinned = "schema = 1\n\n[toolchain.tools]\nacme-json = \"1.0.0\"\n";
    let repo = json_repo("json-huge", pinned)?;
    let output = repo.run(Some(&server), &["tool", "outdated"], &[])?;
    assert_eq!(code(&output), 10, "{}", err(&output));
    assert_eq!(
        out(&output),
        format!("acme-json 1.0.0: latest release {huge}, differs from the pin\n")
    );

    let server = Server::start(Vec::new())?;
    let pinned = "schema = 1\n\n[toolchain.tools]\nacme-git = \"1.0.0\"\n";
    let repo = git_repo("git-huge", pinned)?;
    let tag = format!("v{huge}");
    let root = tags_server(&repo, &[("v1.0.0", true), (tag.as_str(), false)])?;
    let env = [("CODEBASE_TEST_GIT_ROOT", root.as_str())];
    let output = repo.run(Some(&server), &["tool", "outdated"], &env)?;
    assert_eq!(code(&output), 10, "{}", err(&output));
    assert_eq!(
        out(&output),
        format!("acme-git 1.0.0: latest release {huge}, differs from the pin\n")
    );
    assert_eq!(server.total(), 0);
    Ok(())
}

/// MIS-0034 H4 (NB-0050): with `tag = "bun-v{version}"`, a tag `bun-vv9.9.9` is not a
/// candidate: `tool add acme-bun@latest` pins 1.4.5 and `tool outdated` finds the pin current.
/// Before MIS-0034 its `v` was removed after the template and `9.9.9` won.
#[test]
fn a_v_after_the_template_is_not_removed() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(vec![(
        "/downloads.acme.example/acme-bun/1.4.5/acme-b.zip".to_owned(),
        fixture("acme-b.zip")?,
    )])?;
    let repo = tagged_repo("git-template-vv", &contract()?)?;
    let mut tags = BUN_LIKE_TAGS.to_vec();
    tags.push(("bun-vv9.9.9", false));
    let root = tags_server(&repo, &tags)?;
    let env = [("CODEBASE_TEST_GIT_ROOT", root.as_str())];
    let output = repo.run(Some(&server), &["tool", "add", "acme-bun@latest"], &env)?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        out(&output).lines().next().unwrap_or_default(),
        format!("acme-bun: `latest` is 1.4.5 (tag `bun-v1.4.5` of {ACME_GIT_URL})")
    );
    assert_eq!(
        repo.read("codebase.toml"),
        Some(expected("add-exact.toml")?.replace("acme = \"1.2.0\"", "acme-bun = \"1.4.5\""))
    );
    let output = repo.run(Some(&server), &["tool", "outdated"], &env)?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        out(&output),
        "acme-bun 1.4.5: latest release 1.4.5, same as the pin\n"
    );
    check_is_clean(&repo)
}
