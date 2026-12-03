//! The fixture tasks of the tests of `codebase run --observe` (MIS-0042), over those of
//! `run_fixture.rs`: a fixture task runs a copy of the test binary, whose `fixture_tool` test
//! calls [`act_as_tool`]. It first plays the file actions of [`OBSERVE_ACTIONS`] (make, append,
//! remove, replace a directory by a link), relative to its working directory, then the actions
//! of `run_fixture` ([`super::run_fixture::ACTIONS`]: print, sleep, write its pid, exit with a
//! code), so that one task can write files and then fail.
//!
//! Not every test binary that includes this module uses all of it.
#![allow(dead_code)]

use std::error::Error;
use std::fs;
use std::path::Path;

use regex::Regex;

use super::run_fixture::{ACTIONS, FX, TOOL_ARGS};

/// The file actions of a fixture task, separated by commas.
pub const OBSERVE_ACTIONS: &str = "CODEBASE_OBSERVE_FX";

/// What the fixture task does when it is run as one.
pub fn act_as_tool() {
    let Some(actions) = std::env::var_os(OBSERVE_ACTIONS) else {
        super::run_fixture::act_as_tool();
        return;
    };
    let actions = actions.to_string_lossy().into_owned();
    for action in actions.split(',').filter(|a| !a.is_empty()) {
        let (verb, rest) = action.split_once(':').unwrap_or((action, ""));
        let done = match verb {
            // `mk:<path>`: writes the file, its directories made first.
            "mk" => make(Path::new(rest)),
            // `append:<path>`: appends a line to the file.
            "append" => fs::read(rest)
                .and_then(|mut bytes| {
                    bytes.extend_from_slice(b"appended\n");
                    fs::write(rest, bytes)
                })
                .map_err(Into::into),
            // `rm:<path>`: removes the file.
            "rm" => fs::remove_file(rest).map_err(Into::into),
            // `swap:<dir>:<target>`: moves the directory away (to `<dir>.old`) and puts a link
            // to `<target>` in its place.
            "swap" => {
                let (dir, target) = rest.split_once(':').unwrap_or((rest, ""));
                fs::rename(dir, format!("{dir}.old"))
                    .map_err(Into::into)
                    .and_then(|()| link_dir(Path::new(target), Path::new(dir)))
            }
            _ => Ok(()),
        };
        if let Err(error) = done {
            eprintln!("fixture: {action}: {error}");
            std::process::exit(3);
        }
    }
    if std::env::var_os(ACTIONS).is_some() {
        super::run_fixture::act_as_tool();
    }
    std::process::exit(0);
}

fn make(path: &Path) -> Result<(), Box<dyn Error>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, "observed\n")?;
    Ok(())
}

/// A link to the directory `target` at `link`: a symbolic link on Unix, a junction on Windows,
/// which needs no privilege.
pub fn link_dir(target: &Path, link: &Path) -> Result<(), Box<dyn Error>> {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link)?;
    #[cfg(windows)]
    {
        let status = std::process::Command::new("cmd")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .status()?;
        if !status.success() {
            return Err("mklink /J failed".into());
        }
    }
    Ok(())
}

/// The command of a fixture task with file actions then run actions, for a `run` written as a
/// TOML literal string.
pub fn ox(files: &str, run: &str) -> String {
    format!("{OBSERVE_ACTIONS}='{files}' {ACTIONS}='{run}' '{FX}' {TOOL_ARGS}")
}

/// A file of `tests/expect/observe/`, with LF line ends.
pub fn expected(name: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/expect/observe")
            .join(name),
    )?
    .replace("\r\n", "\n"))
}

/// The standard output without the lines of the tasks, the duration that ends each line of
/// the summary masked.
pub fn summary_and_observe(stdout: &str) -> Result<String, Box<dyn Error>> {
    let task_line = Regex::new(r"^\S+ \|( |$)")?;
    let duration = Regex::new(r"  \d+\.\ds$")?;
    Ok(stdout
        .lines()
        .filter(|line| !task_line.is_match(line))
        .map(|line| format!("{}\n", duration.replace(line, "  <duration>")))
        .collect())
}

/// The summary lines only: the tasks and the totals.
pub fn summary_only(stdout: &str) -> Result<String, Box<dyn Error>> {
    Ok(summary_and_observe(stdout)?
        .lines()
        .filter(|line| !line.starts_with("observe:") && !line.starts_with("  "))
        .map(|line| format!("{line}\n"))
        .collect())
}

/// Commits every file of the repository at `dir`, with a configuration that does not depend on
/// the machine.
pub fn commit_all(dir: &Path) -> Result<(), Box<dyn Error>> {
    for args in [vec!["add", "-A"], vec!["commit", "-q", "-m", "more"]] {
        let output = std::process::Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.autocrlf=false",
            ])
            .args(&args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()?;
        if !output.status.success() {
            return Err(format!(
                "git {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
    }
    Ok(())
}

/// The root of the repository of Codebase.
pub fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The report at `path`, its `stats` masked, checked against `schema/codebase-observe-1.json`.
pub fn report(path: &Path) -> Result<serde_json::Value, Box<dyn Error>> {
    let mut value: serde_json::Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    let schema: serde_json::Value = serde_json::from_str(&fs::read_to_string(
        root().join("schema/codebase-observe-1.json"),
    )?)?;
    let validator = jsonschema::validator_for(&schema)?;
    let errors: Vec<String> = validator
        .iter_errors(&value)
        .map(|e| e.to_string())
        .collect();
    if !errors.is_empty() {
        return Err(format!("the report is not valid: {errors:?}\n{value:#}").into());
    }
    if let Some(stats) = value.get_mut("stats") {
        *stats = serde_json::Value::String("<masked>".to_owned());
    }
    Ok(value)
}
