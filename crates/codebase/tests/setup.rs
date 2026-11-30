//! Milestone J2 acceptance check (MIS-0022): `codebase setup` installs every tool of the
//! contract, for the platform of the machine or the one `--platform` names, from the lock,
//! into the store of a temporary `CODEBASE_HOME`, and from the kept downloads when offline.
//!
//! The repository pins `acme` 1.2.0 (checked by a checksum file) and `acme-b` 2.0.0 (trusted on
//! first use), locked for the five default platforms. The expected outputs are in
//! `tests/expect/toolcli/setup-*`, with `{platform}` for the platform installed.

mod support;

use std::error::Error;

use codebase_tools::Platform;
use support::toolcli::{
    Server, ToolRepo, acme_b_lock, acme_lock, all_routes, expected, no_loopback, remove_tree,
};
use support::{Test, code, err, out};

const PLATFORMS: [&str; 5] = [
    "darwin-arm64",
    "darwin-x64",
    "linux-x64-gnu",
    "linux-arm64-gnu",
    "windows-x64",
];

const CONTRACT: &str = "schema = 1\n\n[toolchain.tools]\nacme = \"1.2.0\"\nacme-b = \"2.0.0\"\n";

/// The platform of the machine, when the lock of the tests has it.
fn current() -> Option<&'static str> {
    let platform = Platform::current().map(Platform::id);
    if platform.is_none_or(|id| !PLATFORMS.contains(&id)) {
        eprintln!("skipped: the lock of the test has no entry for this machine ({platform:?})");
        return None;
    }
    platform
}

fn lock() -> Result<String, Box<dyn Error>> {
    Ok(format!(
        "version = 1\n\n{}\n{}",
        acme_lock("1.2.0", &PLATFORMS)?,
        acme_b_lock("2.0.0", &PLATFORMS)?
    ))
}

fn repo(label: &str, contract: &str) -> Result<ToolRepo, Box<dyn Error>> {
    let repo = ToolRepo::new(label, contract, &["acme", "acme-b"])?;
    repo.write("codebase.lock", &lock()?)?;
    Ok(repo)
}

fn expected_for(file: &str, platform: &str) -> Result<String, Box<dyn Error>> {
    Ok(expected(file)?.replace("{platform}", platform))
}

/// The binary of `tool` in the tree of `platform`, relative to the home.
fn binary(tool: &str, version: &str, platform: &str) -> String {
    let file = match (tool, platform.starts_with("windows")) {
        ("acme-b", _) => "acme-b/acme-b.exe",
        (_, true) => "acme-hello/bin/acme-hello.exe",
        (_, false) => "acme-hello/bin/acme-hello",
    };
    format!("tools/{tool}/{version}/{platform}/{file}")
}

#[test]
fn setup_installs_both_tools_and_a_second_run_reaches_no_network() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(all_routes()?)?;
    let repo = repo("both", CONTRACT)?;
    let output = repo.run(Some(&server), &["setup"], &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(out(&output), expected_for("setup-first.txt", platform)?);
    let files = repo.home_files("")?;
    for tool in [("acme", "1.2.0"), ("acme-b", "2.0.0")] {
        let bin = binary(tool.0, tool.1, platform);
        assert!(files.contains(&bin), "{bin} in {files:#?}");
    }
    let requests = server.total();
    assert_eq!(requests, 2, "one download of each archive");

    // Again, through the server: nothing is asked of it.
    let again = repo.run(Some(&server), &["setup"], &[])?;
    assert_eq!(code(&again), 0, "{}", err(&again));
    assert_eq!(out(&again), expected_for("setup-again.txt", platform)?);
    assert_eq!(server.total(), requests);
    // And without it: no request could succeed, so none is made. `install` is the same
    // command.
    let alias = repo.run(None, &["install"], &[])?;
    assert_eq!(code(&alias), 0, "{}", err(&alias));
    assert_eq!(out(&alias), expected_for("setup-again.txt", platform)?);
    // The lock and the contract are read, never written.
    assert_eq!(repo.read("codebase.lock"), Some(lock()?));
    assert_eq!(repo.read("codebase.toml"), Some(CONTRACT.to_owned()));
    Ok(())
}

#[test]
fn offline_installs_from_the_kept_downloads_and_fails_without_them() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(all_routes()?)?;
    let repo = repo("offline", CONTRACT)?;
    let first = repo.run(Some(&server), &["setup"], &[])?;
    assert_eq!(code(&first), 0, "{}", err(&first));
    // The trees go, the kept downloads stay.
    remove_tree(&repo.home.join("tools/acme"))?;
    remove_tree(&repo.home.join("tools/acme-b"))?;

    let flag = repo.run(None, &["setup", "--offline"], &[])?;
    assert_eq!(code(&flag), 0, "{}", err(&flag));
    assert_eq!(out(&flag), expected_for("setup-offline.txt", platform)?);

    remove_tree(&repo.home.join("tools/acme"))?;
    remove_tree(&repo.home.join("tools/acme-b"))?;
    let variable = repo.run(None, &["setup"], &[("CODEBASE_OFFLINE", "1")])?;
    assert_eq!(code(&variable), 0, "{}", err(&variable));
    assert_eq!(out(&variable), expected_for("setup-offline.txt", platform)?);

    // A home without the downloads: the named error, for each tool.
    let empty = self::repo("offline-empty", CONTRACT)?;
    let output = empty.run(None, &["setup", "--offline"], &[])?;
    assert_eq!(code(&output), 4, "{}", err(&output));
    let missing = codebase_store::codes::OFFLINE_MISSING;
    assert_eq!(
        err(&output).matches(&format!("error[{missing}]")).count(),
        2,
        "{}",
        err(&output)
    );
    assert!(err(&output).contains("`acme`"), "{}", err(&output));
    assert!(err(&output).contains("`acme-b`"), "{}", err(&output));
    assert_eq!(empty.home_files("tools/acme")?, Vec::<String>::new());
    Ok(())
}

#[test]
fn platform_installs_the_tools_of_another_platform() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(all_routes()?)?;
    let repo = repo("platform", CONTRACT)?;
    let other = match Platform::current() {
        Some(Platform::WindowsX64) => "linux-x64-gnu",
        Some(_) | None => "windows-x64",
    };
    let output = repo.run(Some(&server), &["setup", "--platform", other], &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(out(&output), expected_for("setup-first.txt", other)?);
    let files = repo.home_files("")?;
    for tool in [("acme", "1.2.0"), ("acme-b", "2.0.0")] {
        let bin = binary(tool.0, tool.1, other);
        assert!(files.contains(&bin), "{bin} in {files:#?}");
    }
    // An id that is not a platform is refused by the command line.
    let wrong = repo.run(None, &["setup", "--platform", "linux-x64-glibc"], &[])?;
    assert_eq!(code(&wrong), 2, "{}", err(&wrong));
    Ok(())
}

#[test]
fn a_tofu_entry_is_installed_with_the_info_and_refused_when_the_policy_forbids_it() -> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(all_routes()?)?;
    let strict = format!("{CONTRACT}\n[policy.tools]\nallow_tofu = false\n");
    let repo = repo("tofu", &strict)?;
    let output = repo.run(
        Some(&server),
        &["setup", "--platform", "linux-x64-gnu"],
        &[],
    )?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert_eq!(out(&output), expected("setup-tofu-refused.txt")?);
    let first = err(&output).lines().next().unwrap_or_default().to_owned() + "\n";
    assert_eq!(first, expected("setup-tofu-refused-error.txt")?);
    let files = repo.home_files("")?;
    assert!(files.contains(&binary("acme", "1.2.0", "linux-x64-gnu")));
    assert!(
        !files.iter().any(|file| file.starts_with("tools/acme-b/")),
        "{files:#?}"
    );
    // Only `acme` was downloaded: the refusal comes before any request.
    assert_eq!(server.total(), 1);
    Ok(())
}

#[test]
fn without_a_lock_a_tool_without_checksums_is_refused_before_any_request_under_allow_tofu_false()
-> Test {
    if no_loopback() {
        return Ok(());
    }
    let server = Server::start(all_routes()?)?;
    let strict = "schema = 1\n\n[toolchain.tools]\nacme-b = \"2.0.0\"\n\n[policy.tools]\nallow_tofu = false\n";
    let repo = ToolRepo::new("tofu-no-lock", strict, &["acme-b"])?;
    let output = repo.run(
        Some(&server),
        &["setup", "--platform", "linux-x64-gnu"],
        &[],
    )?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    let first = err(&output).lines().next().unwrap_or_default().to_owned() + "\n";
    assert_eq!(first, expected("add-tofu-refused.txt")?);
    assert!(
        err(&output).contains("nothing was installed"),
        "{}",
        err(&output)
    );
    assert_eq!(server.total(), 0, "refused before any request");
    assert_eq!(repo.read("codebase.lock"), None);
    assert_eq!(repo.read("codebase.toml"), Some(strict.to_owned()));
    Ok(())
}

/// MIS-0024: the lock `setup` writes for a tool it lacks is written whole or not at all; a
/// read-only directory stops the command with the lock as it was, nothing installed and no
/// temporary file.
#[cfg(unix)]
#[test]
fn a_read_only_directory_leaves_the_lock_and_no_temporary_file() -> Test {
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
    let server = Server::start(all_routes()?)?;
    let repo = ToolRepo::new("ro-setup", CONTRACT, &["acme", "acme-b"])?;
    let only_acme = format!("version = 1\n\n{}", acme_lock("1.2.0", &PLATFORMS)?);
    repo.write("codebase.lock", &only_acme)?;
    let names_before = names(&repo.dir)?;

    fs::set_permissions(&repo.dir, fs::Permissions::from_mode(0o555))?;
    let _writable = Writable(&repo.dir);
    let probe = repo.dir.join("probe");
    if fs::write(&probe, "").is_ok() {
        drop(fs::remove_file(&probe));
        eprintln!("skipped: this user writes in a read-only directory (root)");
        return Ok(());
    }
    let output = repo.run(
        Some(&server),
        &["setup", "--platform", "linux-x64-gnu"],
        &[],
    )?;
    assert_eq!(code(&output), 4, "{}", err(&output));
    assert_eq!(repo.read("codebase.lock"), Some(only_acme));
    assert_eq!(repo.read("codebase.toml"), Some(CONTRACT.to_owned()));
    assert_eq!(names(&repo.dir)?, names_before);
    assert!(repo.home_files("tools/acme/1.2.0")?.is_empty());
    Ok(())
}

#[cfg(not(unix))]
#[test]
fn a_read_only_directory_leaves_the_lock_and_no_temporary_file() {
    eprintln!("skipped: a read-only directory is a Unix permission");
}

/// MIS-0031 J3 (V4): `setup` without `--frozen`, for a tool the lock lacks whose artifact it
/// cannot extract (`acme-xz`, a `tar.xz` for macOS and Linux), refuses before any download or
/// write, with the errors `tool add` gives (`NOT_EXTRACTABLE`): exit 1, no lock, no request, nothing in
/// the store, the contract byte for byte. Another tool of the contract that it could lock
/// (`acme`) is not downloaded either: every tool is checked before the first download. Before
/// MIS-0031 `setup` locked `acme-xz` (the lock was written) and then failed on its extraction.
#[test]
fn setup_refuses_a_tool_it_cannot_extract_before_any_download_or_write() -> Test {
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
    let mut routes = support::toolcli::acme_routes(&["1.2.0"], &[])?;
    routes.push((format!("{base}/acme-1.2.0.tar.xz"), tar));
    routes.push((format!("{base}/acme-1.2.0-windows.zip"), zip));
    routes.push((format!("{base}/checksums.txt"), sums.into_bytes()));
    let server = Server::start(routes)?;
    let refusal = expected("add-unextractable.txt")?.replace(
        "error: nothing was written: `codebase.toml` and `codebase.lock` are as they were\n",
        "error: nothing was installed, and codebase.lock was not written\n",
    );
    for (label, contract) in [
        (
            "xz-alone",
            "schema = 1\n\n[toolchain.tools]\nacme-xz = \"1.2.0\"\n",
        ),
        (
            "xz-second",
            "schema = 1\n\n[toolchain.tools]\nacme = \"1.2.0\"\nacme-xz = \"1.2.0\"\n",
        ),
    ] {
        let repo = ToolRepo::new(label, contract, &["acme", "acme-xz"])?;
        let output = repo.run(
            Some(&server),
            &["setup", "--platform", "linux-x64-gnu"],
            &[],
        )?;
        assert_eq!(
            code(&output),
            1,
            "{label}: {}{}",
            out(&output),
            err(&output)
        );
        assert_eq!(err(&output), refusal, "{label}");
        assert_eq!(out(&output), "", "{label}");
        assert_eq!(repo.read("codebase.lock"), None, "{label}");
        assert_eq!(
            repo.read("codebase.toml"),
            Some(contract.to_owned()),
            "{label}"
        );
        assert_eq!(repo.home_files("tools")?, Vec::<String>::new(), "{label}");
        assert_eq!(server.total(), 0, "{label}: refused before any request");
    }
    Ok(())
}
