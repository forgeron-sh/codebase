//! The fixture tools of the tests of `codebase exec`, `--print-identity` and `codebase doctor`
//! (MIS-0023), and a repository with a store home whose trees the tests write themselves.
//!
//! A fixture tool is a copy of the running test binary, put in the store as the binary of a
//! made-up tool of `tests/fixtures/exec/`. Run with the arguments of [`TOOL_ARGS`] and with
//! [`TOOL_VARIABLE`] set, it runs only its `fixture_tool` test, which calls [`act_as_tool`]: it
//! prints its own name, its path, `PATH`, the names of its environment and `GOTOOLCHAIN`, leaves a
//! file when [`MARK_VARIABLE`] names one, and exits with the status of [`EXIT_VARIABLE`]. It is a
//! compiled program, so it runs on the three systems with no shell. Its variables start with
//! `CODEBASE_`, which the strict environment of `exec` keeps.
//!
//! Not every test binary that includes this module uses all of it.
#![allow(dead_code)]

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::support::sha256;
use crate::support::toolcli::remove_tree;

/// Set for the fixture tool: without it, its test does nothing.
pub const TOOL_VARIABLE: &str = "CODEBASE_EXEC_FIXTURE_TOOL";
/// A file the fixture tool creates when it runs.
pub const MARK_VARIABLE: &str = "CODEBASE_EXEC_FIXTURE_MARK";
/// The exit status of the fixture tool.
pub const EXIT_VARIABLE: &str = "CODEBASE_EXEC_FIXTURE_EXIT";
/// When set, the fixture tool aborts (a signal on Unix).
pub const ABORT_VARIABLE: &str = "CODEBASE_EXEC_FIXTURE_ABORT";
/// Names, separated by commas, whose values the fixture tool prints (`tool-var NAME=value`).
pub const SHOW_VARIABLE: &str = "CODEBASE_EXEC_FIXTURE_SHOW";

/// The codes of `docs/exec.md` the tests look for.
pub const TREE_NOT_LOCKED: &str = "CBK-0507";
pub const NATIVE_PIN: &str = "CBK-0508";
pub const COMMAND_NOT_FOUND: &str = "CBK-0509";
pub const SIGNAL: &str = "CBK-0511";

/// The arguments that make a copy of the test binary run its `fixture_tool` test alone.
pub const TOOL_ARGS: [&str; 4] = ["fixture_tool", "--exact", "--nocapture", "--test-threads=1"];

/// What the fixture tool does when it is run as one. Called by the `fixture_tool` test of each
/// test binary that installs a fixture tool.
pub fn act_as_tool() {
    if std::env::var_os(TOOL_VARIABLE).is_none() {
        return;
    }
    let exe = std::env::current_exe().unwrap_or_default();
    let name = exe
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut names: Vec<String> = std::env::vars_os()
        .map(|(key, _)| key.to_string_lossy().into_owned())
        .filter(|key| !key.starts_with('='))
        .collect();
    names.sort();
    // libtest has written `test fixture_tool ... ` without an end of line.
    println!();
    println!("tool-name={name}");
    println!("tool-exe={}", exe.display());
    println!(
        "tool-path={}",
        std::env::var_os("PATH")
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default()
    );
    println!("tool-env={}", names.join(","));
    for name in std::env::var(SHOW_VARIABLE).unwrap_or_default().split(',') {
        if let Some(value) = std::env::var_os(name).filter(|_| !name.is_empty()) {
            println!("tool-var {name}={}", value.to_string_lossy());
        }
    }
    println!(
        "tool-gotoolchain={}",
        std::env::var("GOTOOLCHAIN").unwrap_or_else(|_| "<unset>".to_owned())
    );
    if let Some(mark) = std::env::var_os(MARK_VARIABLE) {
        fs::write(mark, "the tool ran\n").ok();
    }
    if std::env::var_os(ABORT_VARIABLE).is_some() {
        std::process::abort();
    }
    let code = std::env::var(EXIT_VARIABLE)
        .ok()
        .and_then(|value| value.parse::<i32>().ok())
        .unwrap_or(0);
    std::process::exit(code);
}

/// The line the fixture tool printed after `key=`.
pub fn printed<'a>(output: &'a str, key: &str) -> Option<&'a str> {
    output
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{key}=")))
}

/// A fixture manifest of `tests/fixtures/exec/`.
pub fn manifest(name: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(fs::read(
        crate::support::repo_root()
            .join("tests/fixtures/exec")
            .join(format!("{name}.toml")),
    )?)
}

/// A file of `tests/expect/exec/`, with LF line ends.
pub fn expected(name: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        crate::support::repo_root()
            .join("tests/expect/exec")
            .join(name),
    )?
    .replace("\r\n", "\n"))
}

/// The binary of a fixture tool in its tree, as the manifests of `tests/fixtures/exec/` say.
pub fn bin_path(name: &str, platform: &str) -> String {
    if platform.starts_with("windows") {
        format!("bin/{name}.exe")
    } else {
        format!("bin/{name}")
    }
}

/// One `[[tool]]` entry of the lock: a tool at a version, one platform, the archive's SHA-256.
pub struct Entry<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub platform: &'a str,
    pub sha256: &'a str,
}

/// The text of `codebase.lock` with these entries.
pub fn lock_text(entries: &[Entry<'_>]) -> Result<String, Box<dyn Error>> {
    let mut out = String::from("version = 1\n");
    for entry in entries {
        let digest = sha256(&manifest(entry.name)?);
        let (name, version) = (entry.name, entry.version);
        let file = if entry.platform.starts_with("windows") {
            format!("{name}-{version}.zip")
        } else {
            format!("{name}-{version}.tar.gz")
        };
        out.push_str(&format!(
            "\n[[tool]]\nname = \"{name}\"\nversion = \"{version}\"\nmanifest = \"sha256:{digest}\"\n\n[tool.platform.{}]\nurl = \"https://downloads.acme.example/{name}/v{version}/{file}\"\nsha256 = \"{}\"\nverified = [\"checksums:sha256sum\"]\n",
            entry.platform, entry.sha256
        ));
    }
    Ok(out)
}

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A repository (`repo/`) and a store home (`home/`) side by side, removed at the end.
pub struct ExecRepo {
    pub root: PathBuf,
    pub dir: PathBuf,
    pub home: PathBuf,
}

impl ExecRepo {
    /// `codebase.toml` is `contract`; `manifests` are copied from `tests/fixtures/exec/`.
    pub fn new(label: &str, contract: &str, manifests: &[&str]) -> Result<Self, Box<dyn Error>> {
        // Short: the trees of the store are nested a few levels under it.
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "ex-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if root.exists() {
            remove_tree(&root)?;
        }
        let dir = root.join("repo");
        let home = root.join("home");
        fs::create_dir_all(dir.join("tools"))?;
        fs::create_dir_all(&home)?;
        fs::write(dir.join("codebase.toml"), contract)?;
        for name in manifests {
            fs::write(
                dir.join("tools").join(format!("{name}.toml")),
                manifest(name)?,
            )?;
        }
        Ok(Self { root, dir, home })
    }

    pub fn write(&self, file: &str, text: &str) -> Result<(), Box<dyn Error>> {
        let path = self.dir.join(file);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text)?;
        Ok(())
    }

    /// Writes the tree of `name` at `version` for `platform` into the store, as an install
    /// leaves it: the binary (a copy of the running test binary, so that it runs) and the
    /// marker holding `sha256`.
    pub fn install(
        &self,
        name: &str,
        version: &str,
        platform: &str,
        sha256: &str,
    ) -> Result<PathBuf, Box<dyn Error>> {
        let tree = self.tree(name, version, platform);
        let bin = tree.join(bin_path(name, platform));
        if let Some(parent) = bin.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(std::env::current_exe()?, &bin)?;
        fs::write(tree.join(".codebase-installed"), format!("{sha256}\n"))?;
        Ok(bin)
    }

    /// `tools/<name>/<version>/<platform>` of the store.
    pub fn tree(&self, name: &str, version: &str, platform: &str) -> PathBuf {
        self.home
            .join("tools")
            .join(name)
            .join(version)
            .join(platform)
    }

    /// Runs the binary in the repository with the store home: the environment of the test,
    /// without the variables of `remove`, with those of `env`.
    pub fn run(
        &self,
        args: &[&str],
        env: &[(&str, &str)],
        remove: &[&str],
    ) -> Result<Output, Box<dyn Error>> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_codebase"));
        command
            .args(args)
            .current_dir(&self.dir)
            .env("CODEBASE_HOME", &self.home)
            .env_remove("CODEBASE_OFFLINE")
            .env_remove("CODEBASE_TEST_LOOPBACK")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for key in remove {
            command.env_remove(key);
        }
        for (key, value) in env {
            command.env(key, value);
        }
        Ok(command.output()?)
    }
}

impl Drop for ExecRepo {
    fn drop(&mut self) {
        drop(remove_tree(&self.root));
    }
}
