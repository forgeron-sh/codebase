//! Fixture repositories for the tests of the engines that run (MIS-0098): npm projects under
//! `packages/`, the layer `tests/fixtures/engines/fx-engines` (the capability `format` and a few
//! engines), and the layers a test writes itself.

#![allow(dead_code)]

use std::error::Error;
use std::fs;
use std::path::Path;

use super::{Scratch, Test, code, codebase, copy_dir, err, git, repo_root};

pub const TODAY: &str = "2027-01-10";

pub fn write(dir: &Path, path: &str, text: &str) -> Test {
    let file = dir.join(path);
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(file, text)?;
    Ok(())
}

/// A layer `name` with its files (`layer.toml` is added).
pub fn layer_files(name: &str, files: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut all = vec![(
        "layer.toml".to_owned(),
        format!("name = \"{name}\"\nversion = \"1.0.0\"\nschema = 1\n"),
    )];
    all.extend(
        files
            .iter()
            .map(|(p, t)| ((*p).to_owned(), (*t).to_owned())),
    );
    all
}

/// A git repository with the npm projects `packages/<name>` for each of `projects`, the layer
/// `fx-engines` and the layers of `extra`, all extended in that order; `contract` follows
/// `schema` and `extends`. `codebase.lock` is made by `codebase lock`, everything is committed.
pub fn repository(
    projects: &[&str],
    extra: &[(&str, Vec<(String, String)>)],
    contract: &str,
) -> Result<Scratch, Box<dyn Error>> {
    repository_with(projects, extra, contract, &[])
}

/// [`repository`], with more files of the repository (`(path, text)`).
pub fn repository_with(
    projects: &[&str],
    extra: &[(&str, Vec<(String, String)>)],
    contract: &str,
    files: &[(&str, &str)],
) -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new("engines")?;
    let dir = &scratch.0;
    write(
        dir,
        "package.json",
        "{ \"name\": \"engines\", \"private\": true, \"workspaces\": [\"packages/*\"] }\n",
    )?;
    for name in projects {
        write(
            dir,
            &format!("packages/{name}/package.json"),
            &format!("{{ \"name\": \"@engines/{name}\", \"version\": \"1.0.0\" }}\n"),
        )?;
        write(dir, &format!("packages/{name}/notes.txt"), "hello\n")?;
    }
    write(
        dir,
        "rust-toolchain.toml",
        "[toolchain]\nchannel = \"1.93.0\"\n",
    )?;
    for (path, text) in files {
        write(dir, path, text)?;
    }
    copy_dir(
        &repo_root().join("tests/fixtures/engines/fx-engines"),
        &dir.join("layers/fx-engines"),
    )?;
    let mut names = vec!["fx-engines".to_owned()];
    for (name, files) in extra {
        for (path, text) in files {
            write(dir, &format!("layers/{name}/{path}"), text)?;
        }
        names.push((*name).to_owned());
    }
    let list: Vec<String> = names
        .iter()
        .map(|n| format!("\"path:layers/{n}\""))
        .collect();
    write(
        dir,
        "codebase.toml",
        &format!(
            "schema = 1\nextends = [{}]\n\n[toolchain]\nrust = {{ from = \"rust-toolchain.toml\" }}\n\n{contract}",
            list.join(", ")
        ),
    )?;
    git(dir, &["init", "-q"])?;
    let locked = codebase(dir, &["lock"])?;
    assert_eq!(code(&locked), 0, "{}", err(&locked));
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", "fixture"])?;
    Ok(scratch)
}

/// Rewrites a file of the repository and commits it.
pub fn change(dir: &Path, path: &str, text: &str) -> Test {
    write(dir, path, text)?;
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", "change"])?;
    Ok(())
}

/// `lock` again after a change of a layer, then commit.
pub fn relock(dir: &Path) -> Test {
    let locked = codebase(dir, &["lock"])?;
    assert_eq!(code(&locked), 0, "{}", err(&locked));
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", "relock"])?;
    Ok(())
}

/// `codebase` in `dir` with its own store home (the cache of a test never reaches the user's).
pub fn codebase_in_home(
    dir: &Path,
    home: &Path,
    args: &[&str],
) -> Result<std::process::Output, Box<dyn Error>> {
    Ok(std::process::Command::new(env!("CARGO_BIN_EXE_codebase"))
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("CODEBASE_HOME", home)
        .stdin(std::process::Stdio::null())
        .output()?)
}
