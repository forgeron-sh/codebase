//! Milestone J1 acceptance check (MIS-0029), extended to Bun by J2 of MIS-0032: the manifests
//! of `registry/tools/` parse, and the Node.js manifest gives, at 24.22.3, and the Bun manifest,
//! at 1.4.5, the URL, the archive and the `bin_path` that the tables
//! `tests/expect/registry/node-24.22.3.txt` and `bun-1.4.5.txt` say for each platform. Those
//! tables are written by hand from the evidence of `registry/tools/README.md`, never generated
//! from the code. The checksum files are copies of the real `SHASUMS256.txt` of each version
//! (`tests/fixtures/registry/`): the reader of `codebase-fetch` finds in each, once, the line of
//! each artifact. No network.

mod support;

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use codebase_fetch::{Limits, Response, Transport, TransportError, UrlPolicy, create_entry};
use codebase_tools::{ChecksumFormat, Manifest, Platform, Versions};
use support::toolcli::ToolRepo;
use support::{Test, code, err, repo_root};

const VERSION: &str = "24.22.3";
const SUMS_URL: &str = "https://nodejs.org/dist/v24.22.3/SHASUMS256.txt";
const NODE_TABLE: &str = "node-24.22.3.txt";
const NODE_SUMS: &str = "node-v24.22.3-SHASUMS256.txt";

const OXFMT_VERSION: &str = "0.82.0";
const OXFMT_TABLE: &str = "oxfmt-0.82.0.txt";
const PRETTIER_VERSION: &str = "3.10.2";
const PRETTIER_TABLE: &str = "prettier-3.10.2.txt";

const BUN_VERSION: &str = "1.4.5";
const BUN_SUMS_URL: &str =
    "https://github.com/oven-sh/bun/releases/download/bun-v1.4.5/SHASUMS256.txt";
const BUN_TABLE: &str = "bun-1.4.5.txt";
const BUN_SUMS: &str = "bun-v1.4.5-SHASUMS256.txt";

/// A row of the hand-written table: `None` for a platform the manifest must not list.
#[derive(Debug)]
struct Row {
    archive: String,
    url: String,
    bin_path: String,
    sha256: String,
}

/// The hand-written table `tests/expect/registry/<name>`.
fn table(name: &str) -> Result<BTreeMap<Platform, Option<Row>>, Box<dyn Error>> {
    let text = fs::read_to_string(repo_root().join("tests/expect/registry").join(name))?;
    let mut rows = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        let row = match fields.as_slice() {
            [platform, "none"] => (*platform, None),
            [platform, archive, url, bin_path, sha256] => (
                *platform,
                Some(Row {
                    archive: (*archive).to_owned(),
                    url: (*url).to_owned(),
                    bin_path: (*bin_path).to_owned(),
                    sha256: (*sha256).to_owned(),
                }),
            ),
            _ => return Err(format!("a line of the table is not understood: {line}").into()),
        };
        let platform =
            Platform::from_id(row.0).ok_or_else(|| format!("not a platform: {}", row.0))?;
        if rows.insert(platform, row.1).is_some() {
            return Err(format!("{} is twice in the table", row.0).into());
        }
    }
    Ok(rows)
}

fn manifest_files() -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(repo_root().join("registry/tools"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "toml") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// The manifest `registry/tools/<tool>.toml`.
fn manifest(tool: &str) -> Result<Manifest, Box<dyn Error>> {
    let shown = format!("registry/tools/{tool}.toml");
    let text = fs::read_to_string(repo_root().join(&shown))?;
    codebase_tools::parse(&shown, &text)
        .map_err(|diagnostics| format!("{shown} does not parse: {diagnostics:?}").into())
}

fn node() -> Result<Manifest, Box<dyn Error>> {
    manifest("node")
}

fn bun() -> Result<Manifest, Box<dyn Error>> {
    manifest("bun")
}

/// The fixture copy of a real `SHASUMS256.txt`: `tests/fixtures/registry/<name>`.
fn sums(name: &str) -> Result<String, Box<dyn Error>> {
    Ok(fs::read_to_string(
        repo_root().join("tests/fixtures/registry").join(name),
    )?)
}

fn file_name(url: &str) -> &str {
    url.rsplit('/').next().unwrap_or(url)
}

#[test]
fn every_manifest_of_the_registry_parses() -> Test {
    let files = manifest_files()?;
    for tool in ["node.toml", "bun.toml", "oxfmt.toml", "prettier.toml"] {
        assert!(files.iter().any(|file| file.ends_with(tool)), "{files:?}");
    }
    for file in &files {
        let text = fs::read_to_string(file)?;
        let shown = file.display().to_string();
        let parsed = codebase_tools::parse(&shown, &text);
        assert!(parsed.is_ok(), "{shown}: {parsed:?}");
        if let Ok(manifest) = parsed {
            assert_eq!(
                Some(manifest.name.as_str()),
                file.file_stem().and_then(|stem| stem.to_str()),
                "{shown}: the file is named after the tool"
            );
        }
    }
    Ok(())
}

#[test]
fn node_gives_the_hand_written_url_archive_and_bin_path_of_each_platform() -> Test {
    let manifest = node()?;
    gives_the_table(&manifest, VERSION, &table(NODE_TABLE)?)?;
    // Neither tar.xz, 7z, msi nor pkg: the archives `codebase setup` extracts.
    for artifact in &manifest.artifact {
        assert!(
            matches!(artifact.archive.id(), "tar.gz" | "zip"),
            "{artifact:?}"
        );
    }
    Ok(())
}

/// MIS-0032 J2: the eight concrete platforms, each a zip.
#[test]
fn bun_gives_the_hand_written_url_archive_and_bin_path_of_each_platform() -> Test {
    let manifest = bun()?;
    let table = table(BUN_TABLE)?;
    assert!(
        table.values().all(Option::is_some),
        "Bun publishes a zip for every concrete platform"
    );
    gives_the_table(&manifest, BUN_VERSION, &table)?;
    for artifact in &manifest.artifact {
        assert_eq!(artifact.archive.id(), "zip", "{artifact:?}");
    }
    Ok(())
}

/// `manifest` gives, at `version`, what `table` says for each platform, and lists no other.
fn gives_the_table(
    manifest: &Manifest,
    version: &str,
    table: &BTreeMap<Platform, Option<Row>>,
) -> Test {
    // Every concrete platform is in the table: listed, or said to be absent.
    for platform in Platform::ALL.into_iter().take(8) {
        assert!(
            table.contains_key(&platform),
            "{} lacks a row",
            platform.id()
        );
    }
    for (platform, row) in table {
        let resolved = manifest.artifact(*platform, version).map_err(|d| d.what)?;
        match (row, resolved) {
            (None, None) => {}
            (Some(row), Some(resolved)) => {
                assert_eq!(resolved.url, row.url, "{}", platform.id());
                assert_eq!(resolved.archive.id(), row.archive, "{}", platform.id());
                assert_eq!(resolved.bin_path, row.bin_path, "{}", platform.id());
            }
            (row, resolved) => {
                return Err(format!(
                    "{}: the table says {row:?}, the manifest gives {resolved:?}",
                    platform.id()
                )
                .into());
            }
        }
    }
    // The manifest names only the platforms of the table, never an "either libc" one.
    let mut listed: Vec<Platform> = manifest
        .artifact
        .iter()
        .flat_map(|artifact| artifact.platforms.iter().copied())
        .collect();
    listed.sort();
    let expected: Vec<Platform> = table
        .iter()
        .filter(|(_, row)| row.is_some())
        .map(|(platform, _)| *platform)
        .collect();
    assert_eq!(listed, expected);
    Ok(())
}

#[test]
fn node_lists_its_versions_from_index_json_and_verifies_with_shasums256() -> Test {
    let manifest = node()?;
    assert_eq!(manifest.name, "node");
    assert_eq!(manifest.licence, "MIT");
    assert_eq!(
        manifest.versions,
        Versions::JsonIndex {
            url: "https://nodejs.org/dist/index.json".to_owned(),
            path: "version".to_owned(),
        }
    );
    let verify = manifest.verify.ok_or("node.toml has no [verify]")?;
    let checksums = verify.checksums.ok_or("node.toml has no checksum file")?;
    assert_eq!(
        checksums.url,
        "https://nodejs.org/dist/v{version}/SHASUMS256.txt"
    );
    assert_eq!(checksums.format, ChecksumFormat::Sha256sum);
    // The PGP signature of SHASUMS256.txt is not checked yet (NB-0018): no provenance declared.
    assert_eq!(verify.provenance, None);
    Ok(())
}

/// MIS-0032 J2: Bun's versions are its tags `bun-v<version>`, read with `git ls-remote`; the
/// download is checked against `SHASUMS256.txt` of the same release.
#[test]
fn bun_lists_its_versions_from_its_bun_v_tags_and_verifies_with_shasums256() -> Test {
    let manifest = bun()?;
    assert_eq!(manifest.name, "bun");
    assert_eq!(manifest.licence, "MIT");
    assert_eq!(manifest.bins, vec!["bun".to_owned()]);
    let versions = serde_json::to_value(&manifest.versions)?;
    assert_eq!(
        versions,
        serde_json::json!({
            "source": "git-tags",
            "url": "https://github.com/oven-sh/bun.git",
            "tag": "bun-v{version}",
        })
    );
    let verify = manifest.verify.ok_or("bun.toml has no [verify]")?;
    let checksums = verify.checksums.ok_or("bun.toml has no checksum file")?;
    assert_eq!(
        checksums.url,
        "https://github.com/oven-sh/bun/releases/download/bun-v{version}/SHASUMS256.txt"
    );
    assert_eq!(checksums.format, ChecksumFormat::Sha256sum);
    // SHASUMS256.txt.asc is not checked (NB-0018): no provenance declared.
    assert_eq!(verify.provenance, None);
    Ok(())
}

/// MIS-0101: oxfmt is a release asset per platform, named by the triple of the platform; the
/// binary inside has the triple in its name too. No platform is left out.
#[test]
fn oxfmt_gives_the_hand_written_url_archive_and_bin_path_of_each_platform() -> Test {
    let manifest = manifest("oxfmt")?;
    let table = table(OXFMT_TABLE)?;
    assert!(
        table.values().all(Option::is_some),
        "oxfmt publishes an archive for every concrete platform"
    );
    gives_the_table(&manifest, OXFMT_VERSION, &table)?;
    for artifact in &manifest.artifact {
        assert!(
            matches!(artifact.archive.id(), "tar.gz" | "zip"),
            "{artifact:?}"
        );
    }
    assert_eq!(manifest.bins, vec!["oxfmt".to_owned()]);
    Ok(())
}

/// MIS-0101: Prettier is one npm tarball for every platform, whose script needs `node`; a
/// `.cjs` file cannot be started on Windows, so the two Windows platforms have no artifact.
#[test]
fn prettier_gives_the_hand_written_url_archive_and_bin_path_of_each_platform() -> Test {
    let manifest = manifest("prettier")?;
    let table = table(PRETTIER_TABLE)?;
    for platform in ["windows-x64", "windows-arm64"] {
        let platform = Platform::from_id(platform).ok_or("not a platform")?;
        assert!(matches!(table.get(&platform), Some(None)), "{platform:?}");
    }
    gives_the_table(&manifest, PRETTIER_VERSION, &table)?;
    for artifact in &manifest.artifact {
        assert_eq!(artifact.archive.id(), "tar.gz", "{artifact:?}");
    }
    assert_eq!(manifest.bins, vec!["prettier.cjs".to_owned()]);
    Ok(())
}

/// MIS-0101: the versions of oxfmt are the tags `oxfmt_v<version>` of the repository of oxc,
/// which also holds the tags of oxlint and of the crates; neither tool publishes a SHA-256
/// file, so nothing is declared under `[verify]` and the lock says `tofu`.
#[test]
fn oxfmt_and_prettier_list_their_versions_from_git_tags_and_declare_no_checksum_file() -> Test {
    for (tool, url, tag, licence) in [
        (
            "oxfmt",
            "https://github.com/oxc-project/oxc.git",
            "oxfmt_v{version}",
            "MIT",
        ),
        (
            "prettier",
            "https://github.com/prettier/prettier.git",
            "{version}",
            "MIT",
        ),
    ] {
        let manifest = manifest(tool)?;
        assert_eq!(manifest.name, tool);
        assert_eq!(manifest.licence, licence);
        assert_eq!(
            serde_json::to_value(&manifest.versions)?,
            serde_json::json!({ "source": "git-tags", "url": url, "tag": tag }),
            "{tool}"
        );
        assert!(
            manifest.verify.is_none(),
            "{tool} has no checksum file to read"
        );
    }
    Ok(())
}

/// The digests of the tables are `sha256sum` digests: 64 lowercase hex digits, the same for the
/// rows that share a download.
#[test]
fn the_digests_of_the_tables_of_oxfmt_and_prettier_are_sha256_digests() -> Test {
    for name in [OXFMT_TABLE, PRETTIER_TABLE] {
        for row in table(name)?.values().flatten() {
            assert_eq!(row.sha256.len(), 64, "{name}");
            assert!(
                row.sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "{name}: {}",
                row.sha256
            );
        }
    }
    let prettier = table(PRETTIER_TABLE)?;
    let digests: std::collections::BTreeSet<&str> = prettier
        .values()
        .flatten()
        .map(|row| row.sha256.as_str())
        .collect();
    assert_eq!(digests.len(), 1, "one tarball for every platform");
    Ok(())
}

#[test]
fn the_checksum_file_of_24_22_3_has_one_line_per_artifact_with_the_table_digest() -> Test {
    one_line_per_artifact(&sums(NODE_SUMS)?, &table(NODE_TABLE)?)
}

/// MIS-0032 J2.
#[test]
fn the_checksum_file_of_bun_1_4_5_has_one_line_per_artifact_with_the_table_digest() -> Test {
    one_line_per_artifact(&sums(BUN_SUMS)?, &table(BUN_TABLE)?)
}

/// Each line of `sums` is a `sha256sum` line, and the file of each row of `table` is on one
/// line, with the digest of the row.
fn one_line_per_artifact(sums: &str, table: &BTreeMap<Platform, Option<Row>>) -> Test {
    let mut names: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for line in sums.lines() {
        // `<64 lowercase hex>  <name>`, the format `sha256sum` writes.
        let (digest, name) = line
            .split_once("  ")
            .ok_or_else(|| format!("not a sha256sum line: {line:?}"))?;
        assert_eq!(digest.len(), 64, "{line:?}");
        assert!(
            digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "{line:?}"
        );
        assert!(!name.is_empty() && !name.contains(' '), "{line:?}");
        names.entry(name).or_default().push(digest);
    }
    for (platform, row) in table {
        let Some(row) = row else { continue };
        assert_eq!(
            names.get(file_name(&row.url)),
            Some(&vec![row.sha256.as_str()]),
            "{}",
            platform.id()
        );
    }
    Ok(())
}

/// Serves fixed bodies by URL, `https://` only, as `nodejs.org` would.
struct Fixed(BTreeMap<String, Vec<u8>>);

impl Transport for Fixed {
    fn policy(&self) -> UrlPolicy {
        UrlPolicy::HttpsOnly
    }

    fn get(&self, url: &str, _limits: &Limits) -> Result<Response, TransportError> {
        let body = self
            .0
            .get(url)
            .cloned()
            .ok_or_else(|| TransportError::Other(format!("no route for {url}")))?;
        Ok(Response {
            status: 200,
            location: None,
            content_length: u64::try_from(body.len()).ok(),
            body: Box::new(Cursor::new(body)),
        })
    }
}

static NEXT: AtomicU32 = AtomicU32::new(0);

#[test]
fn the_reader_of_codebase_fetch_finds_the_table_digest_of_each_platform() -> Test {
    reader_finds_the_digests(
        &node()?,
        VERSION,
        SUMS_URL,
        &sums(NODE_SUMS)?,
        &table(NODE_TABLE)?,
    )
}

/// MIS-0032 J2.
#[test]
fn the_reader_of_codebase_fetch_finds_the_bun_table_digest_of_each_platform() -> Test {
    reader_finds_the_digests(
        &bun()?,
        BUN_VERSION,
        BUN_SUMS_URL,
        &sums(BUN_SUMS)?,
        &table(BUN_TABLE)?,
    )
}

/// For each row of `table`, `codebase-fetch` refuses a made-up archive and names the digest
/// of the row, read from `sums` served at `sums_url`.
fn reader_finds_the_digests(
    manifest: &Manifest,
    version: &str,
    sums_url: &str,
    sums: &str,
    table: &BTreeMap<Platform, Option<Row>>,
) -> Test {
    let sums = sums.as_bytes().to_vec();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "registry-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir)?;
    let options = codebase_fetch::Options {
        limits: Limits::default(),
        offline: false,
    };
    for (platform, row) in table {
        let Some(row) = row else { continue };
        // Not the archive: the checksum file must then say which digest it expected, which is
        // the one of its single line for the artifact.
        let transport = Fixed(BTreeMap::from([
            (row.url.clone(), b"not the archive".to_vec()),
            (sums_url.to_owned(), sums.clone()),
        ]));
        let outcome = create_entry(manifest, version, *platform, &transport, &dir, &options);
        let error = outcome.err().ok_or("a made-up archive was accepted")?;
        assert_eq!(
            error.code(),
            codebase_fetch::codes::CHECKSUMS_MISMATCH,
            "{}: {}",
            platform.id(),
            error.diagnostic().what
        );
        assert!(
            error
                .diagnostic()
                .what
                .ends_with(&format!("the checksum file {sums_url} says {}", row.sha256)),
            "{}: {}",
            platform.id(),
            error.diagnostic().what
        );
    }
    drop(fs::remove_dir_all(&dir));
    Ok(())
}

#[test]
fn a_v_prefixed_version_is_refused_before_any_request_with_nothing_written() -> Test {
    let contract = "schema = 1\n\n[toolchain]\nplatforms = [\"linux-x64-gnu\"]\n";
    let repo = ToolRepo::new("node-v", contract, &[])?;
    repo.write(
        "tools/node.toml",
        &fs::read_to_string(repo_root().join("registry/tools/node.toml"))?,
    )?;
    // No server: a request would fail with exit 4, not 1.
    let output = repo.run(None, &["tool", "add", "node@v24.22.3"], &[])?;
    assert_eq!(code(&output), 1, "{}", err(&output));
    assert!(
        err(&output).contains("`v24.22.3` is not an exact version of `node`"),
        "{}",
        err(&output)
    );
    assert_eq!(repo.read("codebase.toml").as_deref(), Some(contract));
    assert_eq!(repo.read("codebase.lock"), None);
    Ok(())
}
