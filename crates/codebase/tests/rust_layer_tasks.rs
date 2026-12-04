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
    // MIS-0053: the four steps are strings with no order between them, and a gate (a table,
    // `targets = []`) needs all four. `clippy` and `test` no longer declare `outputs`.
    let steps = at(&table, &["workflows", "check", "steps"])
        .and_then(toml::Value::as_array)
        .ok_or("steps")?;
    let strings: Vec<&str> = steps.iter().filter_map(toml::Value::as_str).collect();
    assert_eq!(strings, ["codebase:check", "fmt", "clippy", "test"]);
    assert_eq!(steps.len(), 5, "{steps:?}");
    let gate = steps.last().and_then(toml::Value::as_table).ok_or("gate")?;
    assert_eq!(gate.get("id").and_then(toml::Value::as_str), Some("checks"));
    assert_eq!(
        gate.get("targets")
            .and_then(toml::Value::as_array)
            .map(Vec::len),
        Some(0)
    );
    let needs: Vec<&str> = gate
        .get("needs")
        .and_then(toml::Value::as_array)
        .ok_or("needs")?
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert_eq!(needs, ["codebase:check", "fmt", "clippy", "test"]);
    for task in ["clippy", "test"] {
        assert!(
            at(&table, &["tasks", task, "outputs"]).is_none(),
            "{task} declares no outputs"
        );
    }
    Ok(())
}

/// MIS-0053 J1: the plan of `check` holds the four steps and the gate that needs them, and
/// the tasks of `clippy` and `test` have no outputs (cargo's `target/` is not their result).
#[test]
fn plan_check_shows_the_four_steps_and_the_gate_and_no_outputs() -> Test {
    let scratch = Scratch::new("rust-layer-plan-graph")?;
    let dir = demo(&scratch)?;
    let output = codebase(&dir, &["plan", "check", "--format", "json"])?;
    assert_eq!(code(&output), 0, "{}\n{}", out(&output), err(&output));
    let json: Value = serde_json::from_str(&out(&output))?;
    let steps = json
        .get("steps")
        .and_then(Value::as_array)
        .ok_or("the plan has no steps")?;
    let ids: Vec<&str> = steps
        .iter()
        .filter_map(|step| step.get("id")?.as_str())
        .collect();
    assert_eq!(ids, ["codebase:check", "fmt", "clippy", "test", "checks"]);
    for step in steps.iter().take(4) {
        let needs = step.get("needs").and_then(Value::as_array).map(Vec::len);
        assert_eq!(needs, Some(0), "no order between the four: {step}");
        assert_eq!(step.get("gate").and_then(Value::as_bool), Some(false));
    }
    let gate = steps.last().ok_or("gate")?;
    assert_eq!(gate.get("gate").and_then(Value::as_bool), Some(true));
    let needs: Vec<&str> = gate
        .get("needs")
        .and_then(Value::as_array)
        .ok_or("needs")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(needs, ["codebase:check", "fmt", "clippy", "test"]);
    for task in json.get("tasks").and_then(Value::as_array).ok_or("tasks")? {
        let name = task.get("name").and_then(Value::as_str).unwrap_or("");
        if name == "clippy" || name == "test" {
            assert_eq!(
                task.get("outputs").and_then(Value::as_array).map(Vec::len),
                Some(0),
                "{task}"
            );
        }
    }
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

/// The version of the layer `rust` of the tree (`1.2.0` since MIS-0047).
fn tree_version() -> Result<String, Box<dyn Error>> {
    let layer: toml::Table =
        fs::read_to_string(repo_root().join("layers/rust/layer.toml"))?.parse()?;
    Ok(layer
        .get("version")
        .and_then(toml::Value::as_str)
        .ok_or("layers/rust/layer.toml has no version")?
        .to_owned())
}

/// A policy repository with `base`, `rust` and the shapes: `v1.0.0` has the files of rust
/// 1.0.0 (`tests/fixtures/update/rust-1.0.0/` over the layer of the tree, without its
/// `CHANGELOG.md`), `v<tree version>` the layers of the tree.
fn policy_repository(scratch: &Scratch) -> Result<PathBuf, Box<dyn Error>> {
    let repo = scratch.0.join("policy");
    fs::create_dir_all(&repo)?;
    git(&repo, &["init", "-q"])?;
    let tree = format!("v{}", tree_version()?);
    for version in ["v1.0.0", tree.as_str()] {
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

    let tree = tree_version()?;
    let output = codebase(
        &dir,
        &[
            "update",
            "--to",
            &format!("rust@v{tree}"),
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
    assert!(lock.contains(&format!("version = \"{tree}\"")), "{lock}");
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

// ----- a kept table is said and remembered (MIS-0047, acceptance checks 1 and 2) -----

/// An edit of a file of `layers/rust/files/` in a release: its name and the change.
type Edit<'a> = (&'a str, &'a dyn Fn(&str) -> String);

/// Tags `tag` in the policy repository: the layers of the tree, with the version of `rust` set
/// to `version` and `edit` applied to the text of `layers/rust/files/codebase.toml.j2`.
fn release(
    repo: &Path,
    tag: &str,
    version: &str,
    edit: &dyn Fn(&str) -> String,
) -> Result<(), Box<dyn Error>> {
    release_with(repo, tag, version, edit, &[])
}

/// [`release`], with more files of the layer edited (`also`).
fn release_with(
    repo: &Path,
    tag: &str,
    version: &str,
    edit: &dyn Fn(&str) -> String,
    also: &[Edit<'_>],
) -> Result<(), Box<dyn Error>> {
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
    let manifest = repo.join("layers/rust/layer.toml");
    let text = fs::read_to_string(&manifest)?;
    let line = format!("version = \"{}\"", tree_version()?);
    assert!(text.contains(&line), "{text}");
    fs::write(
        &manifest,
        text.replacen(&line, &format!("version = \"{version}\""), 1),
    )?;
    let template = repo.join("layers/rust/files/codebase.toml.j2");
    let text = fs::read_to_string(&template)?;
    fs::write(&template, edit(&text))?;
    for (file, edit) in also {
        let path = repo.join("layers/rust/files").join(file);
        let text = fs::read_to_string(&path)?;
        fs::write(&path, edit(&text))?;
    }
    stage_all(repo)?;
    git(repo, &["commit", "-q", "-m", &format!("release {tag}")])?;
    git(repo, &["tag", tag])?;
    Ok(())
}

/// The fmt script of the layer, changed the way a later release would change it.
fn changed_fmt(text: &str) -> String {
    let from = "exec \"$cargo\" fmt --check";
    assert!(text.contains(from), "the fmt script of the layer: {text}");
    text.replacen(from, "exec \"$cargo\" fmt --verbose --check", 1)
}

fn update_to(dir: &Path, tag: &str) -> Result<Output, Box<dyn Error>> {
    codebase(
        dir,
        &[
            "update",
            "--to",
            &format!("rust@{tag}"),
            "--defaults",
            "--today",
            TODAY,
        ],
    )
}

/// The tables `.codebase/answers.toml` records as the owner's, for `codebase.toml`.
fn recorded_kept(dir: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let answers: toml::Table = fs::read_to_string(dir.join(".codebase/answers.toml"))?.parse()?;
    Ok(at(&answers, &["kept", "codebase.toml"])
        .and_then(toml::Value::as_array)
        .map(|tables| {
            tables
                .iter()
                .filter_map(toml::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default())
}

/// The `kept` list of `update --status --json`, as `(path, key)`; an error when it is missing.
fn status_kept(dir: &Path) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let output = codebase(dir, &["update", "--status", "--json"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    let json: Value = serde_json::from_str(&out(&output))?;
    let kept = json
        .get("kept")
        .and_then(Value::as_array)
        .ok_or("update --status --json has no `kept` list")?;
    Ok(kept
        .iter()
        .filter_map(|entry| {
            Some((
                entry.get("path")?.as_str()?.to_owned(),
                entry.get("key")?.as_str()?.to_owned(),
            ))
        })
        .collect())
}

const KEPT_FMT: &str =
    "kept      tasks.fmt of codebase.toml: your table, the layer's was not applied";
const OWN_FMT: &str = "\n[tasks.fmt]\nfor = \"kind:crate\"\nrun = \"cargo fmt --all --check\"\n";

#[test]
fn a_kept_table_is_said_remembered_and_given_back_when_the_owner_deletes_it() -> Test {
    let scratch = Scratch::new("rust-layer-kept")?;
    let repo = policy_repository(&scratch)?;
    release(&repo, "v9.0.0", "9.0.0", &changed_fmt)?;
    release(&repo, "v9.1.0", "9.1.0", &changed_fmt)?;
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
    let own = fs::read_to_string(dir.join("codebase.toml"))? + OWN_FMT;
    fs::write(dir.join("codebase.toml"), &own)?;
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: our own fmt"])?;

    // The release that starts to patch `tasks`: the owner's table is kept, and the update
    // says so.
    let output = update_to(&dir, &format!("v{}", tree_version()?))?;
    let text = out(&output);
    assert_eq!(code(&output), 0, "update: {text}\n{}", err(&output));
    assert!(
        text.lines().any(|line| line == KEPT_FMT),
        "one line for the kept table: {text}"
    );
    assert_eq!(
        text.lines()
            .filter(|line| line.starts_with("kept      tasks."))
            .count(),
        1,
        "only fmt was the owner's: {text}"
    );
    assert_eq!(recorded_kept(&dir)?, ["tasks.fmt"]);
    // `update --status` lists it too, in text and in JSON, with no update pending.
    assert_eq!(
        status_kept(&dir)?,
        [("codebase.toml".to_owned(), "tasks.fmt".to_owned())]
    );
    let output = codebase(&dir, &["update", "--status"])?;
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert_eq!(
        out(&output),
        "No update in progress.\nkept      tasks.fmt of codebase.toml: your table, recorded in .codebase/answers.toml\n"
    );
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: update"])?;

    // A later release changes the layer's fmt: still the owner's, no conflict, said again.
    let output = update_to(&dir, "v9.0.0")?;
    let text = out(&output);
    assert_eq!(code(&output), 0, "update: {text}\n{}", err(&output));
    assert!(!text.contains("conflict "), "{text}");
    assert!(text.lines().any(|line| line == KEPT_FMT), "{text}");
    // That release changes only the kept table: the file did change upstream, so no line may
    // say it did not (F2 of the review).
    assert!(
        !text.contains("codebase.toml (yours, unchanged upstream)"),
        "{text}"
    );
    let after = contract(&dir)?;
    assert_eq!(
        str_at(&after, &["tasks", "fmt", "run"]),
        Some("cargo fmt --all --check")
    );
    assert!(str_at(&after, &["tasks", "fmt", "script"]).is_none());
    assert_eq!(recorded_kept(&dir)?, ["tasks.fmt"]);
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: update"])?;

    // The owner deletes their table: the next update gives the layer's back and forgets it,
    // although that release does not change `codebase.toml`.
    let text = fs::read_to_string(dir.join("codebase.toml"))?;
    assert!(text.contains(OWN_FMT), "{text}");
    fs::write(dir.join("codebase.toml"), text.replacen(OWN_FMT, "", 1))?;
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: the layer's fmt"])?;
    let output = update_to(&dir, "v9.1.0")?;
    let text = out(&output);
    assert_eq!(code(&output), 0, "update: {text}\n{}", err(&output));
    assert!(!text.contains("kept      tasks.fmt"), "{text}");
    let after = contract(&dir)?;
    assert!(str_at(&after, &["tasks", "fmt", "run"]).is_none());
    let script = str_at(&after, &["tasks", "fmt", "script"]).ok_or("the layer's fmt")?;
    assert!(script.contains("fmt --verbose --check"), "{script}");
    assert!(recorded_kept(&dir)?.is_empty());
    assert!(status_kept(&dir)?.is_empty());
    let output = codebase(&dir, &["update", "--status"])?;
    assert_eq!(out(&output), "No update in progress.\n");
    Ok(())
}

/// F5 of the review: while an update is pending, `update --status` does not say that the kept
/// tables are recorded already.
#[test]
fn a_pending_update_says_the_kept_tables_will_be_recorded() -> Test {
    let scratch = Scratch::new("rust-layer-kept-pending")?;
    let repo = policy_repository(&scratch)?;
    let toolchain = |text: &str| -> String {
        let from = "channel = \"";
        assert!(text.contains(from), "{text}");
        text.replacen(from, "channel = \"9.", 1)
    };
    release_with(
        &repo,
        "v9.0.0",
        "9.0.0",
        &changed_fmt,
        &[("rust-toolchain.toml", &toolchain)],
    )?;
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
    init_repository(&dir)?;
    let own = fs::read_to_string(dir.join("codebase.toml"))? + OWN_FMT;
    fs::write(dir.join("codebase.toml"), &own)?;
    stage_all(&dir)?;
    git(&dir, &["commit", "-q", "-m", "chore: our own fmt"])?;
    let output = update_to(&dir, &format!("v{}", tree_version()?))?;
    assert_eq!(
        code(&output),
        0,
        "update: {}\n{}",
        out(&output),
        err(&output)
    );
    // The owner pins another toolchain; the release changes the same line.
    let path = dir.join("rust-toolchain.toml");
    let text = fs::read_to_string(&path)?;
    fs::write(&path, text.replacen("channel = \"", "channel = \"8.", 1))?;
    stage_all(&dir)?;
    git(
        &dir,
        &["commit", "-q", "-m", "chore: update, our toolchain"],
    )?;

    let output = update_to(&dir, "v9.0.0")?;
    let text = out(&output);
    assert_eq!(code(&output), 1, "a conflict: {text}\n{}", err(&output));
    assert!(text.contains("conflict  rust-toolchain.toml"), "{text}");
    let output = codebase(&dir, &["update", "--status"])?;
    let status = out(&output);
    assert_eq!(code(&output), 0, "{}", err(&output));
    assert!(
        status.lines().any(|line| line
            == "kept      tasks.fmt of codebase.toml: your table, will be recorded in .codebase/answers.toml"),
        "{status}"
    );
    assert!(!status.contains("table, recorded in"), "{status}");
    assert_eq!(
        status_kept(&dir)?,
        [("codebase.toml".to_owned(), "tasks.fmt".to_owned())]
    );
    Ok(())
}

// ----- a fresh rust repository says what to do first (MIS-0047, acceptance check 3) -----

#[test]
fn new_rust_workspace_says_to_add_a_crate_before_run_check() -> Test {
    let scratch = Scratch::new("rust-layer-next")?;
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
    let text = out(&output);
    let next = text
        .lines()
        .rfind(|line| line.starts_with("Next: "))
        .ok_or("no Next: line")?;
    let add = next.find("codebase add crate <name>").ok_or(next)?;
    let run = next.find("codebase run check").ok_or(next)?;
    assert!(add < run, "{next}");
    let agents = fs::read_to_string(scratch.0.join("demo/AGENTS.md"))?;
    assert!(agents.contains("codebase add crate <name>"), "{agents}");

    // A shape whose layers declare no task for a kind keeps its line.
    let output = codebase(
        &scratch.0,
        &[
            "new",
            "plain",
            "--shape",
            "simple",
            "--policy",
            &policy(),
            "--defaults",
            "--today",
            TODAY,
        ],
    )?;
    assert_eq!(code(&output), 0, "new: {}", err(&output));
    let text = out(&output);
    assert!(!text.contains("codebase add"), "{text}");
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

/// The `steps` of a run JSON as `(id, state)`, and the tasks' `duration_ms` summed.
#[cfg(unix)]
type StepsAndWork = (Vec<(String, String)>, u64);

#[cfg(unix)]
fn steps_and_work(path: &Path) -> Result<StepsAndWork, Box<dyn Error>> {
    let json: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    let steps = json
        .get("steps")
        .and_then(Value::as_array)
        .ok_or("the run JSON has no steps")?
        .iter()
        .filter_map(|step| {
            Some((
                step.get("id")?.as_str()?.to_owned(),
                step.get("state")?.as_str()?.to_owned(),
            ))
        })
        .collect();
    let work = json
        .get("tasks")
        .and_then(Value::as_array)
        .ok_or("tasks")?
        .iter()
        .filter_map(|task| task.get("duration_ms")?.as_u64())
        .sum();
    Ok((steps, work))
}

/// MIS-0053 J1: `fmt`, `clippy` and `test` run together (no barrier between them) and the
/// gate `checks` is `success`; with a formatting error `fmt` fails, `clippy` and `test` still
/// end, and the gate is `failure`. The run JSON has no start times: the overlap is shown by
/// the sum of the durations of the tasks, which is more than the wall clock of the run only
/// when some tasks ran at the same time (a serial run cannot exceed its own wall clock).
#[cfg(unix)]
#[test]
fn run_check_runs_the_three_steps_together_behind_the_gate() -> Test {
    let Some(cargo_dir) = rustup_cargo() else {
        eprintln!("skipped: no cargo in $CARGO_HOME/bin or ~/.cargo/bin");
        return Ok(());
    };
    let scratch = Scratch::new("rust-layer-graph-run")?;
    let dir = demo(&scratch)?;
    let target = scratch.0.join("target");
    let json = scratch.0.join("run.json");
    let json_arg = json.to_string_lossy().into_owned();
    let started = std::time::Instant::now();
    let output = codebase_strict(
        &dir,
        &["run", "check", "--jobs", "4", "--json", &json_arg],
        &cargo_dir,
        &target,
        None,
    )?;
    let wall = u64::try_from(started.elapsed().as_millis())?;
    let text = format!("{}\n{}", out(&output), err(&output));
    assert_eq!(code(&output), 0, "{text}");
    let (steps, work) = steps_and_work(&json)?;
    let states: Vec<(&str, &str)> = steps
        .iter()
        .map(|(id, state)| (id.as_str(), state.as_str()))
        .collect();
    assert_eq!(
        states,
        [
            ("codebase:check", "success"),
            ("fmt", "success"),
            ("clippy", "success"),
            ("test", "success"),
            ("checks", "success"),
        ],
        "{text}"
    );
    assert!(
        work > wall,
        "the tasks ran one after the other: {work} ms of work in {wall} ms of wall clock"
    );

    let lib = dir.join("crates/core/src/lib.rs");
    let source = fs::read_to_string(&lib)?;
    fs::write(&lib, source + "pub fn  broken( ) {}\n")?;
    let output = codebase_strict(
        &dir,
        &[
            "run",
            "check",
            "--jobs",
            "4",
            "--continue",
            "--json",
            &json_arg,
        ],
        &cargo_dir,
        &target,
        None,
    )?;
    let text = format!("{}\n{}", out(&output), err(&output));
    assert_eq!(code(&output), 1, "{text}");
    let (steps, _) = steps_and_work(&json)?;
    let states: Vec<(&str, &str)> = steps
        .iter()
        .map(|(id, state)| (id.as_str(), state.as_str()))
        .collect();
    assert_eq!(
        states,
        [
            ("codebase:check", "success"),
            ("fmt", "failure"),
            ("clippy", "success"),
            ("test", "success"),
            ("checks", "failure"),
        ],
        "{text}"
    );
    Ok(())
}

/// MIS-0047, acceptance check 4: the package name is read the way cargo reads it, so a
/// single-quoted `name` and a `[lib] name` written before `[package]` both work.
#[cfg(unix)]
#[test]
fn run_check_reads_a_single_quoted_name_and_a_package_after_a_lib_name() -> Test {
    let Some(cargo_dir) = rustup_cargo() else {
        eprintln!("skipped: no cargo in $CARGO_HOME/bin or ~/.cargo/bin");
        return Ok(());
    };
    let scratch = Scratch::new("rust-layer-names")?;
    let dir = demo(&scratch)?;
    let utils = dir.join("crates/utils/Cargo.toml");
    let text = fs::read_to_string(&utils)?;
    assert!(text.contains("name = \"utils\""), "{text}");
    fs::write(
        &utils,
        text.replacen("name = \"utils\"", "name = 'utils'", 1),
    )?;
    let core = dir.join("crates/core/Cargo.toml");
    let text = fs::read_to_string(&core)?;
    fs::write(&core, format!("[lib]\nname = \"corelib\"\n\n{text}"))?;
    let output = codebase_strict(
        &dir,
        &["run", "check"],
        &cargo_dir,
        &scratch.0.join("target"),
        None,
    )?;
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
    Ok(())
}

// ----- the package-name lookup under every awk (MIS-0047: macOS runs BSD awk) -----

/// The lookup of the package name, from `manifest=$(` to its closing `fi`, in each script of
/// the layer that has one; all of them must be the same text.
#[cfg(unix)]
fn name_lookup() -> Result<String, Box<dyn Error>> {
    let template = fs::read_to_string(repo_root().join("layers/rust/files/codebase.toml.j2"))?;
    let mut found: Vec<String> = Vec::new();
    let mut rest = template.as_str();
    while let Some(start) = rest.find("manifest=$(") {
        let tail = rest.get(start..).ok_or("slice")?;
        let end = tail.find("\nfi\n").ok_or("no `fi` after the lookup")? + "\nfi\n".len();
        found.push(tail.get(..end).ok_or("slice")?.to_owned());
        rest = tail.get(end..).ok_or("slice")?;
    }
    assert_eq!(found.len(), 3, "fmt, clippy and test each read the name");
    let first = found.first().ok_or("no lookup")?.clone();
    assert!(
        found.iter().all(|one| one == &first),
        "the three lookups differ"
    );
    Ok(first)
}

/// The awk program of the lookup: the text between `awk '` and the next `'`.
#[cfg(unix)]
fn awk_program(lookup: &str) -> Result<String, Box<dyn Error>> {
    let start = lookup.find("awk '").ok_or("no awk in the lookup")? + "awk '".len();
    let body = lookup.get(start..).ok_or("slice")?;
    let end = body.find('\'').ok_or("unclosed awk program")?;
    Ok(body.get(..end).ok_or("slice")?.to_owned())
}

/// Every awk this machine has, as (label, program, leading arguments): the BSD awk of macOS
/// (`original-awk` on Debian and Ubuntu, `/usr/bin/awk` on macOS), mawk, busybox awk, and gawk
/// in POSIX mode.
#[cfg(unix)]
fn awks() -> Vec<(String, PathBuf, Vec<&'static str>)> {
    let dirs = ["/usr/bin", "/bin", "/usr/local/bin", "/opt/homebrew/bin"];
    let find = |name: &str| {
        dirs.iter()
            .map(|dir| Path::new(dir).join(name))
            .find(|path| path.is_file())
    };
    let mut out = Vec::new();
    for (label, name, args) in [
        ("original-awk (BSD awk)", "original-awk", vec![]),
        ("mawk", "mawk", vec![]),
        ("busybox awk", "busybox", vec!["awk"]),
        ("gawk --posix", "gawk", vec!["--posix"]),
        ("awk", "awk", vec![]),
    ] {
        if let Some(path) = find(name) {
            out.push((label.to_owned(), path, args));
        }
    }
    out
}

/// What `cargo metadata --no-deps --format-version 1` prints, cut down by hand: a package
/// whose dependency and target also have a `name`, a package with a `-` in its name, paths
/// with a space and with quotes, escaped as cargo escapes them.
#[cfg(unix)]
const METADATA: &str = concat!(
    r#"{"packages":[{"name":"lib-first","version":"0.1.0","id":"path+file:///w/crates/lib%20first#0.1.0","#,
    r#""license":null,"description":"{\"name\":\"fake\",\"version\":\"1\"}","source":null,"#,
    r#""dependencies":[{"name":"serde","source":"registry+https://github.com/rust-lang/crates.io-index","req":"=1.0.0","kind":null},"#,
    r#"{"name":"x-y","source":null,"req":"*","kind":null,"path":"/w/crates/it's \"q\""}],"#,
    r#""targets":[{"kind":["lib"],"crate_types":["lib"],"name":"aaa","src_path":"/w/crates/lib first/src/lib.rs"}],"#,
    r#""features":{},"manifest_path":"/w/crates/lib first/Cargo.toml","metadata":null},"#,
    r#"{"name":"x-y","version":"0.2.0","id":"path+file:///w/crates/it's%20%22q%22#x-y@0.2.0","dependencies":[],"#,
    r#""targets":[{"kind":["lib"],"crate_types":["lib"],"name":"x_y","src_path":"/w/crates/it's \"q\"/src/lib.rs"}],"#,
    r#""features":{},"manifest_path":"/w/crates/it's \"q\"/Cargo.toml","metadata":null}],"#,
    r#""workspace_members":[],"target_directory":"/w/target","version":1,"workspace_root":"/w"}"#,
);

#[cfg(unix)]
fn run_awk(
    awk: &(String, PathBuf, Vec<&'static str>),
    program: &str,
    manifest: &str,
    input: &str,
) -> Result<String, Box<dyn Error>> {
    use std::io::Write as _;
    let mut child = Command::new(&awk.1)
        .args(&awk.2)
        .arg(program)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("MANIFEST", manifest)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("stdin")?
        .write_all(format!("{input}\n").as_bytes())?;
    let output = child.wait_with_output()?;
    assert!(
        output.status.success(),
        "{}: {}",
        awk.0,
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?)
}

#[cfg(unix)]
#[test]
fn the_awk_program_of_the_lookup_finds_the_package_under_every_awk() -> Test {
    let program = awk_program(&name_lookup()?)?;
    let awks = awks();
    if awks.is_empty() {
        eprintln!("skipped: no awk found in /usr/bin, /bin, /usr/local/bin or /opt/homebrew/bin");
        return Ok(());
    }
    for awk in &awks {
        eprintln!("ran: {}", awk.0);
        for (manifest, expected) in [
            (
                r#"{"root":"/w/crates/lib first/Cargo.toml"}"#,
                "lib-first\n",
            ),
            (r#"{"root":"/w/crates/it's \"q\"/Cargo.toml"}"#, "x-y\n"),
            (r#"{"root":"/w/crates/missing/Cargo.toml"}"#, ""),
        ] {
            assert_eq!(
                run_awk(awk, &program, manifest, METADATA)?,
                expected,
                "{} with {manifest}",
                awk.0
            );
        }
    }
    Ok(())
}

/// The whole lookup, as the scripts run it under `sh`, with real cargo, with each awk first on
/// the PATH: a single-quoted name with a `-`, a `[lib] name` before `[package]` and
/// dependencies, a directory with a space and one with quotes.
#[cfg(unix)]
#[test]
fn the_lookup_reads_each_name_with_real_cargo_under_every_awk() -> Test {
    use std::os::unix::fs::PermissionsExt as _;
    let Some(cargo_dir) = rustup_cargo() else {
        eprintln!("skipped: no cargo in $CARGO_HOME/bin or ~/.cargo/bin");
        return Ok(());
    };
    let awks = awks();
    if awks.is_empty() {
        eprintln!("skipped: no awk found in /usr/bin, /bin, /usr/local/bin or /opt/homebrew/bin");
        return Ok(());
    }
    let lookup = name_lookup()?;
    let scratch = Scratch::new("rust-layer-awk")?;
    let root = scratch.0.join("w");
    let crates: [(&str, &str, String); 3] = [
        (
            "single",
            "x-y",
            "[package]\nname = 'x-y'\nversion = '0.1.0'\nedition = '2021'\n".to_owned(),
        ),
        (
            "lib first",
            "lib-first",
            concat!(
                "[lib]\nname = \"aaa\"\n\n[package]\nname = \"lib-first\"\nversion = \"0.1.0\"\n",
                "edition = \"2021\"\n\n[dependencies]\nserde = \"=1.0.0\"\n",
                "x-y = { path = \"../single\" }\n",
            )
            .to_owned(),
        ),
        (
            "it's \"q\"",
            "quoted",
            "[package]\nname = \"quoted\"\nversion = \"0.1.0\"\nedition = \"2021\"\n".to_owned(),
        ),
    ];
    fs::create_dir_all(&root)?;
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n",
    )?;
    for (dir, _, manifest) in &crates {
        let dir = root.join("crates").join(dir);
        fs::create_dir_all(dir.join("src"))?;
        fs::write(dir.join("Cargo.toml"), manifest)?;
        fs::write(dir.join("src/lib.rs"), "")?;
    }
    for awk in &awks {
        eprintln!("ran: {}", awk.0);
        let bin = scratch
            .0
            .join(format!("bin-{}", awk.1.to_string_lossy().replace('/', "_")));
        fs::create_dir_all(&bin)?;
        let mut wrapper = format!("#!/bin/sh\nexec '{}'", awk.1.to_string_lossy());
        for arg in &awk.2 {
            wrapper.push_str(&format!(" '{arg}'"));
        }
        wrapper.push_str(" \"$@\"\n");
        let path = bin.join("awk");
        fs::write(&path, wrapper)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
        for (dir, name, _) in &crates {
            let output = Command::new("/bin/sh")
                .arg("-c")
                .arg(format!("{lookup}printf '%s' \"$package\"\n"))
                .current_dir(root.join("crates").join(dir))
                .env_clear()
                .env("PATH", format!("{}:/usr/bin:/bin", bin.to_string_lossy()))
                .env("cargo", cargo_dir.join("cargo"))
                .env("CARGO_TARGET_DIR", scratch.0.join("target"))
                .envs(
                    ["HOME", "CARGO_HOME", "RUSTUP_HOME"]
                        .iter()
                        .filter_map(|key| Some((*key, std::env::var_os(key)?))),
                )
                .output()?;
            assert!(
                output.status.success(),
                "{} in {dir}: {}",
                awk.0,
                err(&output)
            );
            assert_eq!(out(&output), *name, "{} in {dir}", awk.0);
        }
    }
    Ok(())
}

/// F1 of the review: the `Next:` line of `codebase new` works when followed as printed, with
/// `<name>` replaced, in both shapes that hold the rust layer.
#[cfg(unix)]
#[test]
fn the_next_line_of_new_works_when_followed_as_printed() -> Test {
    let Some(cargo_dir) = rustup_cargo() else {
        eprintln!("skipped: no cargo in $CARGO_HOME/bin or ~/.cargo/bin");
        return Ok(());
    };
    let codebase_bin = PathBuf::from(env!("CARGO_BIN_EXE_codebase"));
    let bin_dir = codebase_bin.parent().ok_or("the binary has a directory")?;
    for shape in ["rust-workspace", "polyglot-monorepo"] {
        let scratch = Scratch::new(&format!("rust-layer-next-run-{shape}"))?;
        let output = codebase(
            &scratch.0,
            &[
                "new",
                "demo",
                "--shape",
                shape,
                "--policy",
                &policy(),
                "--defaults",
                "--today",
                TODAY,
            ],
        )?;
        assert_eq!(code(&output), 0, "new: {}", err(&output));
        let text = out(&output);
        let line = text
            .lines()
            .rfind(|line| line.starts_with("Next: "))
            .and_then(|line| line.strip_prefix("Next: "))
            .ok_or("no Next: line")?
            .replace("<name>", "utils");
        let output = Command::new("/bin/sh")
            .arg("-c")
            .arg(&line)
            .current_dir(&scratch.0)
            .env_clear()
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "PATH",
                format!(
                    "{}:/usr/bin:/bin:{}",
                    bin_dir.to_string_lossy(),
                    cargo_dir.to_string_lossy()
                ),
            )
            .env("CARGO_TARGET_DIR", scratch.0.join("target"))
            .envs(
                ["HOME", "CARGO_HOME", "RUSTUP_HOME"]
                    .iter()
                    .filter_map(|key| Some((*key, std::env::var_os(key)?))),
            )
            .output()?;
        let all = format!("{}\n{}", out(&output), err(&output));
        assert_eq!(code(&output), 0, "{shape}: `{line}`\n{all}");
        for task in ["fmt", "clippy", "test"] {
            assert!(
                all.contains(&format!("ok          crates/utils#{task}")),
                "{shape}: {all}"
            );
        }
    }
    Ok(())
}

/// F12 of the review: a `cargo locate-project` that prints nothing, or not a `{"root":"`
/// object, stops the lookup with a message instead of taking the first package listed.
#[cfg(unix)]
#[test]
fn the_lookup_refuses_what_is_not_a_locate_project_answer() -> Test {
    use std::os::unix::fs::PermissionsExt as _;
    let lookup = name_lookup()?;
    let scratch = Scratch::new("rust-layer-locate")?;
    let metadata = scratch.0.join("metadata.json");
    fs::write(&metadata, METADATA)?;
    for (case, answer) in [("empty", ""), ("not an object", "/w/crates/x-y/Cargo.toml")] {
        let cargo = scratch.0.join(format!("cargo-{}", case.replace(' ', "-")));
        fs::write(
            &cargo,
            format!(
                "#!/bin/sh\ncase \"$1\" in\n  locate-project) printf '%s' '{answer}' ;;\n  metadata) cat '{}' ;;\nesac\n",
                metadata.to_string_lossy()
            ),
        )?;
        fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755))?;
        let output = Command::new("/bin/sh")
            .arg("-c")
            .arg(format!("{lookup}printf '%s' \"$package\"\n"))
            .current_dir(&scratch.0)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("cargo", &cargo)
            .output()?;
        assert_eq!(code(&output), 1, "{case}: {}{}", out(&output), err(&output));
        assert!(out(&output).is_empty(), "{case}: {}", out(&output));
        assert!(
            err(&output).contains("cargo locate-project"),
            "{case}: {}",
            err(&output)
        );
    }
    Ok(())
}

// ----- a plain toolchain, as Homebrew installs it (MIS-0049) -----

/// The `bin` of the toolchain that `rustc` on the test's PATH belongs to, when it holds cargo,
/// rustc, cargo-fmt and cargo-clippy side by side (what Homebrew puts in /opt/homebrew/bin).
#[cfg(unix)]
fn plain_toolchain() -> Result<Option<PathBuf>, Box<dyn Error>> {
    let Some(cargo_dir) = rustup_cargo() else {
        eprintln!("skipped: no cargo in $CARGO_HOME/bin or ~/.cargo/bin");
        return Ok(None);
    };
    let output = Command::new(cargo_dir.join("rustc"))
        .args(["--print", "sysroot"])
        .output()?;
    if !output.status.success() {
        eprintln!("skipped: `rustc --print sysroot` failed: {}", err(&output));
        return Ok(None);
    }
    let bin = PathBuf::from(out(&output).trim()).join("bin");
    for tool in [
        "cargo",
        "rustc",
        "cargo-fmt",
        "rustfmt",
        "cargo-clippy",
        "clippy-driver",
    ] {
        if !bin.join(tool).is_file() {
            eprintln!(
                "skipped: the toolchain at {} has no {tool}",
                bin.to_string_lossy()
            );
            return Ok(None);
        }
    }
    Ok(Some(bin))
}

/// `codebase` with PATH `/usr/bin:/bin`, `HOME` and `CARGO_HOME` as given, and nothing else of
/// the test's environment: no rustup proxy anywhere.
#[cfg(unix)]
fn codebase_plain(
    dir: &Path,
    args: &[&str],
    home: &Path,
    cargo_home: &Path,
    target: &Path,
) -> Result<Output, Box<dyn Error>> {
    Ok(Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("CARGO_HOME", cargo_home)
        .env("CARGO_TARGET_DIR", target)
        .output()?)
}

/// MIS-0049: the toolchain is a plain directory (no rustup proxies), found either through
/// `$CARGO_HOME/bin` or through `~/.cargo/bin` (then with a `CARGO_HOME` that holds nothing, so
/// cargo cannot find its subcommands there either). `run check` passes, and a broken format
/// fails only that crate's `fmt`.
#[cfg(unix)]
#[test]
fn run_check_works_with_a_plain_toolchain_as_homebrew_installs_it() -> Test {
    let Some(toolchain) = plain_toolchain()? else {
        return Ok(());
    };
    for (variant, through_home) in [("cargo-home", false), ("home", true)] {
        let scratch = Scratch::new(&format!("rust-layer-plain-{variant}"))?;
        let dir = demo(&scratch)?;
        let home = scratch.0.join("home");
        let cargo_home = scratch.0.join("cargo-home");
        fs::create_dir_all(&home)?;
        fs::create_dir_all(&cargo_home)?;
        let link = if through_home {
            fs::create_dir_all(home.join(".cargo"))?;
            home.join(".cargo/bin")
        } else {
            cargo_home.join("bin")
        };
        std::os::unix::fs::symlink(&toolchain, &link)?;
        let target = scratch.0.join("target");
        let output = codebase_plain(&dir, &["run", "check"], &home, &cargo_home, &target)?;
        let text = format!("{}\n{}", out(&output), err(&output));
        assert_eq!(code(&output), 0, "{variant}: {text}");
        for task in ["fmt", "clippy", "test"] {
            for project in ["crates/core", "crates/utils"] {
                assert!(
                    text.contains(&format!("ok          {project}#{task}")),
                    "{variant}: {text}"
                );
            }
        }

        let lib = dir.join("crates/core/src/lib.rs");
        let source = fs::read_to_string(&lib)?;
        fs::write(&lib, source + "pub fn  broken( ) {}\n")?;
        let output = codebase_plain(&dir, &["run", "check"], &home, &cargo_home, &target)?;
        let text = format!("{}\n{}", out(&output), err(&output));
        assert_eq!(code(&output), 1, "{variant}: {text}");
        assert!(
            text.contains("failed      crates/core#fmt"),
            "{variant}: {text}"
        );
        assert!(
            !text.contains("failed      crates/utils#fmt"),
            "{variant}: {text}"
        );
        for task in ["clippy", "test"] {
            assert!(
                !text.contains(&format!("failed      crates/utils#{task}")),
                "{variant}: {text}"
            );
        }
    }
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
