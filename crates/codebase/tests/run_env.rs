//! Milestone J3 acceptance check (MIS-0026), the environment: a task of `codebase run` sees
//! exactly the allowlist of `exec --strict`, the `pass` and `hashed` names of `[env]` and of the
//! task, and the variables of its environment files, and nothing else: a canary variable and a
//! fake secret of the parent are absent, also from a `script`. Its PATH is the tools of the
//! contract, then the system directories. A loose environment, a persistent task, a template,
//! a pipe or a `$` in `run`, a missing or broken environment file and a tool that is not
//! installed each stop the run with their error before any task starts.

#[path = "support/run_fixture.rs"]
mod run_fixture;

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_tools::Platform;
use run_fixture::{RunRepo, TOOL_ARGS, Test, code, err, fx, has_git, out};
use sha2::{Digest, Sha256};

/// The fixture tool's own test: it does nothing unless this binary runs as a fixture task.
#[test]
fn fixture_tool() {
    run_fixture::act_as_tool();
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
    if cfg!(windows) {
        NAMES.iter().any(|n| n.eq_ignore_ascii_case(name))
            || WINDOWS_NAMES.iter().any(|n| n.eq_ignore_ascii_case(name))
            || name.to_ascii_uppercase().starts_with("CODEBASE_")
    } else {
        NAMES.contains(&name) || name.starts_with("CODEBASE_")
    }
}

/// A name as it is compared: without case on Windows.
fn norm(name: &str) -> String {
    if cfg!(windows) {
        name.to_ascii_uppercase()
    } else {
        name.to_owned()
    }
}

/// The variables a fixture printed: names and values.
fn printed_env(stdout: &str, prefix: &str) -> (BTreeSet<String>, Vec<(String, String)>) {
    let mut names = BTreeSet::new();
    let mut values = Vec::new();
    for line in stdout.lines() {
        let Some(line) = line.strip_prefix(prefix) else {
            continue;
        };
        if let Some(list) = line.strip_prefix("env=") {
            names.extend(list.split(',').filter(|n| !n.is_empty()).map(norm));
        } else if let Some((name, value)) = line
            .strip_prefix("var ")
            .and_then(|rest| rest.split_once('='))
        {
            values.push((norm(name), value.to_owned()));
        }
    }
    (names, values)
}

const PARENT: [(&str, &str); 6] = [
    ("CANARY_VARIABLE", "canary"),
    ("FAKE_SECRET_TOKEN", "not-a-real-secret-0000"),
    ("CONTRACT_PASS", "from-contract"),
    ("TASK_PASS", "from-task"),
    ("TASK_HASHED", "hashed"),
    ("NODE_OPTIONS", "--not-passed"),
];

/// The variables a script's shell sets for its own children.
const SHELL_OWN: [&str; 5] = ["PWD", "OLDPWD", "SHLVL", "_", "PROMPT"];
/// `cmd` sets these two itself for the script it runs.
const WINDOWS_SHELL_OWN: &[&str] = if cfg!(windows) {
    &["COMSPEC", "PATHEXT"]
} else {
    &[]
};

#[test]
fn a_task_sees_exactly_its_allowlist_names_and_files() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let script = if cfg!(windows) {
        format!("\"{}\" {TOOL_ARGS}", run_fixture::FX)
    } else {
        format!("exec '{}' {TOOL_ARGS}", run_fixture::FX)
    };
    let contract = format!(
        "schema = 1\n\n[env]\npass = [\"CONTRACT_PASS\", \"PATH\"]\nfiles = [\"ci.env.example\"]\n\n\
         [tasks.show]\nfor = \"*\"\nrun = '''{}'''\nenv = {{ pass = [\"TASK_PASS\", \"NOT_SET_ANYWHERE\"], hashed = [\"TASK_HASHED\"], files = [\"/task.env.example\"] }}\n\n\
         [tasks.shell]\nfor = \"*\"\nscript = '''{script}'''\nenv = {{ files = [\"script.env.example\"] }}\n",
        fx("env")
    );
    let repo = RunRepo::new("env", &contract, &["a"])?;
    repo.write("ci.env.example", "# the CI file\nFROM_CI=ci\nSHARED=ci\n")?;
    repo.write("task.env.example", "FROM_TASK_FILE=task\r\nSHARED=task\n")?;
    repo.write("script.env.example", "CODEBASE_RUN_FX=env\n")?;
    // On Unix the Windows names are decoys of the parent that no task may see (TEMP excepted,
    // which the allowlist of every system keeps); on Windows they are the runner's own.
    let mut parent = PARENT.to_vec();
    if !cfg!(windows) {
        parent.extend(WINDOWS_NAMES.map(|name| (name, "decoy-of-the-test")));
    }
    let output = repo.run(&["run", "show", "shell", "--jobs", "1"], &parent)?;
    let stdout = out(&output);
    assert_eq!(code(&output), 0, "{stdout}{}", err(&output));

    let codebase_env: Vec<String> = std::env::vars_os()
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .filter(|k| k != run_fixture::ACTIONS)
        .chain(["CODEBASE_HOME".to_owned()])
        .chain(
            parent
                .iter()
                .filter(|_| !cfg!(windows))
                .map(|(name, _)| (*name).to_owned()),
        )
        .collect();
    let mut expected: BTreeSet<String> = codebase_env
        .iter()
        .filter(|name| allowed(name))
        .map(|name| norm(name))
        .collect();
    expected.extend(
        [
            "PATH",
            "CONTRACT_PASS",
            "TASK_PASS",
            "TASK_HASHED",
            "FROM_CI",
            "FROM_TASK_FILE",
            "SHARED",
            run_fixture::ACTIONS,
        ]
        .map(norm),
    );
    let (names, values) = printed_env(&stdout, "packages/a#show | ");
    assert_eq!(names, expected, "{stdout}");
    for (name, value) in [
        ("CONTRACT_PASS", "from-contract"),
        ("TASK_PASS", "from-task"),
        ("TASK_HASHED", "hashed"),
        ("FROM_CI", "ci"),
        ("FROM_TASK_FILE", "task"),
        // The task's file comes after the contract's.
        ("SHARED", "task"),
    ] {
        assert!(
            values.contains(&(norm(name), value.to_owned())),
            "{name}={value} in {values:?}"
        );
    }
    // On Windows each Windows name reaches the task with the value of Codebase's environment.
    if cfg!(windows) {
        for name in WINDOWS_NAMES {
            let own = std::env::vars_os()
                .find(|(key, _)| key.to_string_lossy().eq_ignore_ascii_case(name))
                .map(|(_, value)| value.to_string_lossy().into_owned())
                .ok_or_else(|| format!("{name} is not set on this Windows machine"))?;
            assert!(
                values.contains(&(norm(name), own.clone())),
                "{name}={own} in {values:?}"
            );
        }
    } else {
        for name in WINDOWS_NAMES.iter().filter(|name| **name != "TEMP") {
            assert!(!names.contains(*name), "{name} reached a task on Unix");
        }
    }

    // The script's shell may add its own variables, nothing of the parent.
    let (names, _) = printed_env(&stdout, "packages/a#shell | ");
    assert!(!names.is_empty(), "{stdout}");
    for absent in [
        "CANARY_VARIABLE",
        "FAKE_SECRET_TOKEN",
        "NODE_OPTIONS",
        "TASK_PASS",
    ] {
        assert!(
            !names.contains(&norm(absent)),
            "{absent} reached the script"
        );
    }
    let shell_own: BTreeSet<String> = SHELL_OWN
        .iter()
        .chain(WINDOWS_SHELL_OWN)
        .map(|n| norm(n))
        .collect();
    let mut script_expected: BTreeSet<String> = codebase_env
        .iter()
        .filter(|name| allowed(name))
        .map(|name| norm(name))
        .collect();
    script_expected.extend(["PATH", "CONTRACT_PASS", "FROM_CI", "SHARED"].map(norm));
    script_expected.insert(norm(run_fixture::ACTIONS));
    let extra: BTreeSet<&String> = names
        .difference(&script_expected)
        .filter(|n| !shell_own.contains(*n))
        .collect();
    assert!(extra.is_empty(), "the script saw {extra:?}");
    assert!(
        !stdout.contains("not-a-real-secret") && !stdout.contains("canary"),
        "{stdout}"
    );
    Ok(())
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

const SHA_ACME: &str = "1111111111111111111111111111111111111111111111111111111111111111";

/// `acme` 1.0.0 locked for `platform`, its manifest copied from `tests/fixtures/exec/`; its
/// tree installed in the store when `install`. Returns the directory of its binary.
fn acme(repo: &RunRepo, platform: &str, install: bool) -> Result<String, Box<dyn Error>> {
    let manifest = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/exec/acme.toml"),
    )?;
    fs::create_dir_all(repo.dir.join("tools"))?;
    fs::write(repo.dir.join("tools/acme.toml"), &manifest)?;
    let file = if platform.starts_with("windows") {
        "acme-1.0.0.zip"
    } else {
        "acme-1.0.0.tar.gz"
    };
    repo.write(
        "codebase.lock",
        &format!(
            "version = 1\n\n[[tool]]\nname = \"acme\"\nversion = \"1.0.0\"\nmanifest = \"sha256:{}\"\n\n[tool.platform.{platform}]\nurl = \"https://downloads.acme.example/acme/v1.0.0/{file}\"\nsha256 = \"{SHA_ACME}\"\nverified = [\"checksums:sha256sum\"]\n",
            sha256(&manifest)
        ),
    )?;
    let tree = repo
        .home
        .join("tools")
        .join("acme")
        .join("1.0.0")
        .join(platform);
    let bin_dir = tree.join("bin");
    if install {
        fs::create_dir_all(&bin_dir)?;
        let exe = if platform.starts_with("windows") {
            "acme.exe"
        } else {
            "acme"
        };
        fs::copy(std::env::current_exe()?, bin_dir.join(exe))?;
        fs::write(tree.join(".codebase-installed"), format!("{SHA_ACME}\n"))?;
    }
    Ok(std::path::absolute(bin_dir)?.to_string_lossy().into_owned())
}

fn tool_contract() -> String {
    format!(
        "schema = 1\n\n[toolchain.tools]\nacme = \"1.0.0\"\n\n[tasks.tool]\nfor = \"*\"\nrun = '''{}=env acme {TOOL_ARGS}'''\n\n[tasks.marker]\nfor = \"*\"\nrun = '''{}'''\n",
        run_fixture::ACTIONS,
        fx("write:started.txt")
    )
}

#[test]
fn path_is_the_tools_then_the_system_directories() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let Some(platform) = Platform::current().map(Platform::id) else {
        eprintln!("skipped: this machine is not one of the platforms of the tools");
        return Ok(());
    };
    let repo = RunRepo::new("path", &tool_contract(), &["a"])?;
    let bin_dir = acme(&repo, platform, true)?;
    let output = repo.run(&["run", "tool"], &[])?;
    let stdout = out(&output);
    assert_eq!(code(&output), 0, "{stdout}{}", err(&output));
    let system = if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_default();
        format!(";{root}\\System32")
    } else {
        ":/usr/bin:/bin".to_owned()
    };
    let (_, values) = printed_env(&stdout, "packages/a#tool | ");
    let path = values
        .iter()
        .find(|(name, _)| name == &norm("PATH"))
        .map(|(_, value)| value.clone());
    assert_eq!(path, Some(format!("{bin_dir}{system}")), "{stdout}");
    Ok(())
}

#[test]
fn a_tool_that_is_not_installed_stops_the_run_before_any_task() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let Some(platform) = Platform::current().map(Platform::id) else {
        eprintln!("skipped: this machine is not one of the platforms of the tools");
        return Ok(());
    };
    let repo = RunRepo::new("notool", &tool_contract(), &["a"])?;
    acme(&repo, platform, false)?;
    let output = repo.run(&["run", "marker", "tool"], &[])?;
    let stderr = err(&output);
    assert_eq!(code(&output), 4, "{stderr}");
    assert!(
        stderr.contains(codebase_store::codes::NOT_INSTALLED),
        "{stderr}"
    );
    assert!(
        stderr.contains("`acme`") && stderr.contains("codebase setup"),
        "{stderr}"
    );
    assert!(!repo.project_file("a", "started.txt").exists());
    Ok(())
}

/// A contract whose `marker` task would write a file, and `extra`.
fn refused(label: &str, extra: &str, code_expected: &str) -> Test {
    let contract = format!(
        "schema = 1\n\n[tasks.marker]\nfor = \"*\"\nrun = '''{}'''\n\n{extra}",
        fx("write:started.txt")
    );
    let repo = RunRepo::new(label, &contract, &["a"])?;
    let output = repo.run(&["run", "marker", "bad"], &[])?;
    let stderr = err(&output);
    assert_eq!(code(&output), 2, "{label}: {}{stderr}", out(&output));
    assert!(stderr.contains(code_expected), "{label}: {stderr}");
    assert!(
        !repo.project_file("a", "started.txt").exists(),
        "{label}: a task started"
    );
    Ok(())
}

#[test]
fn each_refusal_stops_the_run_before_any_task() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let bad = |body: &str| format!("[tasks.bad]\nfor = \"*\"\n{body}\n");
    for (label, extra, expected) in [
        (
            "loose",
            format!("{}\n[env]\nmode = \"loose\"\n", bad("run = \"x\"")),
            "CBK-0527",
        ),
        (
            "loose-task",
            bad("run = \"x\"\nenv = { mode = \"loose\" }"),
            "CBK-0527",
        ),
        (
            "persistent",
            bad("run = \"x\"\npersistent = true"),
            "CBK-0528",
        ),
        (
            "template",
            bad("run = \"vitest --maxWorkers={{ resources.cpus }}\""),
            "CBK-0529",
        ),
        ("pipe", bad("run = \"a | b\""), "CBK-0530"),
        ("dollar", bad("run = \"echo $HOME\""), "CBK-0530"),
        (
            "missing-file",
            bad("run = \"x\"\nenv = { files = [\"missing.env.example\"] }"),
            "CBK-0531",
        ),
    ] {
        refused(label, &extra, expected)?;
    }
    Ok(())
}

#[test]
fn a_line_of_an_environment_file_that_is_not_key_value_is_an_error_with_its_number() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[env]\nfiles = [\"ci.env.example\"]\n\n[tasks.marker]\nfor = \"*\"\nrun = '''{}'''\n",
        fx("write:started.txt")
    );
    let repo = RunRepo::new("envline", &contract, &["a"])?;
    repo.write("ci.env.example", "A=1\n# fine\nexport B=2\n")?;
    let output = repo.run(&["run", "marker"], &[])?;
    let stderr = err(&output);
    assert_eq!(code(&output), 2, "{stderr}");
    assert!(stderr.contains("CBK-0532"), "{stderr}");
    assert!(stderr.contains("line 3"), "{stderr}");
    assert!(!repo.project_file("a", "started.txt").exists());
    Ok(())
}

#[test]
fn a_nul_in_an_environment_file_is_a_bad_line() -> Test {
    if !has_git() {
        eprintln!("skipped: git is not available");
        return Ok(());
    }
    let contract = format!(
        "schema = 1\n\n[env]\nfiles = [\"ci.env.example\"]\n\n[tasks.marker]\nfor = \"*\"\nrun = '''{}'''\n",
        fx("write:started.txt")
    );
    let repo = RunRepo::new("envnul", &contract, &["a"])?;
    repo.write("ci.env.example", "A=1\nB=x\u{0}y\n")?;
    let output = repo.run(&["run", "marker"], &[])?;
    let stderr = err(&output);
    assert_eq!(code(&output), 2, "{stderr}");
    assert!(stderr.contains("CBK-0532"), "{stderr}");
    assert!(stderr.contains("line 2"), "{stderr}");
    assert!(!repo.project_file("a", "started.txt").exists());
    Ok(())
}
