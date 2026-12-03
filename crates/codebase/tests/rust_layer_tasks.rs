//! MIS-0043: a repository made by `codebase new --shape rust-workspace` and `codebase add
//! crate` has, with no hand edit, the cargo ecosystem (every crate is a project), the tasks
//! `fmt`, `clippy` and `test` declared once for the kind `crate`, a `deny` task that skips
//! without `cargo-deny`, and the workflow `check`; `codebase run check` runs it under the strict
//! PATH of the tasks, a broken formatting fails the `fmt` of its crate, `--affected` selects
//! that crate only, and `codebase update` from rust 1.0.0 brings it all and keeps what the
//! owner wrote.
//!
//! The tests that run cargo are Unix only: the tasks are `sh` scripts (macOS and Windows runners
//! are out of the mission's scope), and they are skipped with a message when no cargo is found
//! where the scripts look for it.

mod support;

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Command;
use std::process::Output;

use serde_json::Value;
use support::update::{TODAY, stage_all};
use support::{Scratch, Test, code, codebase, err, git, init_repository, out, repo_root};

fn policy() -> String {
    format!("path:{}", repo_root().to_string_lossy())
}

/// `codebase new demo --shape rust-workspace`, `git init`, `git add -A`, `codebase add crate
/// utils` and `codebase add crate core`, committed.
fn demo(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let output = codebase(
        &scratch.0,
        &[
            "new",
            "demo",
            "--shape",
            "rust-workspace",
            "--policy",
            &policy(),
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let dir = scratch.0.join("demo");
    git(&dir, &["init", "-q"])?;
    git(&dir, &["add", "-A"])?;
    for name in ["utils", "core"] {
        let output = codebase(&dir, &["add", "crate", name])?;
        assert_eq!(code(&output), 0, "add {name}: {}", err(&output));
    }
    git(&dir, &["add", "-A"])?;
    git(&dir, &["commit", "-q", "-m", "chore: initial commit"])?;
    Ok(dir)
}

fn contract(dir: &Path) -> Result<toml::Table, Box<dyn Error>> {
    Ok(fs::read_to_string(dir.join("codebase.toml"))?.parse::<toml::Table>()?)
}

fn at<'a>(table: &'a toml::Table, path: &[&str]) -> Option<&'a toml::Value> {
    let (first, rest) = path.split_first()?;
    let mut value = table.get(*first)?;
    for key in rest {
        value = value.get(*key)?;
    }
    Some(value)
}

fn str_at<'a>(table: &'a toml::Table, path: &[&str]) -> Option<&'a str> {
    at(table, path).and_then(toml::Value::as_str)
}

fn plan_ids(output: &Output) -> Result<BTreeSet<String>, Box<dyn Error>> {
    assert_eq!(code(output), 0, "{}\n{}", out(output), err(output));
    let json: Value = serde_json::from_str(&out(output))?;
    Ok(json
        .get("tasks")
        .and_then(Value::as_array)
        .ok_or("no tasks")?
        .iter()
        .filter_map(|task| task.get("id")?.as_str().map(str::to_owned))
        .collect())
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn every_crate_is_a_project_of_the_workspace() -> Test {
    let scratch = Scratch::new("rust-layer-workspace")?;
    let dir = demo(&scratch)?;
    let output = codebase(&dir, &["workspace", "--json"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let model: Value = serde_json::from_str(&out(&output))?;
    let projects: BTreeSet<(String, String)> = model
        .get("projects")
        .and_then(Value::as_array)
        .ok_or("projects")?
        .iter()
        .filter_map(|p| {
            Some((
                p.get("id")?.as_str()?.to_owned(),
                p.get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("-")
                    .to_owned(),
            ))
        })
        .collect();
    let expected: BTreeSet<(String, String)> = [
        (".", "repository"),
        ("crates/core", "crate"),
        ("crates/utils", "crate"),
    ]
    .into_iter()
    .map(|(id, kind)| (id.to_owned(), kind.to_owned()))
    .collect();
    assert_eq!(projects, expected);
    Ok(())
}

#[test]
fn the_contract_declares_the_ecosystem_the_tasks_once_and_the_check_workflow() -> Test {
    let scratch = Scratch::new("rust-layer-contract")?;
    let dir = demo(&scratch)?;
    let table = contract(&dir)?;
    assert_eq!(
        str_at(&table, &["ecosystems", "cargo", "projects"]),
        Some("members")
    );
    assert_eq!(
        str_at(&table, &["ecosystems", "cargo", "exact_versions"]),
        Some("all")
    );
    for task in ["fmt", "clippy", "test"] {
        assert_eq!(
            str_at(&table, &["tasks", task, "for"]),
            Some("kind:crate"),
            "{task}"
        );
        let script = str_at(&table, &["tasks", task, "script"]).ok_or(task)?;
        assert!(
            script.contains("Cargo.toml"),
            "{task} reads the package name: {script}"
        );
    }
    assert_eq!(
        str_at(&table, &["tasks", "deny", "for"]),
        Some("kind:repository")
    );
    assert!(
        table.get("project").is_none(),
        "no task is written once per crate"
    );
    let steps: Vec<&str> = at(&table, &["workflows", "check", "steps"])
        .and_then(toml::Value::as_array)
        .ok_or("steps")?
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert_eq!(steps, ["codebase:check", "fmt", "clippy", "test"]);
    Ok(())
}

#[test]
fn plan_check_lists_the_tasks_of_each_crate_and_the_built_in_check() -> Test {
    let scratch = Scratch::new("rust-layer-plan")?;
    let dir = demo(&scratch)?;
    let output = codebase(&dir, &["plan", "check", "--format", "json"])?;
    assert_eq!(
        plan_ids(&output)?,
        set(&[
            "crates/core#clippy",
            "crates/core#fmt",
            "crates/core#test",
            "crates/utils#clippy",
            "crates/utils#fmt",
            "crates/utils#test",
        ])
    );
    let json: Value = serde_json::from_str(&out(&output))?;
    assert_eq!(
        json.pointer("/builtins/0/id").and_then(Value::as_str),
        Some("codebase:check")
    );
    let output = codebase(&dir, &["check"])?;
    assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
    Ok(())
}

#[test]
fn affected_selects_only_the_tasks_of_the_crate_that_changed() -> Test {
    let scratch = Scratch::new("rust-layer-affected")?;
    let dir = demo(&scratch)?;
    let lib = dir.join("crates/core/src/lib.rs");
    let text = fs::read_to_string(&lib)?;
    fs::write(&lib, text + "pub fn  broken( ) {}\n")?;
    let output = codebase(
        &dir,
        &[
            "plan",
            "check",
            "--affected",
            "--base",
            "HEAD",
            "--format",
            "json",
        ],
    )?;
    assert_eq!(
        plan_ids(&output)?,
        set(&["crates/core#clippy", "crates/core#fmt", "crates/core#test"])
    );
    Ok(())
}

// ----- update from rust 1.0.0 (acceptance check 3) -----

fn copy_dir(from: &Path, to: &Path) -> Test {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// A policy repository with `base`, `rust` and the shapes: `v1.0.0` has the files of rust
/// 1.0.0 (`tests/fixtures/update/rust-1.0.0/` over the layer of the tree, without its
/// `CHANGELOG.md`), `v1.1.0` the layers of the tree.
fn policy_repository(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let repo = scratch.0.join("policy");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    for version in ["v1.0.0", "v1.1.0"] {
        for dir in ["layers", "shapes"] {
            if repo.join(dir).exists() {
                fs::remove_dir_all(repo.join(dir))?;
            }
        }
        for layer in ["base", "rust"] {
            copy_dir(
                &repo_root().join("layers").join(layer),
                &repo.join("layers").join(layer),
            )?;
        }
        copy_dir(&repo_root().join("shapes"), &repo.join("shapes"))?;
        if version == "v1.0.0" {
            copy_dir(
                &repo_root().join("tests/fixtures/update/rust-1.0.0"),
                &repo.join("layers/rust"),
            )?;
            let changelog = repo.join("layers/rust/CHANGELOG.md");
            if changelog.exists() {
                fs::remove_file(changelog)?;
            }
        }
        stage_all(&repo)?;
        git(
            &repo,
            &["commit", "-q", "-m", &format!("release {version}")],
        )?;
        git(&repo, &["tag", version])?;
    }
    Ok(repo)
}

#[test]
fn update_from_rust_1_0_0_brings_the_ecosystem_and_the_tasks_and_keeps_the_owners() -> Test {
    let scratch = Scratch::new("rust-layer-update")?;
    let repo = policy_repository(&scratch)?;
    let work = scratch.0.join("work");
    fs::create_dir_all(&work)?;
    let source = format!("git:{}@v1.0.0", repo.to_string_lossy());
    let output = codebase(
        &work,
        &[
            "new",
            "demo",
            "--shape",
            "rust-workspace",
            "--policy",
            &source,
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let dir = work.join("demo");
    let output = codebase(&dir, &["add", "crate", "utils"])?;
    assert_eq!(code(&output), 0, "add: {}", err(&output));
    init_repository(&dir)?;
    let before = contract(&dir)?;
    assert!(before.get("ecosystems").is_none(), "rust 1.0.0 had none");
    assert!(before.get("tasks").is_none(), "rust 1.0.0 had none");

    // The owner changed a file the layer does not patch, and wrote a `fmt` task of their own.
    let readme = fs::read_to_string(dir.join("README.md"))?;
    let readme = readme + "\nOur own words.\n";
    fs::write(dir.join("README.md"), &readme)?;
    let own = fs::read_to_string(dir.join("codebase.toml"))?
        + "\n[tasks.fmt]\nfor = \"kind:crate\"\nrun = \"cargo fmt --all --check\"\n";
    fs::write(dir.join("codebase.toml"), &own)?;
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: our own words"])?;

    let output = codebase(
        &dir,
        &[
            "update",
            "--to",
            "rust@v1.1.0",
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(
        code(&output),
        0,
        "update: {}\n{}",
        out(&output),
        err(&output)
    );

    assert_eq!(fs::read_to_string(dir.join("README.md"))?, readme);
    let after = contract(&dir)?;
    assert_eq!(
        str_at(&after, &["ecosystems", "cargo", "projects"]),
        Some("members")
    );
    assert_eq!(
        str_at(&after, &["tasks", "fmt", "run"]),
        Some("cargo fmt --all --check"),
        "the owner's task is kept"
    );
    assert!(
        str_at(&after, &["tasks", "fmt", "script"]).is_none(),
        "nothing is added to the owner's task"
    );
    for task in ["clippy", "test", "deny"] {
        assert!(at(&after, &["tasks", task]).is_some(), "{task}");
    }
    assert!(at(&after, &["workflows", "check"]).is_some());
    let lock = fs::read_to_string(dir.join("codebase.lock"))?;
    assert!(lock.contains("version = \"1.1.0\""), "{lock}");
    assert!(
        lock.contains("\"rust:kinds\", \"rust:ecosystems\", \"rust:tasks\", \"rust:workflows\""),
        "{lock}"
    );
    let output = codebase(&dir, &["workspace"])?;
    assert!(
        out(&output).contains("crates/utils  kind=crate"),
        "{}",
        out(&output)
    );
    Ok(())
}

// ----- the tasks run (Unix: `sh` scripts) -----

/// Where the scripts of the layer look for cargo first, as the test's environment gives them.
#[cfg(unix)]
fn rustup_cargo() -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("CARGO_HOME") {
        dirs.push(PathBuf::from(home).join("bin"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".cargo/bin"));
    }
    dirs.into_iter().find(|dir| dir.join("cargo").is_file())
}

/// `codebase` with only `/usr/bin:/bin` and the directory of cargo on PATH, and the variables
/// that the scripts read.
#[cfg(unix)]
fn codebase_strict(
    dir: &Path,
    args: &[&str],
    cargo_dir: &Path,
    target: &Path,
    home: Option<&Path>,
) -> Result<Output, Box<dyn Error>> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codebase"));
    command
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "PATH",
            format!("/usr/bin:/bin:{}", cargo_dir.to_string_lossy()),
        )
        .env("CARGO_TARGET_DIR", target);
    match home {
        Some(home) => {
            command.env("HOME", home).env("CARGO_HOME", home);
        }
        None => {
            for name in ["HOME", "CARGO_HOME", "RUSTUP_HOME"] {
                if let Some(value) = std::env::var_os(name) {
                    command.env(name, value);
                }
            }
        }
    }
    Ok(command.output()?)
}

#[cfg(unix)]
#[test]
fn run_check_passes_then_names_the_fmt_of_the_crate_whose_formatting_broke() -> Test {
    let Some(cargo_dir) = rustup_cargo() else {
        eprintln!("skipped: no cargo in $CARGO_HOME/bin or ~/.cargo/bin");
        return Ok(());
    };
    let scratch = Scratch::new("rust-layer-run")?;
    let dir = demo(&scratch)?;
    let target = scratch.0.join("target");
    let output = codebase_strict(&dir, &["run", "check"], &cargo_dir, &target, None)?;
    let text = format!("{}\n{}", out(&output), err(&output));
    assert_eq!(code(&output), 0, "{text}");
    for task in ["fmt", "clippy", "test"] {
        for project in ["crates/core", "crates/utils"] {
            assert!(
                text.contains(&format!("ok          {project}#{task}")),
                "{text}"
            );
        }
    }

    let lib = dir.join("crates/core/src/lib.rs");
    let source = fs::read_to_string(&lib)?;
    fs::write(&lib, source + "pub fn  broken( ) {}\n")?;
    let output = codebase_strict(&dir, &["run", "check"], &cargo_dir, &target, None)?;
    let text = format!("{}\n{}", out(&output), err(&output));
    assert_eq!(code(&output), 1, "{text}");
    assert!(text.contains("failed      crates/core#fmt"), "{text}");
    assert!(!text.contains("failed      crates/utils#fmt"), "{text}");
    Ok(())
}

/// A home with no cargo and no cargo-deny in it.
#[cfg(unix)]
fn system_has(program: &str) -> bool {
    ["/usr/bin", "/bin", "/opt/homebrew/bin", "/usr/local/bin"]
        .iter()
        .any(|dir| Path::new(dir).join(program).is_file())
}

#[cfg(unix)]
#[test]
fn deny_skips_with_a_line_when_cargo_deny_is_not_installed() -> Test {
    if system_has("cargo-deny") {
        eprintln!("skipped: cargo-deny is installed in a system directory");
        return Ok(());
    }
    let scratch = Scratch::new("rust-layer-deny")?;
    let dir = demo(&scratch)?;
    let home = scratch.0.join("empty-home");
    fs::create_dir_all(&home)?;
    let output = codebase_strict(
        &dir,
        &["run", "deny"],
        Path::new("/nonexistent"),
        &scratch.0.join("target"),
        Some(&home),
    )?;
    let text = format!("{}\n{}", out(&output), err(&output));
    assert_eq!(code(&output), 0, "{text}");
    assert!(
        text.contains("deny skipped: cargo-deny is not installed"),
        "{text}"
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_task_says_where_it_looked_when_there_is_no_cargo() -> Test {
    if system_has("cargo") {
        eprintln!("skipped: cargo is installed in a system directory");
        return Ok(());
    }
    let scratch = Scratch::new("rust-layer-no-cargo")?;
    let dir = demo(&scratch)?;
    let home = scratch.0.join("empty-home");
    fs::create_dir_all(&home)?;
    let output = codebase_strict(
        &dir,
        &["run", "crates/core#fmt"],
        Path::new("/nonexistent"),
        &scratch.0.join("target"),
        Some(&home),
    )?;
    let text = format!("{}\n{}", out(&output), err(&output));
    assert_eq!(code(&output), 1, "{text}");
    assert!(text.contains("cargo not found"), "{text}");
    assert!(text.contains("exit 127"), "{text}");
    Ok(())
}

// ----- cargo-deny and a proprietary repository (NB-0080 of MIS-0044) -----

#[test]
fn cargo_deny_does_not_check_the_licence_of_the_workspace_own_crates() -> Test {
    let scratch = Scratch::new("rust-layer-proprietary")?;
    let answers = scratch.0.join("answers.toml");
    fs::write(&answers, "licence = \"Proprietary\"\n")?;
    let output = codebase(
        &scratch.0,
        &[
            "new",
            "demo",
            "--shape",
            "rust-workspace",
            "--policy",
            &policy(),
            "--answers",
            &answers.to_string_lossy(),
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let dir = scratch.0.join("demo");
    let deny: toml::Table = fs::read_to_string(dir.join("deny.toml"))?.parse()?;
    assert_eq!(
        at(&deny, &["licenses", "private", "ignore"]).and_then(toml::Value::as_bool),
        Some(true)
    );
    let allowed: Vec<&str> = at(&deny, &["licenses", "allow"])
        .and_then(toml::Value::as_array)
        .ok_or("licenses.allow")?
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert!(
        allowed.contains(&"Apache-2.0"),
        "the dependency allow-list stays: {allowed:?}"
    );
    real_cargo_deny_licenses(&scratch, &dir)
}

/// `cargo deny check licenses` on the generated repository with a crate, when cargo-deny is
/// installed beside rustup's cargo (no network: only the advisories would reach it).
#[cfg(unix)]
fn real_cargo_deny_licenses(scratch: &Scratch, dir: &Path) -> Test {
    let Some(cargo_dir) = rustup_cargo() else {
        eprintln!("skipped: no cargo in $CARGO_HOME/bin or ~/.cargo/bin");
        return Ok(());
    };
    if !cargo_dir.join("cargo-deny").is_file() {
        eprintln!("skipped: cargo-deny is not installed beside cargo");
        return Ok(());
    }
    git(dir, &["init", "-q"])?;
    git(dir, &["add", "-A"])?;
    let output = codebase(dir, &["add", "crate", "core"])?;
    assert_eq!(code(&output), 0, "add: {}", err(&output));
    let output = Command::new(cargo_dir.join("cargo"))
        .args(["deny", "check", "licenses"])
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", scratch.0.join("target"))
        .output()?;
    assert!(
        output.status.success(),
        "cargo deny check licenses: {}\n{}",
        out(&output),
        err(&output)
    );
    Ok(())
}

#[cfg(not(unix))]
fn real_cargo_deny_licenses(_scratch: &Scratch, _dir: &Path) -> Test {
    Ok(())
}
