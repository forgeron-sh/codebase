//! `cargo xtask shop [--check]`: generates `examples/shop` and `examples/shop-rust` (MIS-0008).
//!
//! The examples are what a developer does with the product, done by a script: `codebase new`
//! from the official layers, one `codebase add` per project, then what only the owner of a
//! shop writes (its contract, its documentation, the code of its projects), taken from
//! `xtask/shop/<example>/`. The result is committed, so that its diff shows what the layers
//! produce. `--check` generates again in a temporary directory and fails when the committed
//! tree differs, which also proves that generation is deterministic end to end.
//!
//! One thing is not what `codebase new` writes: it records a `path:` source relative to the
//! repository it makes (MIS-0045), and that repository is generated in a temporary directory,
//! so the path leads from there to this tree. The script rewrites it to the relative source the
//! committed example needs (`path:../../layers/base`), and the hash of `codebase.toml` that
//! `.codebase/answers.toml` records with it.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// The date the examples are generated for: a constant, so that the output never changes.
const TODAY: &str = "2026-11-23";

struct Example {
    name: &'static str,
    shape: &'static str,
    /// `--layer` arguments, given as the mission writes them (the shape already has them).
    layers: &'static [&'static str],
    /// `codebase add <kind> <name>`, in this order.
    adds: &'static [(&'static str, &'static str)],
}

const EXAMPLES: &[Example] = &[
    Example {
        name: "shop",
        shape: "polyglot-monorepo",
        layers: &["ts", "rust"],
        adds: &[
            ("app", "storefront"),
            ("app", "admin"),
            ("app", "api"),
            ("package", "catalog"),
            ("package", "ui"),
            ("crate", "pricing"),
        ],
    },
    Example {
        name: "shop-rust",
        shape: "rust-workspace",
        layers: &[],
        adds: &[
            ("crate", "catalog"),
            ("crate", "pricing"),
            ("crate", "checkout"),
        ],
    },
];

pub(crate) fn repo_root() -> Result<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "xtask has no parent directory".into())
}

/// The `codebase` binary, built from the current sources.
pub(crate) fn codebase_binary(root: &Path) -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("CODEBASE_BIN") {
        return Ok(PathBuf::from(path));
    }
    let status = Command::new("cargo")
        .args(["build", "--quiet", "--locked", "--package", "codebase"])
        .current_dir(root)
        .status()?;
    if !status.success() {
        return Err("cargo build --package codebase failed".into());
    }
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    let mut path = target.join("debug").join("codebase");
    if cfg!(windows) {
        path.set_extension("exe");
    }
    Ok(path)
}

fn run(binary: &Path, dir: &Path, args: &[&str]) -> Result<()> {
    let output = Command::new(binary)
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "codebase {} failed:\n{}\n{}",
        args.join(" "),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .into())
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The text of a file with LF line ends, whatever the checkout did to it.
fn read_lf(path: &Path) -> Result<String> {
    Ok(fs::read_to_string(path)?.replace("\r\n", "\n"))
}

/// Every file under `dir`, by `/` path. Directories that git owns are left out.
fn tree(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.file_name().is_some_and(|name| name == ".git") {
                continue;
            }
            if path.is_dir() {
                walk(base, &path, out)?;
            } else {
                let relative = path
                    .strip_prefix(base)?
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(relative, fs::read(&path)?);
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

fn copy_overlay(from: &Path, to: &Path) -> Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    for (path, bytes) in tree(from)? {
        let target = to.join(&path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = String::from_utf8(bytes)?.replace("\r\n", "\n");
        fs::write(target, text)?;
    }
    Ok(())
}

/// The `path:` sources `codebase new` wrote lead from the temporary directory to the layers of
/// this tree (`path:<from the scratch to the tree>/layers/base`): replaces them with the source
/// of the committed example, in the contract and in the lock, and keeps the hash of the
/// contract in the answers file true.
fn relative_sources(dir: &Path) -> Result<()> {
    let lock = fs::read_to_string(dir.join("codebase.lock"))?;
    let written = lock
        .lines()
        .find_map(|line| line.strip_prefix("source = \"path:"))
        .and_then(|path| path.find("layers/").and_then(|end| path.get(..end)))
        .ok_or("codebase.lock has no `path:` source of the layers")?;
    let written = format!("path:{written}layers/");
    let relative = "path:../../layers/";
    for file in ["codebase.toml", "codebase.lock"] {
        let path = dir.join(file);
        let text = fs::read_to_string(&path)?;
        fs::write(&path, text.replace(&written, relative))?;
    }
    let contract = fs::read(dir.join("codebase.toml"))?;
    let answers_path = dir.join(".codebase/answers.toml");
    let answers = fs::read_to_string(&answers_path)?;
    let mut lines: Vec<String> = Vec::new();
    for line in answers.lines() {
        if line.starts_with("\"codebase.toml\" = ") {
            lines.push(format!(
                "\"codebase.toml\" = \"sha256:{}\"",
                sha256(&contract)
            ));
        } else {
            lines.push(line.to_owned());
        }
    }
    fs::write(&answers_path, lines.join("\n") + "\n")?;
    Ok(())
}

/// Generates one example into `scratch/<name>`.
fn generate(example: &Example, root: &Path, binary: &Path, scratch: &Path) -> Result<PathBuf> {
    let inputs = root.join("xtask/shop").join(example.name);
    let policy = std::path::absolute(root)?
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_owned();
    let policy_source = format!("path:{policy}");
    let answers = scratch.join(format!("{}-answers.toml", example.name));
    fs::create_dir_all(scratch)?;
    fs::write(&answers, read_lf(&inputs.join("answers.toml"))?)?;
    let answers_text = answers.to_string_lossy().into_owned();

    let mut args: Vec<&str> = vec![
        "new",
        example.name,
        "--shape",
        example.shape,
        "--policy",
        &policy_source,
    ];
    for layer in example.layers {
        args.extend(["--layer", layer]);
    }
    args.extend(["--answers", &answers_text, "--today", TODAY]);
    run(binary, scratch, &args)?;

    let dir = scratch.join(example.name);
    for (kind, name) in example.adds {
        run(binary, &dir, &["add", kind, name])?;
    }
    relative_sources(&dir)?;

    let contract = dir.join("codebase.toml");
    let text = fs::read_to_string(&contract)?;
    fs::write(&contract, text + &read_lf(&inputs.join("contract.toml"))?)?;
    copy_overlay(&inputs.join("overlay"), &dir)?;
    Ok(dir)
}

/// What differs between two trees, as lines a person can read.
fn differences(
    fresh: &BTreeMap<String, Vec<u8>>,
    committed: &BTreeMap<String, Vec<u8>>,
) -> Vec<String> {
    let mut out = Vec::new();
    for (path, bytes) in fresh {
        match committed.get(path) {
            None => out.push(format!("missing from the committed tree: {path}")),
            Some(found) if found != bytes => out.push(format!("differs: {path}")),
            Some(_) => {}
        }
    }
    for path in committed.keys() {
        if !fresh.contains_key(path) {
            out.push(format!("not generated any more: {path}"));
        }
    }
    out
}

pub(crate) fn run_shop(args: &[String]) -> Result<()> {
    let check = match args {
        [] => false,
        [flag] if flag == "--check" => true,
        _ => return Err("usage: cargo xtask shop [--check]".into()),
    };
    let root = repo_root()?;
    let binary = codebase_binary(&root)?;
    let scratch = std::env::temp_dir().join(format!("codebase-shop-{}", std::process::id()));
    if scratch.exists() {
        fs::remove_dir_all(&scratch)?;
    }
    let result = (|| -> Result<()> {
        let mut failed = Vec::new();
        for example in EXAMPLES {
            let fresh = generate(example, &root, &binary, &scratch)?;
            let target = root.join("examples").join(example.name);
            if check {
                let committed = if target.is_dir() {
                    tree(&target)?
                } else {
                    BTreeMap::new()
                };
                let found = differences(&tree(&fresh)?, &committed);
                for line in &found {
                    eprintln!("examples/{}: {line}", example.name);
                }
                if !found.is_empty() {
                    failed.push(example.name);
                }
            } else {
                if target.exists() {
                    fs::remove_dir_all(&target)?;
                }
                for (path, bytes) in tree(&fresh)? {
                    let file = target.join(&path);
                    if let Some(parent) = file.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::write(file, bytes)?;
                }
                println!("generated examples/{}", example.name);
            }
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "the committed examples differ from a fresh generation: {}; run `cargo xtask shop` and commit",
                failed.join(", ")
            )
            .into())
        }
    })();
    fs::remove_dir_all(&scratch).ok();
    result
}
