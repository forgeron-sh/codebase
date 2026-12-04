//! Milestone J1 acceptance check (MIS-0023): `codebase exec` runs a command with the PATH built
//! by Codebase. Two fixture tools (copies of this test binary, see `support/exec_tool.rs`) are
//! installed in a temporary store home for the platform of the machine; they print their own
//! name, path, `PATH` and environment.

#[path = "support/exec_tool.rs"]
mod exec_tool;
mod support;

use std::collections::BTreeSet;
use std::path::Path;

use codebase_tools::Platform;
use exec_tool::{
    EXIT_VARIABLE, Entry, ExecRepo, SHOW_VARIABLE, TOOL_ARGS, TOOL_VARIABLE, bin_path, lock_text,
    printed,
};
use support::{Test, code, err, out};

/// The fixture tool's own test: it does nothing unless the test binary runs as a fixture tool.
#[test]
fn fixture_tool() {
    exec_tool::act_as_tool();
}

const SHA_ACME: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const SHA_TWO: &str = "2222222222222222222222222222222222222222222222222222222222222222";

/// `acme-two` first: the PATH follows the order of the contract, not the order of the names.
const CONTRACT: &str = "schema = 1\n\n[toolchain.tools]\nacme-two = \"2.0.0\"\nacme = \"1.0.0\"\n";

/// The platform of the machine, or `None` (with a message) on a machine that is not one of the
/// platforms of the tools.
fn current() -> Option<&'static str> {
    let platform = Platform::current().map(Platform::id);
    if platform.is_none() {
        eprintln!("skipped: this machine is not one of the platforms of the tools");
    }
    platform
}

/// A repository with `acme` and `acme-two` installed and locked for `platform`.
fn installed(
    label: &str,
    contract: &str,
    platform: &str,
) -> Result<ExecRepo, Box<dyn std::error::Error>> {
    let repo = ExecRepo::new(label, contract, &["acme", "acme-two", "acme-three"])?;
    repo.install("acme", "1.0.0", platform, SHA_ACME)?;
    repo.install("acme-two", "2.0.0", platform, SHA_TWO)?;
    let lock = lock_text(&[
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
    ])?;
    repo.write("codebase.lock", &lock)?;
    Ok(repo)
}

/// `exec -- <tool> <the arguments that make it a fixture tool>`, with `flags` before `--`.
fn exec_args<'a>(flags: &[&'a str], tool: &'a str) -> Vec<&'a str> {
    let mut args = vec!["exec"];
    args.extend_from_slice(flags);
    args.push("--");
    args.push(tool);
    args.extend_from_slice(&TOOL_ARGS);
    args
}

/// The directory of a tool's binary in the store, as the child sees it on its PATH.
fn bin_dir(repo: &ExecRepo, name: &str, version: &str, platform: &str) -> String {
    let bin = repo
        .tree(name, version, platform)
        .join(bin_path(name, platform));
    let dir = bin.parent().map(Path::to_path_buf).unwrap_or_default();
    std::path::absolute(dir)
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn separator() -> &'static str {
    if cfg!(windows) { ";" } else { ":" }
}

#[test]
fn exec_puts_the_tools_first_on_path_in_the_order_of_the_contract() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = installed("order", CONTRACT, platform)?;
    let inherited = std::env::var("PATH").unwrap_or_default();
    let output = repo.run(
        &exec_args(&[], "acme"),
        &[(TOOL_VARIABLE, "1")],
        &["GOTOOLCHAIN"],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let stdout = out(&output);
    assert_eq!(printed(&stdout, "tool-name"), Some("acme"), "{stdout}");
    // The `acme` that ran is the one of the store.
    let exe = printed(&stdout, "tool-exe").unwrap_or_default();
    let tree = std::path::absolute(repo.tree("acme", "1.0.0", platform))?;
    assert!(
        Path::new(exe).starts_with(&tree),
        "{exe} is not under {}",
        tree.display()
    );
    let expected = [
        bin_dir(&repo, "acme-two", "2.0.0", platform),
        bin_dir(&repo, "acme", "1.0.0", platform),
        inherited,
    ]
    .join(separator());
    assert_eq!(printed(&stdout, "tool-path"), Some(expected.as_str()));
    // Without a `go` entry, no GOTOOLCHAIN is added.
    assert_eq!(printed(&stdout, "tool-gotoolchain"), Some("<unset>"));

    // The second tool is found the same way.
    let two = repo.run(&exec_args(&[], "acme-two"), &[(TOOL_VARIABLE, "1")], &[])?;
    assert_eq!(code(&two), 0, "{}", err(&two));
    assert_eq!(printed(&out(&two), "tool-name"), Some("acme-two"));
    Ok(())
}

#[test]
fn a_tool_of_the_store_wins_over_one_of_the_same_name_on_the_inherited_path() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = installed("shadow", CONTRACT, platform)?;
    // Another `acme` on the PATH Codebase inherits.
    let decoy = repo.root.join("decoy");
    std::fs::create_dir_all(&decoy)?;
    let file = if cfg!(windows) { "acme.exe" } else { "acme" };
    std::fs::copy(std::env::current_exe()?, decoy.join(file))?;
    let path = std::env::join_paths([decoy.clone()])?;
    let path = path.to_string_lossy().into_owned();
    let output = repo.run(
        &exec_args(&[], "acme"),
        &[(TOOL_VARIABLE, "1"), ("PATH", &path)],
        &[],
    )?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let exe = out(&output);
    let exe = printed(&exe, "tool-exe").unwrap_or_default();
    assert!(!Path::new(exe).starts_with(&decoy), "the decoy ran: {exe}");
    Ok(())
}

/// The names `docs/exec.md` lists for the environment of `--strict` on Windows only (MIS-0030).
const WINDOWS_NAMES: [&str; 5] = ["SystemRoot", "WINDIR", "PATHEXT", "TEMP", "TMP"];

/// The names `docs/exec.md` lists for the environment of `--strict`.
fn allowed(name: &str) -> bool {
    const NAMES: [&str; 15] = [
        "HOME",
        "USERPROFILE",
        "TMPDIR",
        "TEMP",
        "LANG",
        "TERM",
        "CI",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "NO_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "no_proxy",
        "all_proxy",
    ];
    let same = |a: &str, b: &str| {
        if cfg!(windows) {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    };
    // `CODEBASE_MATRIX_*` is set by Codebase for the axes of a matrix, never inherited
    // (MIS-0051): the one name of the `CODEBASE_` prefix that `--strict` does not keep.
    let matrix = name.to_ascii_uppercase().starts_with("CODEBASE_MATRIX_");
    NAMES.iter().any(|known| same(known, name))
        || (cfg!(windows) && WINDOWS_NAMES.iter().any(|known| same(known, name)))
        || (name.starts_with("CODEBASE_") && !matrix)
        || (cfg!(windows) && name.to_ascii_uppercase().starts_with("CODEBASE_") && !matrix)
}

/// The system directories of `--strict` on this system.
fn system_dirs() -> Vec<String> {
    if cfg!(windows) {
        std::env::var("SystemRoot")
            .map(|root| vec![format!("{root}\\System32")])
            .unwrap_or_default()
    } else {
        vec!["/usr/bin".to_owned(), "/bin".to_owned()]
    }
}

#[test]
fn strict_reduces_path_and_the_environment_to_the_allowlist() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = installed("strict", CONTRACT, platform)?;
    let env = [
        (TOOL_VARIABLE, "1"),
        ("LANG", "C"),
        ("CODEBASE_EXEC_EXTRA", "kept"),
        ("SECRET_OF_THE_TEST", "not kept"),
        ("RUSTUP_TOOLCHAIN", "nightly"),
        ("CANARY_OF_THE_TEST", "canary"),
        // Set by Codebase for a matrix, never inherited: not kept, though it has the prefix.
        ("CODEBASE_MATRIX_EVIL", "evil"),
    ];
    let output = repo.run(&exec_args(&["--strict"], "acme"), &env, &["GOTOOLCHAIN"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let stdout = out(&output);

    let mut path = vec![
        bin_dir(&repo, "acme-two", "2.0.0", platform),
        bin_dir(&repo, "acme", "1.0.0", platform),
    ];
    path.extend(system_dirs());
    assert_eq!(
        printed(&stdout, "tool-path"),
        Some(path.join(separator()).as_str())
    );

    // Exactly the variables of the allowlist that Codebase had, and PATH.
    let names: BTreeSet<String> = printed(&stdout, "tool-env")
        .unwrap_or_default()
        .split(',')
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    let normal = |name: &str| {
        if cfg!(windows) {
            name.to_ascii_uppercase()
        } else {
            name.to_owned()
        }
    };
    let mut wanted: BTreeSet<String> = std::env::vars_os()
        .map(|(key, _)| key.to_string_lossy().into_owned())
        .filter(|key| allowed(key) && key != "CODEBASE_OFFLINE" && key != "CODEBASE_TEST_LOOPBACK")
        .map(|key| normal(&key))
        .collect();
    for name in [
        "PATH",
        "LANG",
        "CODEBASE_EXEC_EXTRA",
        TOOL_VARIABLE,
        "CODEBASE_HOME",
    ] {
        wanted.insert(normal(name));
    }
    let names: BTreeSet<String> = names.iter().map(|name| normal(name)).collect();
    assert_eq!(names, wanted, "{stdout}");
    assert!(!names.contains("SECRET_OF_THE_TEST"));
    assert!(!names.contains("RUSTUP_TOOLCHAIN"));
    assert!(!names.contains(&normal("CANARY_OF_THE_TEST")));
    assert!(!names.contains(&normal("CODEBASE_MATRIX_EVIL")), "{stdout}");
    Ok(())
}

/// The value of `name` in the environment of this test, the case of the name ignored on Windows.
fn own_value(name: &str) -> Option<String> {
    std::env::vars_os()
        .find(|(key, _)| {
            let key = key.to_string_lossy();
            if cfg!(windows) {
                key.eq_ignore_ascii_case(name)
            } else {
                key == name
            }
        })
        .map(|(_, value)| value.to_string_lossy().into_owned())
}

#[test]
fn strict_keeps_the_windows_names_with_their_values_on_windows_only() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = installed("strict-windows", CONTRACT, platform)?;
    let show = WINDOWS_NAMES.join(",");
    let mut env = vec![
        (TOOL_VARIABLE, "1"),
        (SHOW_VARIABLE, show.as_str()),
        ("CANARY_OF_THE_TEST", "canary"),
    ];
    // On Unix, the Windows names set in Codebase's environment are decoys that must not reach
    // the child (TEMP excepted, which the allowlist of every system keeps). On Windows they are
    // the runner's own, which the child needs to start.
    if !cfg!(windows) {
        env.extend(WINDOWS_NAMES.map(|name| (name, "decoy-of-the-test")));
    }
    let output = repo.run(&exec_args(&["--strict"], "acme"), &env, &[])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let stdout = out(&output);
    let names: BTreeSet<String> = printed(&stdout, "tool-env")
        .unwrap_or_default()
        .split(',')
        .map(str::to_ascii_uppercase)
        .collect();
    assert!(!names.contains("CANARY_OF_THE_TEST"), "{stdout}");
    for name in WINDOWS_NAMES {
        let shown = stdout
            .lines()
            .find_map(|line| line.strip_prefix(&format!("tool-var {name}=")));
        if cfg!(windows) {
            let own = own_value(name);
            assert!(own.is_some(), "{name} is not set on this Windows machine");
            assert!(
                names.contains(&name.to_ascii_uppercase()),
                "{name}: {stdout}"
            );
            assert_eq!(shown, own.as_deref(), "{name}: {stdout}");
        } else if name == "TEMP" {
            assert_eq!(shown, Some("decoy-of-the-test"), "{stdout}");
        } else {
            assert!(
                !names.contains(name),
                "{name} reached the child on Unix: {stdout}"
            );
            assert_eq!(shown, None, "{stdout}");
        }
    }
    Ok(())
}

#[test]
fn the_exit_code_is_the_commands() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = installed("exit", CONTRACT, platform)?;
    for wanted in [0, 3, 7] {
        let output = repo.run(
            &exec_args(&[], "acme"),
            &[(TOOL_VARIABLE, "1"), (EXIT_VARIABLE, &wanted.to_string())],
            &[],
        )?;
        assert_eq!(code(&output), wanted, "{}", err(&output));
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_command_stopped_by_a_signal_is_said_and_exits_1() -> Test {
    use exec_tool::ABORT_VARIABLE;
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = installed("signal", CONTRACT, platform)?;
    let output = repo.run(
        &exec_args(&[], "acme"),
        &[(TOOL_VARIABLE, "1"), (ABORT_VARIABLE, "1")],
        &[],
    )?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    let signal = exec_tool::SIGNAL;
    assert!(
        err(&output).contains(&format!("error[{signal}]: `acme` was stopped by a signal")),
        "{}",
        err(&output)
    );
    Ok(())
}

#[test]
fn a_tool_that_is_not_installed_is_an_error_that_says_to_run_setup() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let contract = format!("{CONTRACT}acme-three = \"3.0.0\"\n");
    let repo = installed("missing", &contract, platform)?;
    let mark = repo.root.join("ran");
    let mark_text = mark.to_string_lossy().into_owned();
    let output = repo.run(
        &exec_args(&[], "acme"),
        &[(TOOL_VARIABLE, "1"), (exec_tool::MARK_VARIABLE, &mark_text)],
        &[],
    )?;
    assert_eq!(code(&output), 4, "{}", err(&output));
    let missing = codebase_store::codes::NOT_INSTALLED;
    let stderr = err(&output);
    assert!(stderr.contains(&format!("error[{missing}]")), "{stderr}");
    assert!(stderr.contains("`acme-three`"), "{stderr}");
    assert!(stderr.contains("codebase setup"), "{stderr}");
    assert!(!mark.exists(), "nothing runs when a tool is missing");
    Ok(())
}

#[test]
fn a_tree_that_is_not_the_archive_of_the_lock_is_an_error() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = installed("stale", CONTRACT, platform)?;
    let other = "3".repeat(64);
    let lock = lock_text(&[
        Entry {
            name: "acme",
            version: "1.0.0",
            platform,
            sha256: &other,
        },
        Entry {
            name: "acme-two",
            version: "2.0.0",
            platform,
            sha256: SHA_TWO,
        },
    ])?;
    repo.write("codebase.lock", &lock)?;
    let output = repo.run(&exec_args(&[], "acme"), &[(TOOL_VARIABLE, "1")], &[])?;
    assert_eq!(code(&output), 4, "{}", err(&output));
    let stale = exec_tool::TREE_NOT_LOCKED;
    let stderr = err(&output);
    assert!(stderr.contains(&format!("error[{stale}]")), "{stderr}");
    assert!(stderr.contains("codebase setup"), "{stderr}");
    Ok(())
}

#[test]
fn a_command_not_found_is_its_own_error_naming_the_path_searched() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let repo = installed("notfound", CONTRACT, platform)?;
    let output = repo.run(
        &["exec", "--strict", "--", "no-such-command-of-the-test"],
        &[],
        &[],
    )?;
    assert_eq!(code(&output), 4, "{}", err(&output));
    let not_found = exec_tool::COMMAND_NOT_FOUND;
    let stderr = err(&output);
    assert!(stderr.contains(&format!("error[{not_found}]")), "{stderr}");
    assert!(stderr.contains("`no-such-command-of-the-test`"), "{stderr}");
    let mut path = vec![
        bin_dir(&repo, "acme-two", "2.0.0", platform),
        bin_dir(&repo, "acme", "1.0.0", platform),
    ];
    path.extend(system_dirs());
    assert!(stderr.contains(&path.join(separator())), "{stderr}");
    Ok(())
}

#[test]
fn gotoolchain_is_local_with_a_go_entry_and_absent_without() -> Test {
    let Some(platform) = current() else {
        return Ok(());
    };
    let with_go = "schema = 1\n\n[toolchain]\ngo = \"1.23.4\"\n\n[toolchain.tools]\nacme-two = \"2.0.0\"\nacme = \"1.0.0\"\n";
    let repo = installed("go", with_go, platform)?;
    for flags in [&[][..], &["--strict"][..]] {
        let output = repo.run(
            &exec_args(flags, "acme"),
            &[(TOOL_VARIABLE, "1"), ("GOTOOLCHAIN", "auto")],
            &[],
        )?;
        assert_eq!(code(&output), 0, "{}", err(&output));
        assert_eq!(printed(&out(&output), "tool-gotoolchain"), Some("local"));
    }
    let without = installed("nogo", CONTRACT, platform)?;
    for flags in [&[][..], &["--strict"][..]] {
        let output = without.run(
            &exec_args(flags, "acme"),
            &[(TOOL_VARIABLE, "1")],
            &["GOTOOLCHAIN"],
        )?;
        assert_eq!(code(&output), 0, "{}", err(&output));
        assert_eq!(printed(&out(&output), "tool-gotoolchain"), Some("<unset>"));
    }
    Ok(())
}
