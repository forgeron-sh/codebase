//! Milestone J3 acceptance check (MIS-0023): `codebase doctor` names what in the machine would
//! make an install or an exec fail or differ from the lock, one finding per line with a
//! severity, read-only and without running any process. Each check has its own test, with the
//! exact output in `tests/expect/exec/doctor-*.txt`, where `{platform}` is the platform of the
//! machine and `{cargo}`, `{root}` paths of the test.
//!
//! Every variable a check reads is given to the binary by the test (or removed), never set in
//! the test process.

#[path = "support/exec_tool.rs"]
mod exec_tool;
mod support;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Output;

use codebase_tools::Platform;
use exec_tool::{Entry, ExecRepo, expected, lock_text};
use support::{Test, code, err, out};

const SHA_ACME: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const SHA_TWO: &str = "2222222222222222222222222222222222222222222222222222222222222222";

const TOOLS: &str = "[toolchain.tools]\nacme = \"1.0.0\"\nacme-two = \"2.0.0\"\n";

/// Every variable a check of `doctor` reads, removed unless a test gives it.
const READ: [&str; 14] = [
    "HTTPS_PROXY",
    "https_proxy",
    "NO_PROXY",
    "no_proxy",
    "CODEBASE_OFFLINE",
    "GOTOOLCHAIN",
    "GOSUMDB",
    "GOFLAGS",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "HOME",
    "USERPROFILE",
    "PATH",
    "HTTP_PROXY",
];

fn current() -> Option<&'static str> {
    let platform = Platform::current().map(Platform::id);
    if platform.is_none() {
        eprintln!("skipped: this machine is not one of the platforms of the tools");
    }
    platform
}

/// A repository whose contract is `schema = 1` and `rest`, with `acme` and `acme-two`
/// installed and locked for `platform`.
fn repo(label: &str, rest: &str, platform: &str) -> Result<ExecRepo, Box<dyn Error>> {
    let repo = ExecRepo::new(
        label,
        &format!("schema = 1\n\n{rest}"),
        &["acme", "acme-two"],
    )?;
    repo.install("acme", "1.0.0", platform, SHA_ACME)?;
    repo.install("acme-two", "2.0.0", platform, SHA_TWO)?;
    repo.write("codebase.lock", &lock(platform)?)?;
    Ok(repo)
}

fn lock(platform: &str) -> Result<String, Box<dyn Error>> {
    lock_text(&[
        Entry {
            name: "acme",
            version: "1.0.0",
            platform,
            sha256: SHA_ACME,
        },
        Entry {
            name: "acme-two",
            version: "2.0.0",
            platform,
            sha256: SHA_TWO,
        },
    ])
}

/// A fake `cargo` in `<root>/<dir>/bin`, and that directory.
fn cargo_in(repo: &ExecRepo, dir: &str) -> Result<(PathBuf, PathBuf), Box<dyn Error>> {
    let bin = repo.root.join(dir).join("bin");
    std::fs::create_dir_all(&bin)?;
    let file = bin.join(if cfg!(windows) { "cargo.exe" } else { "cargo" });
    std::fs::write(&file, "not run by doctor\n")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok((bin, file))
}

fn path_of(dirs: &[&Path]) -> Result<String, Box<dyn Error>> {
    Ok(std::env::join_paths(dirs)?.to_string_lossy().into_owned())
}

/// `codebase doctor` with only the variables of `env` among those it reads.
fn doctor(repo: &ExecRepo, env: &[(&str, &str)]) -> Result<Output, Box<dyn Error>> {
    repo.run(&["doctor"], env, &READ)
}

/// The expected output `name`, with the placeholders of the test filled in.
fn wanted(name: &str, platform: &str, cargo: Option<&Path>) -> Result<String, Box<dyn Error>> {
    let mut text = expected(name)?.replace("{platform}", platform);
    if let Some(cargo) = cargo {
        text = text.replace("{cargo}", &cargo.display().to_string());
    }
    // Bun's check is said on x86-64 machines only.
    if !cfg!(target_arch = "x86_64") {
        text = text
            .lines()
            .filter(|line| !line.contains(" bun: "))
            .map(|line| format!("{line}\n"))
            .collect();
    }
    Ok(text)
}

#[test]
fn a_clean_repository_gives_only_ok_lines() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let contract = format!(
        "[toolchain]\nrust = {{ from = \"rust-toolchain.toml\" }}\ngo = \"1.23.4\"\n\n{TOOLS}"
    );
    let repo = repo("clean", &contract, platform)?;
    let (bin, cargo) = cargo_in(&repo, "cargo-home")?;
    let home = repo.root.join("cargo-home").to_string_lossy().into_owned();
    let output = doctor(
        &repo,
        &[("PATH", &path_of(&[&bin])?), ("CARGO_HOME", &home)],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let stdout = out(&output);
    assert_eq!(stdout, wanted("doctor-clean.txt", platform, Some(&cargo))?);
    assert!(
        stdout.lines().all(|line| line.starts_with("ok: ")),
        "{stdout}"
    );
    // Doctor writes nothing it leaves: the home holds what it held.
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&repo.home)? {
        files.push(entry?.file_name().to_string_lossy().into_owned());
    }
    assert_eq!(files, ["tools"]);
    Ok(())
}

#[test]
fn a_tree_whose_marker_differs_from_the_lock_is_an_error() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = repo("marker", TOOLS, platform)?;
    let other = "3".repeat(64);
    std::fs::write(
        repo.tree("acme", "1.0.0", platform)
            .join(".codebase-installed"),
        format!("{other}\n"),
    )?;
    let output = doctor(&repo, &[])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert_eq!(out(&output), wanted("doctor-marker.txt", platform, None)?);
    Ok(())
}

#[test]
fn a_tool_not_installed_and_a_tree_without_its_binary_are_said() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = repo("tools", TOOLS, platform)?;
    support::toolcli::remove_tree(&repo.tree("acme-two", "2.0.0", platform))?;
    std::fs::remove_file(
        repo.tree("acme", "1.0.0", platform)
            .join(exec_tool::bin_path("acme", platform)),
    )?;
    let output = doctor(&repo, &[])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert_eq!(out(&output), wanted("doctor-tools.txt", platform, None)?);
    Ok(())
}

#[test]
fn a_lock_without_the_platform_of_the_machine_is_an_error() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = repo("lock", TOOLS, platform)?;
    // The lock has the tools for another platform only.
    let other = if platform == "linux-x64-gnu" {
        "darwin-arm64"
    } else {
        "linux-x64-gnu"
    };
    repo.write("codebase.lock", &lock(other)?)?;
    let output = doctor(&repo, &[])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert_eq!(out(&output), wanted("doctor-lock.txt", platform, None)?);
    Ok(())
}

#[test]
fn a_cargo_outside_the_rustup_home_is_an_error() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let contract = format!("[toolchain]\nrust = \"1.93.0\"\n\n{TOOLS}");
    let repo = repo("cargo", &contract, platform)?;
    let (proxies, _) = cargo_in(&repo, "cargo-home")?;
    let (brew, cargo) = cargo_in(&repo, "brew")?;
    let home = repo.root.join("cargo-home").to_string_lossy().into_owned();
    let output = doctor(
        &repo,
        &[
            ("PATH", &path_of(&[&brew, &proxies])?),
            ("CARGO_HOME", &home),
        ],
    )?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    let text = wanted("doctor-cargo-outside.txt", platform, Some(&cargo))?
        .replace("{proxies}", &proxies.display().to_string());
    assert_eq!(out(&output), text);

    // With the rustup home found from RUSTUP_HOME (its sibling `.cargo/bin`), the same.
    let rustup = repo.root.join("r").join(".rustup");
    let (sibling, sibling_cargo) = cargo_in(&repo, "r/.cargo")?;
    let output = doctor(
        &repo,
        &[
            ("PATH", &path_of(&[&sibling])?),
            ("RUSTUP_HOME", &rustup.to_string_lossy()),
        ],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let stdout = out(&output);
    assert!(
        stdout.contains(&format!(
            "ok: rust: cargo on PATH is a rustup proxy: `{}`\n",
            sibling_cargo.display()
        )),
        "{stdout}"
    );
    Ok(())
}

#[test]
fn gosumdb_off_is_explained_and_the_go_variables_are_shown() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let contract = format!("[toolchain]\ngo = \"1.23.4\"\n\n{TOOLS}");
    let repo = repo("go", &contract, platform)?;
    let output = doctor(
        &repo,
        &[
            ("GOSUMDB", "off"),
            ("GOTOOLCHAIN", "auto"),
            ("GOFLAGS", "-mod=mod"),
        ],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        out(&output),
        wanted("doctor-gosumdb-off.txt", platform, None)?
    );
    Ok(())
}

#[test]
fn bun_is_checked_for_sse42_on_x86_64_only() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let contract = format!("[toolchain]\nbun = \"1.4.3\"\n\n{TOOLS}");
    let repo = repo("bun", &contract, platform)?;
    let output = doctor(&repo, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    // The machines of CI have SSE4.2; the warning is checked by the unit tests of `doctor`.
    assert_eq!(out(&output), wanted("doctor-bun.txt", platform, None)?);
    Ok(())
}

#[test]
fn the_network_settings_are_shown_without_their_values() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = repo("network", TOOLS, platform)?;
    let output = doctor(
        &repo,
        &[
            ("HTTPS_PROXY", "http://someone:hunter2@proxy.example:3128/"),
            ("NO_PROXY", "localhost,internal.example"),
            ("CODEBASE_OFFLINE", "1"),
        ],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let stdout = out(&output);
    assert_eq!(stdout, wanted("doctor-network.txt", platform, None)?);
    for secret in ["someone", "hunter2", "3128", "internal.example"] {
        assert!(!stdout.contains(secret), "{secret} in {stdout}");
        assert!(!err(&output).contains(secret), "{secret} in the errors");
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn an_unwritable_home_is_an_error() -> Test {
    use std::os::unix::fs::PermissionsExt;
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = repo("home", TOOLS, platform)?;
    std::fs::set_permissions(&repo.home, std::fs::Permissions::from_mode(0o555))?;
    let output = doctor(&repo, &[]);
    // Writable again, so that the repository can be removed.
    std::fs::set_permissions(&repo.home, std::fs::Permissions::from_mode(0o755))?;
    let output = output?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert_eq!(
        out(&output),
        wanted("doctor-unwritable.txt", platform, None)?
    );
    Ok(())
}

#[cfg(not(unix))]
#[test]
fn an_unwritable_home_is_an_error() {
    eprintln!(
        "skipped: the read-only attribute of a directory does not stop writes in it on Windows"
    );
}

#[test]
fn a_home_that_does_not_exist_yet_is_ok() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = repo("nohome", "", platform)?;
    let missing = repo.root.join("not-yet").join("home");
    let output = repo.run(
        &["doctor"],
        &[("CODEBASE_HOME", &missing.to_string_lossy())],
        &READ,
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(out(&output), wanted("doctor-no-home.txt", platform, None)?);
    assert!(!missing.exists(), "doctor created the home");
    Ok(())
}

#[test]
fn no_userinfo_of_a_go_variable_or_a_proxy_is_printed() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let contract = format!("[toolchain]\ngo = \"1.23.4\"\n\n{TOOLS}");
    let repo = repo("userinfo", &contract, platform)?;
    let cases = [
        (
            "GOSUMDB",
            "sum.golang.org https://user:pa/ss+tok@sum.example",
        ),
        ("GOSUMDB", "https://u:p#w@sum.example"),
        ("GOSUMDB", "https://user:tok,en@sum.example"),
        ("GOFLAGS", "-x https://me:a b@h.example"),
        (
            "GOFLAGS",
            "-ldflags=-X=main.token=t0k3n -modfile=/home/me/go.mod",
        ),
        ("HTTPS_PROXY", "http://alice:pa/ss@proxy.example"),
        ("HTTPS_PROXY", "http://alice:secret@"),
    ];
    for (name, value) in cases {
        let output = doctor(&repo, &[(name, value)])?;
        let printed = format!("{}{}", out(&output), err(&output));
        for secret in [
            "user", "pa/ss", "tok", "p#w", "me:a", "t0k3n", "/home/me", "alice", "secret",
        ] {
            assert!(
                !printed.contains(secret),
                "{name}={value}: `{secret}` printed:\n{printed}"
            );
        }
    }
    Ok(())
}
