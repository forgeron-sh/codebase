//! Milestone J2 acceptance check: the readers agree with the ecosystem tools.
//!
//! Run with `cargo nextest run -p codebase-ecosystems --test differential --run-ignored only`
//! (CI does). The tests are ignored by default because they start `cargo` and `npm`, which
//! the hermetic default run must not need. The tools are only oracles: the model itself
//! never calls them.
//!
//! - Cargo: the edges of this repository, and of the Cargo fixture, against
//!   `cargo metadata --no-deps`.
//! - npm: the edges of the npm fixture against an independent computation of the manifest
//!   graph, and, when `npm` is installed, against the links of the `package-lock.json`
//!   that `npm install --package-lock-only --offline` writes for a local-only workspace.
//!
//! "Zero disagreement" is asserted on sets of `(from, to, scope)` triples, both ways.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use codebase_ecosystems::build_workspace;
use codebase_model::contract::parse;
use codebase_model::{FileSource, MemorySource, Workspace};
use serde_json::Value;

type Test = Result<(), Box<dyn Error>>;
type Edges = BTreeSet<(String, String, String)>;

/// A member of a JSON object, `null` when it is missing.
fn at<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&Value::Null)
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every file under `root` as a `/`-separated path, without build output and fixtures.
fn load(root: &Path, skip: &[&str]) -> Result<MemorySource, Box<dyn Error>> {
    fn walk(
        root: &Path,
        dir: &Path,
        skip: &[&str],
        out: &mut MemorySource,
    ) -> Result<(), Box<dyn Error>> {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            let relative = path.strip_prefix(root)?;
            let parts: Vec<&str> = relative
                .components()
                .filter_map(|c| c.as_os_str().to_str())
                .collect();
            let name = parts.last().copied().unwrap_or("");
            let joined = parts.join("/");
            if [".git", "target", "node_modules"].contains(&name) || skip.contains(&joined.as_str())
            {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, skip, out)?;
            } else {
                out.insert(joined, fs::read(&path)?);
            }
        }
        Ok(())
    }
    let mut source = MemorySource::new();
    walk(root, root, skip, &mut source)?;
    Ok(source)
}

fn model(source: &MemorySource, contract: &str) -> Result<Workspace, Box<dyn Error>> {
    let parsed = parse(contract).map_err(|d| format!("{d:?}"))?;
    build_workspace(&parsed, Some(contract), source).map_err(|d| format!("{d:?}").into())
}

fn scratch(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!(
        "codebase-differential-{name}-{}",
        std::process::id()
    ));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn run(program: &str, args: &[&str], dir: &Path) -> Result<String, Box<dyn Error>> {
    let output = Command::new(program).args(args).current_dir(dir).output()?;
    if !output.status.success() {
        return Err(format!(
            "`{program} {}` failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn cargo_program() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned())
}

/// `(from, to, scope)` of the path dependencies between the workspace members of
/// `cargo metadata`, by package name.
fn cargo_oracle(dir: &Path) -> Result<(Edges, BTreeSet<String>), Box<dyn Error>> {
    let text = run(
        &cargo_program(),
        &[
            "metadata",
            "--no-deps",
            "--offline",
            "--format-version",
            "1",
        ],
        dir,
    )?;
    let metadata: Value = serde_json::from_str(&text)?;
    let packages = at(&metadata, "packages").as_array().ok_or("no packages")?;
    let members: BTreeSet<String> = packages
        .iter()
        .filter_map(|p| at(p, "name").as_str().map(str::to_owned))
        .collect();
    let mut edges = Edges::new();
    for package in packages {
        let from = at(package, "name").as_str().ok_or("no name")?;
        for dep in at(package, "dependencies")
            .as_array()
            .ok_or("no dependencies")?
        {
            let name = at(dep, "name").as_str().ok_or("no dependency name")?;
            if at(dep, "path").is_null() || !members.contains(name) || name == from {
                continue;
            }
            let scope = match at(dep, "kind").as_str() {
                None => "runtime",
                Some("dev") => "dev",
                Some("build") => "build",
                Some(other) => return Err(format!("unknown kind {other}").into()),
            };
            edges.insert((from.to_owned(), name.to_owned(), scope.to_owned()));
        }
    }
    Ok((edges, members))
}

/// The model's edges of one ecosystem as `(from, to, scope)`, with project ids replaced by
/// `name` of the alias with the given prefix.
fn model_edges(
    workspace: &Workspace,
    ecosystem: &str,
    names: bool,
) -> Result<Edges, Box<dyn Error>> {
    let value: Value = serde_json::from_str(&workspace.to_json())?;
    let mut name_of = BTreeMap::new();
    for project in at(&value, "projects").as_array().ok_or("no projects")? {
        let id = at(project, "id").as_str().ok_or("no id")?;
        let prefix = format!("{ecosystem}:");
        let alias = at(project, "aliases")
            .as_array()
            .ok_or("no aliases")?
            .iter()
            .filter_map(Value::as_str)
            .find_map(|a| a.strip_prefix(&prefix));
        name_of.insert(
            id.to_owned(),
            alias.map_or_else(|| id.to_owned(), str::to_owned),
        );
    }
    let mut edges = Edges::new();
    for edge in at(&value, "edges").as_array().ok_or("no edges")? {
        if at(edge, "ecosystem").as_str() != Some(ecosystem) {
            continue;
        }
        let from = at(edge, "from").as_str().ok_or("no from")?;
        let to = at(edge, "to").as_str().ok_or("no to")?;
        let scope = at(edge, "scope").as_str().ok_or("no scope")?;
        let (from, to) = if names {
            (
                name_of.get(from).cloned().ok_or("unknown project")?,
                name_of.get(to).cloned().ok_or("unknown project")?,
            )
        } else {
            (from.to_owned(), to.to_owned())
        };
        edges.insert((from, to, scope.to_owned()));
    }
    Ok(edges)
}

fn agree(left: &Edges, right: &Edges, what: &str) {
    let only_model: Vec<_> = left.difference(right).collect();
    let only_oracle: Vec<_> = right.difference(left).collect();
    assert!(
        only_model.is_empty() && only_oracle.is_empty(),
        "{what}: the model and the oracle disagree\nonly in the model: {only_model:#?}\nonly in the oracle: {only_oracle:#?}"
    );
}

// ---------------------------------------------------------------------------------------
// Cargo
// ---------------------------------------------------------------------------------------

const MEMBERS: &str = "schema = 1\n\n[ecosystems.cargo]\nprojects = \"members\"\n";

#[test]
#[ignore = "starts `cargo metadata`; run by CI with --run-ignored only"]
fn cargo_edges_of_this_repository_agree_with_cargo_metadata() -> Test {
    let root = repo_root();
    let source = load(&root, &["tests/fixtures"])?;
    let workspace = model(&source, MEMBERS)?;
    let (oracle, members) = cargo_oracle(&root)?;
    let mut ours = model_edges(&workspace, "cargo", true)?;
    ours.retain(|(from, _, _)| members.contains(from));
    assert!(
        oracle.len() >= 8,
        "too few edges to mean anything: {oracle:?}"
    );
    agree(&ours, &oracle, "this repository");
    Ok(())
}

#[test]
#[ignore = "starts `cargo metadata`; run by CI with --run-ignored only"]
fn cargo_edges_of_the_fixture_agree_with_cargo_metadata() -> Test {
    // The fixture exercises renames, `workspace = true`, target tables and `exclude`.
    let dir = scratch("cargo")?;
    copy_tree(
        &repo_root().join("tests/fixtures/model/cargo-workspace"),
        &dir,
    )?;
    let source = load(&dir, &[])?;
    for path in source.files()? {
        if path.ends_with("Cargo.toml")
            && String::from_utf8(source.read(&path)?)?.contains("[package]")
        {
            let src = dir.join(
                Path::new(&path)
                    .parent()
                    .unwrap_or(Path::new(""))
                    .join("src"),
            );
            fs::create_dir_all(&src)?;
            fs::write(src.join("lib.rs"), "")?;
        }
    }
    let workspace = model(&source, MEMBERS)?;
    let (oracle, members) = cargo_oracle(&dir)?;
    let mut ours = model_edges(&workspace, "cargo", true)?;
    ours.retain(|(from, _, _)| members.contains(from));
    assert_eq!(oracle.len(), 7, "{oracle:?}");
    agree(&ours, &oracle, "the Cargo fixture");
    fs::remove_dir_all(&dir)?;
    Ok(())
}

// ---------------------------------------------------------------------------------------
// npm
// ---------------------------------------------------------------------------------------

fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.split('.').map(|p| p.parse::<u64>().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

/// A deliberately naive satisfaction test, enough for the specs of the fixture: `*`,
/// exact versions, `^x.y.z` and `~x.y.z`.
fn naive_satisfies(spec: &str, version: &str) -> bool {
    let Some(have) = parse_version(version) else {
        return false;
    };
    if spec == "*" {
        return true;
    }
    if let Some(want) = spec.strip_prefix('^').and_then(parse_version) {
        return if want.0 > 0 {
            have.0 == want.0 && have >= want
        } else if want.1 > 0 {
            have.0 == 0 && have.1 == want.1 && have >= want
        } else {
            have == want
        };
    }
    if let Some(want) = spec.strip_prefix('~').and_then(parse_version) {
        return have.0 == want.0 && have.1 == want.1 && have >= want;
    }
    parse_version(spec) == Some(have)
}

/// The manifest graph computed straight from the `package.json` files: a dependency is an
/// edge when its name is a package of the repository and its spec points at it.
fn manifest_graph(source: &MemorySource) -> Result<Edges, Box<dyn Error>> {
    let mut packages: BTreeMap<String, (String, Value)> = BTreeMap::new();
    for path in source.files()? {
        if path == "package.json" || path.ends_with("/package.json") {
            let value: Value = serde_json::from_slice(&source.read(&path)?)?;
            let dir = path.rsplit_once('/').map_or(".", |(d, _)| d).to_owned();
            if let Some(name) = at(&value, "name").as_str() {
                packages.insert(name.to_owned(), (dir, value));
            }
        }
    }
    let by_dir: BTreeMap<&str, &str> = packages
        .iter()
        .map(|(n, (d, _))| (d.as_str(), n.as_str()))
        .collect();
    let mut edges = Edges::new();
    for (dir, value) in packages.values() {
        for (table, scope) in [
            ("dependencies", "runtime"),
            ("devDependencies", "dev"),
            ("peerDependencies", "runtime"),
            ("optionalDependencies", "runtime"),
        ] {
            let Some(deps) = at(value, table).as_object() else {
                continue;
            };
            for (name, spec) in deps {
                let spec = spec.as_str().ok_or("spec is not a string")?;
                let target = if spec.starts_with("workspace:") {
                    packages.get(name).map(|(d, _)| d.clone())
                } else if let Some(path) = spec.strip_prefix("file:") {
                    let mut parts: Vec<&str> = dir.split('/').filter(|p| *p != ".").collect();
                    for part in path.split('/') {
                        match part {
                            ".." => {
                                parts.pop();
                            }
                            "." | "" => {}
                            other => parts.push(other),
                        }
                    }
                    let target = parts.join("/");
                    by_dir.contains_key(target.as_str()).then_some(target)
                } else {
                    packages.get(name).and_then(|(d, v)| {
                        naive_satisfies(spec, at(v, "version").as_str().unwrap_or("0.0.0"))
                            .then(|| d.clone())
                    })
                };
                if let Some(target) = target
                    && target != *dir
                {
                    edges.insert((dir.clone(), target, scope.to_owned()));
                }
            }
        }
    }
    Ok(edges)
}

#[test]
#[ignore = "differential test; run by CI with --run-ignored only"]
fn npm_edges_agree_with_the_manifest_graph() -> Test {
    let dir = repo_root().join("tests/fixtures/model/npm-workspace");
    let source = load(&dir, &[])?;
    let contract = fs::read_to_string(dir.join("codebase.toml"))?;
    let workspace = model(&source, &contract)?;
    // The workspace root is a shell, not a project, and has no edges of its own.
    let oracle = manifest_graph(&source)?;
    assert_eq!(oracle.len(), 5, "{oracle:?}");
    agree(
        &model_edges(&workspace, "npm", false)?,
        &oracle,
        "the npm fixture",
    );
    Ok(())
}

/// The edges `npm` itself records: after `npm install --package-lock-only --offline` on a
/// workspace whose dependencies are all local, a dependency that is a link in the lockfile
/// is a dependency on a package of the workspace.
fn npm_lockfile_graph(dir: &Path) -> Result<Option<Edges>, Box<dyn Error>> {
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let args = [
        "install",
        "--package-lock-only",
        "--offline",
        "--ignore-scripts",
        "--no-audit",
        "--no-fund",
    ];
    match Command::new(npm).args(args).current_dir(dir).output() {
        Err(_) => return Ok(None),
        Ok(output) if !output.status.success() => {
            return Err(format!("npm failed: {}", String::from_utf8_lossy(&output.stderr)).into());
        }
        Ok(_) => {}
    }
    let lock: Value = serde_json::from_str(&fs::read_to_string(dir.join("package-lock.json"))?)?;
    let packages = at(&lock, "packages")
        .as_object()
        .ok_or("no packages in the lockfile")?;
    let mut edges = Edges::new();
    for (path, entry) in packages {
        if path.is_empty() || path.starts_with("node_modules/") {
            continue;
        }
        for (table, scope) in [
            ("dependencies", "runtime"),
            ("devDependencies", "dev"),
            ("peerDependencies", "runtime"),
            ("optionalDependencies", "runtime"),
        ] {
            for name in at(entry, table)
                .as_object()
                .into_iter()
                .flat_map(|o| o.keys())
            {
                let link = packages
                    .get(&format!("node_modules/{name}"))
                    .unwrap_or(&Value::Null);
                if at(link, "link").as_bool() == Some(true) {
                    let target = at(link, "resolved")
                        .as_str()
                        .ok_or("link without resolved")?;
                    edges.insert((path.clone(), target.to_owned(), scope.to_owned()));
                }
            }
        }
    }
    Ok(Some(edges))
}

#[test]
#[ignore = "starts `npm`; run by CI with --run-ignored only"]
fn npm_edges_agree_with_the_links_npm_writes_in_its_lockfile() -> Test {
    let fixture = repo_root().join("tests/fixtures/model/npm-compatible");
    let dir = scratch("npm")?;
    copy_tree(&fixture, &dir)?;
    let source = load(&fixture, &[])?;
    let contract = fs::read_to_string(fixture.join("codebase.toml"))?;
    let workspace = model(&source, &contract)?;
    let ours = model_edges(&workspace, "npm", false)?;
    assert_eq!(ours.len(), 4, "{ours:?}");
    agree(
        &ours,
        &manifest_graph(&source)?,
        "the npm-compatible fixture, manifest graph",
    );
    match npm_lockfile_graph(&dir)? {
        Some(oracle) => agree(&ours, &oracle, "the npm-compatible fixture, npm lockfile"),
        None => eprintln!("npm is not installed: only the manifest graph was compared"),
    }
    fs::remove_dir_all(&dir)?;
    Ok(())
}
