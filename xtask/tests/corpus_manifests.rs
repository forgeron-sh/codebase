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

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn check(corpus: &Path) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["corpus", "--check-manifests", "--corpus"])
        .arg(corpus)
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

fn names() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root().join("tests/corpus"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("corpus.toml").is_file())
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn every_committed_manifest_is_valid() {
    let (code, text) = check(&root().join("tests/corpus"));
    assert_eq!(code, 0, "{text}");
    assert!(names().len() >= 15, "{:?}", names());
    for name in names() {
        assert!(text.contains(&format!("{name}: ok")), "{name}: {text}");
    }
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// A scratch corpus holding a copy of the first committed repository, edited by `edit`.
fn edited(edit: impl Fn(&Path)) -> (i32, String) {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "xtask-corpus-manifests-{}-{n}",
        std::process::id()
    ));
    fs::remove_dir_all(&dir).ok();
    let name = names().into_iter().next().unwrap();
    let entry = dir.join(&name);
    copy_tree(&root().join("tests/corpus").join(&name), &entry);
    edit(&entry);
    let result = check(&dir);
    fs::remove_dir_all(&dir).ok();
    result
}

fn replace_in(path: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(path).unwrap();
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let line = lines
        .iter_mut()
        .find(|l| l.starts_with(from))
        .unwrap_or_else(|| panic!("no line starting with {from} in {}", path.display()));
    *line = to.to_owned();
    fs::write(path, lines.join("\n") + "\n").unwrap();
}

#[test]
fn a_short_commit_id_is_refused() {
    let (code, text) = edited(|e| replace_in(&e.join("corpus.toml"), "start =", "start = \"0123abc\""));
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("`start` is not a full commit id"), "{text}");
}

#[test]
fn a_replay_count_that_is_not_the_list_is_refused() {
    let (code, text) = edited(|e| replace_in(&e.join("corpus.toml"), "replay =", "replay = 99"));
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("`replay` is 99 but `commits` lists"), "{text}");
}

#[test]
fn a_licence_that_is_not_permissive_is_refused() {
    for licence in ["GPL-3.0-only", "AGPL-3.0-or-later", "LGPL-2.1-only", "MIT AND GPL-2.0-only", ""] {
        let (code, text) = edited(|e| {
            replace_in(&e.join("corpus.toml"), "licence =", &format!("licence = {licence:?}"))
        });
        assert_eq!(code, 1, "{licence}: {text}");
        assert!(text.contains("is not permissive"), "{licence}: {text}");
    }
    let (code, text) = edited(|e| replace_in(&e.join("corpus.toml"), "licence_files =", "licence_files = []"));
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("`licence_files` is empty"), "{text}");
}

#[test]
fn a_url_that_is_not_https_is_refused() {
    let (code, text) = edited(|e| {
        replace_in(&e.join("corpus.toml"), "url =", "url = \"git://example.invalid/x.git\"")
    });
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("is not an https:// clone URL"), "{text}");
}

#[test]
fn an_overlay_whose_contract_fails_is_refused() {
    let (code, text) = edited(|e| {
        let path = e.join("overlay/codebase.toml");
        let mut contract = fs::read_to_string(&path).unwrap();
        contract.push_str("\n[tasks.broken]\nfor = \"kind:nothing\"\nrun = \"true\"\nscript = \"true\"\n");
        fs::write(&path, contract).unwrap();
    });
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("fails `codebase check --contract`"), "{text}");
}

#[test]
fn a_small_corpus_is_refused() {
    let (code, text) = edited(|_| {});
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("at least 15 are needed"), "{text}");
}

#[test]
fn the_research_document_lists_every_repository() {
    let text = fs::read_to_string(root().join("research/corpus-repositories.md")).unwrap();
    for name in names() {
        let manifest = fs::read_to_string(root().join("tests/corpus").join(&name).join("corpus.toml")).unwrap();
        let field = |key: &str| {
            manifest
                .lines()
                .find_map(|l| l.strip_prefix(&format!("{key} = \"")))
                .and_then(|rest| rest.strip_suffix('"'))
                .unwrap_or_else(|| panic!("{name}: no {key}"))
                .to_owned()
        };
        for value in [field("url"), field("start"), field("licence")] {
            assert!(
                text.contains(&value),
                "research/corpus-repositories.md does not name `{value}` of {name}"
            );
        }
    }
}
