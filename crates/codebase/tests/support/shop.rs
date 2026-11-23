//! Shared by the checks of the shop (MIS-0008): a copy of a committed example in a temporary
//! directory, and the small patches the violation cases are made of.
//!
//! A committed example extends the layers with `path:../../layers/...`, so the copy keeps that
//! shape: `<scratch>/examples/<name>` next to `<scratch>/layers`. The committed tree itself is
//! never written to.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use super::{Scratch, Test, git, repo_root};

pub fn copy_tree(from: &Path, to: &Path) -> Test {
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

/// A temporary copy of `examples/<name>` with the layers beside it, as a git repository with
/// one commit (what a developer has before a change).
pub struct Copy {
    pub scratch: Scratch,
    pub dir: PathBuf,
}

pub fn copy_example(name: &str, tag: &str) -> Result<Copy, Box<dyn std::error::Error>> {
    let scratch = Scratch::new(tag)?;
    copy_tree(&repo_root().join("layers"), &scratch.0.join("layers"))?;
    let dir = scratch.0.join("examples").join(name);
    copy_tree(&repo_root().join("examples").join(name), &dir)?;
    git(&dir, &["init", "-q"])?;
    git(&dir, &["add", "-f", "-A"])?;
    git(
        &dir,
        &["commit", "-q", "-m", "chore: the example as committed"],
    )?;
    Ok(Copy { scratch, dir })
}

fn lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn text_of<'a>(op: &'a toml::Table, key: &str) -> Result<&'a str, Box<dyn std::error::Error>> {
    op.get(key)
        .and_then(toml::Value::as_str)
        .ok_or_else(|| format!("the op {op:?} has no `{key}`").into())
}

/// Applies the ops of a case (`replace`, `write`, `append`, `delete`, `restore`) to `dir`.
/// `restore` copies the file back from the committed example `pristine`.
pub fn apply(dir: &Path, pristine: &Path, ops: &[toml::Value]) -> Test {
    for value in ops {
        let op = value.as_table().ok_or("an op is a table")?;
        let path = text_of(op, "path")?;
        let target = dir.join(path);
        match text_of(op, "op")? {
            "replace" => {
                let text = lf(&fs::read_to_string(&target)?);
                let from = lf(text_of(op, "from")?);
                let to = lf(text_of(op, "to")?);
                let count = text.matches(&from).count();
                if count != 1 {
                    return Err(
                        format!("`{path}` has {count} occurrences of {from:?}, not 1").into(),
                    );
                }
                fs::write(&target, text.replacen(&from, &to, 1))?;
            }
            "write" => {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&target, lf(text_of(op, "text")?))?;
            }
            "append" => {
                let text = lf(&fs::read_to_string(&target)?);
                fs::write(&target, text + &lf(text_of(op, "text")?))?;
            }
            "delete" => fs::remove_file(&target)?,
            "restore" => {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(pristine.join(path), &target)?;
            }
            other => return Err(format!("unknown op `{other}`").into()),
        }
    }
    Ok(())
}

/// A case: `case.toml` of a directory of `tests/fixtures/shop-violations/` or
/// `tests/fixtures/shop-delegates/`.
pub struct Case {
    pub name: String,
    pub table: toml::Table,
}

impl Case {
    pub fn load(group: &str, name: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let path = repo_root()
            .join("tests/fixtures")
            .join(group)
            .join(name)
            .join("case.toml");
        let table: toml::Table = fs::read_to_string(&path)?.parse()?;
        Ok(Self {
            name: name.to_owned(),
            table,
        })
    }

    pub fn ops(&self, key: &str) -> Vec<toml::Value> {
        self.table
            .get(key)
            .and_then(toml::Value::as_array)
            .cloned()
            .unwrap_or_default()
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.table.get(key).and_then(toml::Value::as_str)
    }

    pub fn exit(&self) -> i64 {
        self.table
            .get("exit")
            .and_then(toml::Value::as_integer)
            .unwrap_or(1)
    }
}

/// The names of the directories of a group of cases, sorted.
pub fn case_names(group: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(repo_root().join("tests/fixtures").join(group))? {
        let entry = entry?;
        if entry.path().is_dir() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// What a case is expected to report: `tests/expect/shop/<file>.json`, with LF line ends.
pub fn expected(file: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(lf(&fs::read_to_string(
        repo_root()
            .join("tests/expect/shop")
            .join(format!("{file}.json")),
    )?))
}
