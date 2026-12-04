//! The lock, the answers file and the layer sources (design/04 sections 6 and 9, DEC-0015):
//! the formats are stable text that the update mission will read, so they are checked
//! byte for byte, and they round-trip.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use codebase_model::MemorySource;
use codebase_template::{
    Answer, AnswersFile, Layer, LayerSource, Lock, LockedFile, LockedLayer, Ownership,
    ProjectRecord, codes, sha256_hex,
};
use codebase_tools::{LockedPlatform, LockedTool};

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
        tools: vec![],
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
        kept: BTreeMap::new(),
    }
}

#[test]
fn the_answers_file_is_written_as_specified_and_read_back() -> Test {
    assert_eq!(answers_file().to_toml(), ANSWERS);
    assert_eq!(AnswersFile::parse(ANSWERS)?, answers_file());
    Ok(())
}

#[test]
fn the_tables_kept_as_the_owners_are_written_last_and_read_back() -> Test {
    let mut record = answers_file();
    record.kept = BTreeMap::from([
        (
            "codebase.toml".to_owned(),
            vec!["tasks.fmt".to_owned(), "workflows.check".to_owned()],
        ),
        ("package.json".to_owned(), Vec::new()),
    ]);
    let text = record.to_toml();
    assert_eq!(
        text,
        format!("{ANSWERS}\n[kept]\n\"codebase.toml\" = [\"tasks.fmt\", \"workflows.check\"]\n")
    );
    // A file with no table is not written, and not read back.
    record.kept.remove("package.json");
    assert_eq!(AnswersFile::parse(&text)?, record);
    let empty = format!("{ANSWERS}\n[kept]\n\"package.json\" = []\n");
    assert_eq!(AnswersFile::parse(&empty)?, answers_file());
    assert!(AnswersFile::parse(&format!("{ANSWERS}\n[kept]\n\"a\" = \"tasks\"\n")).is_err());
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

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A file of the repository, with LF line ends whatever the checkout did.
fn repository_file(path: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(root().join(path))?.replace("\r\n", "\n"))
}

fn platform(id: &str, url: &str, digit: char, verified: &[&str]) -> LockedPlatform {
    LockedPlatform::new(
        id,
        url,
        digit.to_string().repeat(64),
        verified.iter().map(|v| (*v).to_owned()).collect(),
    )
}

fn tools() -> Vec<LockedTool> {
    let fmt = |id: &str, digit: char| {
        platform(
            id,
            &format!("https://downloads.acme.example/fmt/v2.0.1/acme-fmt-{id}.tar.gz"),
            digit,
            &["checksums:pgp:acme-release-keys"],
        )
    };
    let scan = |id: &str, file: &str, digit: char, verified: &[&str]| {
        platform(
            id,
            &format!("https://downloads.acme.example/scan/v1.4.2/{file}"),
            digit,
            verified,
        )
    };
    let both = ["attestation:github:acme/acme-scan", "checksums:sha256sum"];
    vec![
        LockedTool::new(
            "acme-fmt",
            "2.0.1",
            format!("sha256:{}", "1".repeat(64)),
            vec![
                fmt("darwin-arm64", '2'),
                fmt("darwin-x64", '3'),
                fmt("linux-x64-gnu", '4'),
                fmt("linux-arm64-gnu", '5'),
            ],
        ),
        LockedTool::new(
            "acme-scan",
            "1.4.2",
            format!("sha256:{}", "6".repeat(64)),
            vec![
                scan(
                    "darwin-arm64",
                    "acme-scan_1.4.2_macos_aarch64.tar.gz",
                    '7',
                    &both,
                ),
                scan(
                    "darwin-x64",
                    "acme-scan_1.4.2_macos_x86_64.tar.gz",
                    '8',
                    &both,
                ),
                scan(
                    "linux-x64-gnu",
                    "acme-scan_1.4.2_linux_x86_64.tar.gz",
                    '9',
                    &["tofu"],
                ),
                scan(
                    "windows-x64",
                    "acme-scan_1.4.2_windows_x86_64.zip",
                    'a',
                    &["tofu"],
                ),
            ],
        ),
    ]
}

#[test]
fn a_lock_with_two_tools_on_four_platforms_reads_and_writes_back_byte_for_byte() -> Test {
    let text = repository_file("tests/expect/tools/lock-two-tools.toml")?;
    let lock = Lock::parse(&text)?;
    assert_eq!(lock.tools, tools());
    assert_eq!(lock.layers.len(), 1);
    assert_eq!(lock.files.len(), 1);
    assert_eq!(lock.to_toml(), text);
    // The same data built in code gives the same text.
    let built = Lock {
        tools: tools(),
        ..lock.clone()
    };
    assert_eq!(built.to_toml(), text);
    Ok(())
}

#[test]
fn the_tools_are_written_in_the_order_of_the_names_and_of_the_platform_list() -> Test {
    let text = repository_file("tests/expect/tools/lock-two-tools.toml")?;
    let mut lock = Lock::parse(&text)?;
    lock.tools.reverse();
    for tool in &mut lock.tools {
        tool.platforms.reverse();
    }
    assert_eq!(lock.to_toml(), text);
    Ok(())
}

#[test]
fn a_lock_with_no_tool_is_unchanged_byte_for_byte() -> Test {
    for path in [
        "codebase.lock",
        "examples/shop/codebase.lock",
        "examples/shop-rust/codebase.lock",
    ] {
        let text = repository_file(path)?;
        let lock = Lock::parse(&text)?;
        assert!(lock.tools.is_empty(), "{path}");
        assert_eq!(lock.to_toml(), text, "{path}");
    }
    assert_eq!(Lock::parse(LOCK)?.to_toml(), LOCK);
    Ok(())
}

/// The lines of the lock text that `Lock::parse` points at, for an invalid lock.
fn refused_at(text: &str) -> Result<(String, Option<u32>), Box<dyn Error>> {
    let error = Lock::parse(text).err().ok_or("the lock was accepted")?;
    Ok((
        error.diagnostic.code.to_owned(),
        error.diagnostic.location.map(|place| place.line),
    ))
}

#[test]
fn an_unknown_key_under_a_tool_or_a_platform_is_refused_at_its_line() -> Test {
    let text = repository_file("tests/expect/tools/lock-two-tools.toml")?;
    let line_of = |needle: &str| -> Result<u32, Box<dyn Error>> {
        let index = text
            .lines()
            .position(|line| line == needle)
            .ok_or("no such line")?;
        Ok(u32::try_from(index + 1)?)
    };
    // After the `version` line of the first tool.
    let tool_line = line_of("version = \"2.0.1\"")?;
    let broken = text.replacen(
        "version = \"2.0.1\"\n",
        "version = \"2.0.1\"\nchannel = \"stable\"\n",
        1,
    );
    assert_eq!(
        refused_at(&broken)?,
        (codes::LOCK.to_owned(), Some(tool_line + 1))
    );

    let platform_line =
        line_of("sha256 = \"2222222222222222222222222222222222222222222222222222222222222222\"")?;
    let broken = text.replacen(
        "verified = [\"checksums:pgp:acme-release-keys\"]\n",
        "verified = [\"checksums:pgp:acme-release-keys\"]\nsize = 12\n",
        1,
    );
    assert_eq!(
        refused_at(&broken)?,
        (codes::LOCK.to_owned(), Some(platform_line + 2))
    );
    Ok(())
}

#[test]
fn a_tool_with_a_missing_or_mistyped_key_is_refused() -> Test {
    let text = repository_file("tests/expect/tools/lock-two-tools.toml")?;
    let no_version = text.replacen("version = \"2.0.1\"\n", "", 1);
    assert_eq!(refused_at(&no_version)?.0, codes::LOCK);
    let wrong_type = text.replacen("version = \"2.0.1\"", "version = 2", 1);
    assert_eq!(refused_at(&wrong_type)?.0, codes::LOCK);
    let not_a_list = text.replacen("verified = [\"tofu\"]", "verified = \"tofu\"", 1);
    assert_eq!(refused_at(&not_a_list)?.0, codes::LOCK);
    Ok(())
}

#[test]
fn a_lock_that_cannot_be_checked_is_still_read() -> Test {
    // The values are not checked at reading: `codebase check` reports them, and `update`
    // carries the entries as they are.
    let text = repository_file("tests/expect/tools/lock-two-tools.toml")?
        .replacen(
            "https://downloads.acme.example/fmt",
            "http://downloads.acme.example/fmt",
            1,
        )
        .replacen("2.0.1\"\nmanifest", "latest\"\nmanifest", 1);
    let lock = Lock::parse(&text)?;
    assert_eq!(
        lock.tools.first().map(|tool| tool.version.as_str()),
        Some("latest")
    );
    Ok(())
}
