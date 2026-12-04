//! Milestone J1 acceptance check (MIS-0057): `cargo xtask corpus --check-manifests` validates
//! every `tests/corpus/<name>/corpus.toml` (full commit ids, as many as `replay` says, a
//! permissive licence and the files that state it, an https clone URL, an overlay whose contract
//! passes `codebase check --contract`) and the corpus as a whole (at least 15 repositories, at
//! least 3 mixing TypeScript or JavaScript and Rust, at least 3 with several projects), and
//! `research/corpus-repositories.md` lists every repository with its URL, commit and licence.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn root() -> PathBuf {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).to_path_buf()
}

fn check(corpus: &Path) -> Result<(i32, String)> {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["corpus", "--check-manifests", "--corpus"])
        .arg(corpus)
        .output()?;
    Ok((
        output.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    ))
}

fn names() -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(root().join("tests/corpus"))? {
        let path = entry?.path();
        if path.join("corpus.toml").is_file() {
            names.push(entry_name(&path));
        }
    }
    names.sort();
    Ok(names)
}

fn entry_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[test]
fn every_committed_manifest_is_valid() -> Result<()> {
    let (code, text) = check(&root().join("tests/corpus"))?;
    assert_eq!(code, 0, "{text}");
    let names = names()?;
    assert!(names.len() >= 15, "{names:?}");
    for name in names {
        assert!(text.contains(&format!("{name}: ok")), "{name}: {text}");
    }
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// A scratch corpus holding a copy of the first committed repository, edited by `edit`.
fn edited(edit: impl Fn(&Path) -> Result<()>) -> Result<(i32, String)> {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir =
        std::env::temp_dir().join(format!("xtask-corpus-manifests-{}-{n}", std::process::id()));
    fs::remove_dir_all(&dir).ok();
    let name = names()?
        .into_iter()
        .next()
        .ok_or("tests/corpus has no repository")?;
    let entry = dir.join(&name);
    copy_tree(&root().join("tests/corpus").join(&name), &entry)?;
    edit(&entry)?;
    let result = check(&dir);
    fs::remove_dir_all(&dir).ok();
    result
}

fn replace_in(path: &Path, from: &str, to: &str) -> Result<()> {
    let text = fs::read_to_string(path)?;
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let line = lines
        .iter_mut()
        .find(|l| l.starts_with(from))
        .ok_or_else(|| format!("no line starting with {from} in {}", path.display()))?;
    *line = to.to_owned();
    fs::write(path, lines.join("\n") + "\n")?;
    Ok(())
}

#[test]
fn a_short_commit_id_is_refused() -> Result<()> {
    let (code, text) =
        edited(|e| replace_in(&e.join("corpus.toml"), "start =", "start = \"0123abc\""))?;
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("`start` is not a full commit id"), "{text}");
    Ok(())
}

#[test]
fn a_replay_count_that_is_not_the_list_is_refused() -> Result<()> {
    let (code, text) = edited(|e| replace_in(&e.join("corpus.toml"), "replay =", "replay = 99"))?;
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("`replay` is 99 but `commits` lists"),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_licence_that_is_not_permissive_is_refused() -> Result<()> {
    for licence in [
        "GPL-3.0-only",
        "AGPL-3.0-or-later",
        "LGPL-2.1-only",
        "MIT AND GPL-2.0-only",
        "",
    ] {
        let (code, text) = edited(|e| {
            replace_in(
                &e.join("corpus.toml"),
                "licence =",
                &format!("licence = {licence:?}"),
            )
        })?;
        assert_eq!(code, 1, "{licence}: {text}");
        assert!(text.contains("is not permissive"), "{licence}: {text}");
    }
    let (code, text) = edited(|e| {
        replace_in(
            &e.join("corpus.toml"),
            "licence_files =",
            "licence_files = []",
        )
    })?;
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("`licence_files` is empty"), "{text}");
    Ok(())
}

#[test]
fn a_url_that_is_not_https_is_refused() -> Result<()> {
    let (code, text) = edited(|e| {
        replace_in(
            &e.join("corpus.toml"),
            "url =",
            "url = \"git://example.invalid/x.git\"",
        )
    })?;
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("is not an https:// clone URL"), "{text}");
    Ok(())
}

#[test]
fn an_overlay_whose_contract_fails_is_refused() -> Result<()> {
    let (code, text) = edited(|e| {
        let path = e.join("overlay/codebase.toml");
        let mut contract = fs::read_to_string(&path)?;
        contract.push_str(
            "\n[tasks.broken]\nfor = \"kind:nothing\"\nrun = \"true\"\nscript = \"true\"\n",
        );
        fs::write(&path, contract)?;
        Ok(())
    })?;
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("fails `codebase check --contract`"), "{text}");
    Ok(())
}

#[test]
fn a_small_corpus_is_refused() -> Result<()> {
    let (code, text) = edited(|_| Ok(()))?;
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("at least 15 are needed"), "{text}");
    Ok(())
}

#[test]
fn the_research_document_lists_every_repository() -> Result<()> {
    let text = fs::read_to_string(root().join("research/corpus-repositories.md"))?;
    for name in names()? {
        let manifest =
            fs::read_to_string(root().join("tests/corpus").join(&name).join("corpus.toml"))?;
        let field = |key: &str| {
            manifest
                .lines()
                .find_map(|l| l.strip_prefix(&format!("{key} = \"")))
                .and_then(|rest| rest.strip_suffix('"'))
                .map(str::to_owned)
                .ok_or_else(|| format!("{name}: no {key}"))
        };
        for value in [field("url")?, field("start")?, field("licence")?] {
            assert!(
                text.contains(&value),
                "research/corpus-repositories.md does not name `{value}` of {name}"
            );
        }
    }
    Ok(())
}
