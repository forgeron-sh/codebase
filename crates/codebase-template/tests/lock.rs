//! The lock, the answers file and the layer sources (design/04 sections 6 and 9, DEC-0015):
//! the formats are stable text that the update mission will read, so they are checked
//! byte for byte, and they round-trip.

use std::collections::BTreeMap;
use std::error::Error;

use codebase_model::MemorySource;
use codebase_template::{
    Answer, AnswersFile, Layer, LayerSource, Lock, LockedFile, LockedLayer, Ownership,
    ProjectRecord, codes, sha256_hex,
};

type Test = Result<(), Box<dyn Error>>;

#[test]
fn sha256_of_the_standard_vector() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

const LOCK: &str = r#"version = 1

[[layer]]
name = "base"
version = "1.0.0"
source = "gh:acme/policy//layers/base@v1"
tag = "v1"
commit = "5a9c0e"
tree = "b3f1"

[[layer]]
name = "ts"
version = "2.1.0"
source = "path:/work/layers/ts"
tree = "sha256:00ff"

[files."README.md"]
ownership = "seeded"
layers = ["base"]

[files."codebase.toml"]
ownership = "seeded"
layers = ["base", "ts"]
patches = ["ts:kinds.package"]
"#;

fn lock() -> Lock {
    Lock {
        layers: vec![
            LockedLayer {
                name: "base".to_owned(),
                version: "1.0.0".to_owned(),
                source: "gh:acme/policy//layers/base@v1".to_owned(),
                tag: Some("v1".to_owned()),
                commit: Some("5a9c0e".to_owned()),
                tree: "b3f1".to_owned(),
            },
            LockedLayer {
                name: "ts".to_owned(),
                version: "2.1.0".to_owned(),
                source: "path:/work/layers/ts".to_owned(),
                tag: None,
                commit: None,
                tree: "sha256:00ff".to_owned(),
            },
        ],
        files: BTreeMap::from([
            (
                "README.md".to_owned(),
                LockedFile {
                    ownership: Ownership::Seeded,
                    layers: vec!["base".to_owned()],
                    patches: vec![],
                },
            ),
            (
                "codebase.toml".to_owned(),
                LockedFile {
                    ownership: Ownership::Seeded,
                    layers: vec!["base".to_owned(), "ts".to_owned()],
                    patches: vec!["ts:kinds.package".to_owned()],
                },
            ),
        ]),
    }
}

#[test]
fn the_lock_is_written_as_specified_and_read_back() -> Test {
    assert_eq!(lock().to_toml(), LOCK);
    assert_eq!(Lock::parse(LOCK)?, lock());
    Ok(())
}

#[test]
fn a_lock_that_is_not_one_is_refused() {
    for text in [
        "version = 2\n",
        "not toml [",
        "version = 1\n[[layer]]\nname = \"x\"\n",
    ] {
        let error = Lock::parse(text).err();
        assert!(
            error.is_some_and(|e| e.diagnostic.code == codes::LOCK),
            "{text}"
        );
    }
    assert_eq!(codes::LOCK, "CBK-0411");
}

const ANSWERS: &str = r#"version = 1

[answers]
created = "2026-11-23"
licence = "Apache-2.0"
logo = ""
project_name = "demo"
with_ci = true
workers = 4

[files]
"README.md" = "sha256:aa"
"docs/ARCHITECTURE.md" = "sha256:bb"

[project."packages/core"]
kind = "package"
layer = "ts"

[project."packages/core".answers]
lang = "ts"

[project."packages/core".files]
"packages/core/README.md" = "sha256:cc"
"#;

fn answers_file() -> AnswersFile {
    AnswersFile {
        answers: BTreeMap::from([
            ("created".to_owned(), Answer::Str("2026-11-23".to_owned())),
            ("licence".to_owned(), Answer::Str("Apache-2.0".to_owned())),
            ("logo".to_owned(), Answer::None),
            ("project_name".to_owned(), Answer::Str("demo".to_owned())),
            ("with_ci".to_owned(), Answer::Bool(true)),
            ("workers".to_owned(), Answer::Int(4)),
        ]),
        files: BTreeMap::from([
            ("README.md".to_owned(), "sha256:aa".to_owned()),
            ("docs/ARCHITECTURE.md".to_owned(), "sha256:bb".to_owned()),
        ]),
        projects: BTreeMap::from([(
            "packages/core".to_owned(),
            ProjectRecord {
                kind: "package".to_owned(),
                layer: "ts".to_owned(),
                answers: BTreeMap::from([("lang".to_owned(), Answer::Str("ts".to_owned()))]),
                files: BTreeMap::from([(
                    "packages/core/README.md".to_owned(),
                    "sha256:cc".to_owned(),
                )]),
            },
        )]),
    }
}

#[test]
fn the_answers_file_is_written_as_specified_and_read_back() -> Test {
    assert_eq!(answers_file().to_toml(), ANSWERS);
    assert_eq!(AnswersFile::parse(ANSWERS)?, answers_file());
    Ok(())
}

#[test]
fn the_tree_hash_of_a_layer_follows_its_content_only() -> Test {
    let make = |files: &[(&str, &str)]| -> Result<Layer, Box<dyn Error>> {
        let mut source = MemorySource::new().with(
            "layer.toml",
            "name = \"a\"\nversion = \"1.0.0\"\nschema = 1\n",
        );
        for (path, content) in files {
            source.insert(format!("files/{path}"), *content);
        }
        Ok(Layer::load(&source)?)
    };
    let one = make(&[("a.txt", "a\n"), ("b.txt", "b\n")])?;
    let same = make(&[("b.txt", "b\n"), ("a.txt", "a\n")])?;
    let changed = make(&[("a.txt", "a\n"), ("b.txt", "B\n")])?;
    let renamed = make(&[("a.txt", "a\n"), ("c.txt", "b\n")])?;
    assert_eq!(one.tree_hash(), same.tree_hash());
    assert_ne!(one.tree_hash(), changed.tree_hash());
    assert_ne!(one.tree_hash(), renamed.tree_hash());
    assert!(one.tree_hash().starts_with("sha256:"));
    assert_eq!(one.tree_hash().len(), "sha256:".len() + 64);
    Ok(())
}

#[test]
fn layer_sources_are_parsed_and_written_back() -> Test {
    let cases = [
        "path:/work/layers/base",
        "path:relative/dir",
        "path:C:/work/layers/base",
        "gh:acme/policy//layers/base@v3.3.0",
        "gh:acme/policy@v1",
        "gh:acme/policy//layers/base",
        "git:https://example.com/policy.git//rust@v1",
        "git:https://example.com/policy.git@main",
        "git:/tmp/x/repo@v1",
        "git:/tmp/x/repo//layers/base@v1",
        "git:file:///tmp/x/repo@v1",
        "git:git@example.com:acme/policy.git//ts@v2",
    ];
    for case in cases {
        let source = LayerSource::parse(case)?;
        assert_eq!(source.to_string(), case);
    }
    let gh = LayerSource::parse("gh:acme/policy//layers/base@v3.3.0")?;
    assert_eq!(
        gh.url().as_deref(),
        Some("https://github.com/acme/policy.git")
    );
    assert_eq!(gh.subdir(), Some("layers/base"));
    assert_eq!(gh.reference(), Some("v3.3.0"));
    let git = LayerSource::parse("git:https://example.com/policy.git//rust@v1")?;
    assert_eq!(git.url().as_deref(), Some("https://example.com/policy.git"));
    assert_eq!(git.subdir(), Some("rust"));
    let ssh = LayerSource::parse("git:git@example.com:acme/policy.git//ts@v2")?;
    assert_eq!(
        ssh.url().as_deref(),
        Some("git@example.com:acme/policy.git")
    );
    assert_eq!(ssh.reference(), Some("v2"));
    let local = LayerSource::parse("path:/work/layers/base")?;
    assert_eq!(local.url(), None);
    assert_eq!(local.local_path(), Some("/work/layers/base"));
    for bad in [
        "ftp:x",
        "gh:noslash",
        "path:",
        "git:",
        "base",
        "gh:a/b//@v1",
    ] {
        let error = LayerSource::parse(bad).err();
        assert!(
            error.is_some_and(|e| e.diagnostic.code == codes::SOURCE),
            "{bad}"
        );
    }
    assert_eq!(codes::SOURCE, "CBK-0407");
    Ok(())
}

#[test]
fn a_policy_source_joins_the_path_of_a_layer() -> Test {
    for (policy, joined) in [
        ("path:/p", "path:/p/layers/base"),
        ("git:/r@v1", "git:/r//layers/base@v1"),
        ("gh:o/r@v1", "gh:o/r//layers/base@v1"),
        ("gh:o/r//policy@v1", "gh:o/r//policy/layers/base@v1"),
        ("git:https://h/p.git", "git:https://h/p.git//layers/base"),
    ] {
        assert_eq!(
            LayerSource::parse(policy)?.join("layers/base").to_string(),
            joined
        );
    }
    Ok(())
}
