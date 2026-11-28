//! Milestone J3 acceptance check: verification against the lock, and the creation of lock
//! entries from downloads. The in-memory transport stands for the `https://` hosts.

#[path = "common/temp.rs"]
mod temp;

use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::sync::Mutex;

use codebase_fetch::{
    Limits, Options, Response, Transport, TransportError, UrlPolicy, codes, create_entry,
    verify_against_lock,
};
use codebase_tools::{LockedPlatform, Manifest, Platform, parse};
use sha2::{Digest, Sha256};

use temp::Temp;

type Test = Result<(), Box<dyn Error>>;

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn manifest(name: &str) -> Result<Manifest, Box<dyn Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/fetch/manifests")
        .join(format!("{name}.toml"));
    let text = fs::read_to_string(path)?;
    parse(name, &text).map_err(|d| format!("{d:?}").into())
}

/// URL to bytes; any other URL is a `404`.
#[derive(Default)]
struct Hosts {
    files: HashMap<String, Vec<u8>>,
    log: Mutex<Vec<String>>,
}

impl Hosts {
    fn with(mut self, url: &str, bytes: &[u8]) -> Self {
        self.files.insert(url.to_owned(), bytes.to_vec());
        self
    }

    fn requests(&self) -> Vec<String> {
        self.log.lock().map(|log| log.clone()).unwrap_or_default()
    }
}

impl Transport for Hosts {
    fn policy(&self) -> UrlPolicy {
        UrlPolicy::HttpsOnly
    }

    fn get(&self, url: &str, _limits: &Limits) -> Result<Response, TransportError> {
        if let Ok(mut log) = self.log.lock() {
            log.push(url.to_owned());
        }
        let (status, bytes) = match self.files.get(url) {
            Some(bytes) => (200, bytes.clone()),
            None => (404, Vec::new()),
        };
        Ok(Response {
            status,
            location: None,
            content_length: u64::try_from(bytes.len()).ok(),
            body: Box::new(Cursor::new(bytes)),
        })
    }
}

const ARTIFACT: &str = "acme-checked_1.2.3_linux_x86_64.tar.gz";
const ARTIFACT_URL: &str =
    "https://downloads.acme.example/checked/v1.2.3/acme-checked_1.2.3_linux_x86_64.tar.gz";
const SUMS_URL: &str =
    "https://downloads.acme.example/checked/v1.2.3/acme-checked_1.2.3_checksums.txt";
const PAYLOAD: &[u8] = b"not really an archive, create_entry does not open it";

fn other_hash() -> String {
    hex(b"some other file")
}

fn checked_hosts(sums: &str) -> Hosts {
    Hosts::default()
        .with(ARTIFACT_URL, PAYLOAD)
        .with(SUMS_URL, sums.as_bytes())
}

fn entry(
    manifest: &Manifest,
    hosts: &Hosts,
    dir: &Temp,
) -> Result<codebase_fetch::NewEntry, codebase_fetch::FetchError> {
    create_entry(
        manifest,
        "1.2.3",
        Platform::LinuxX64Gnu,
        hosts,
        dir.path(),
        &Options::default(),
    )
}

fn locked(sha256: &str, verified: &[&str]) -> LockedPlatform {
    LockedPlatform::new(
        "linux-x64-gnu",
        ARTIFACT_URL,
        sha256,
        verified.iter().map(|text| (*text).to_owned()).collect(),
    )
}

fn write(dir: &Temp, name: &str, bytes: &[u8]) -> Result<std::path::PathBuf, Box<dyn Error>> {
    let path = dir.path().join(name);
    fs::write(&path, bytes)?;
    Ok(path)
}

#[test]
fn a_file_that_matches_the_lock_passes_and_stays() -> Test {
    let dir = Temp::new("lock-ok")?;
    let file = write(&dir, ARTIFACT, PAYLOAD)?;
    verify_against_lock(&file, "acme-checked", &locked(&hex(PAYLOAD), &["tofu"]))
        .map_err(|e| e.render())?;
    assert_eq!(fs::read(&file)?, PAYLOAD);
    Ok(())
}

#[test]
fn a_file_that_differs_from_the_lock_is_refused_and_removed_for_every_kind_of_entry() -> Test {
    for verified in [
        &["tofu"][..],
        &["checksums:sha256sum"][..],
        &["attestation:github:acme/x", "checksums:sha256sum"][..],
    ] {
        let dir = Temp::new("lock-bad")?;
        let file = write(&dir, ARTIFACT, PAYLOAD)?;
        let want = other_hash();
        let error = verify_against_lock(&file, "acme-checked", &locked(&want, verified))
            .err()
            .ok_or("a file with another hash was accepted")?;
        assert_eq!(error.code(), codes::HASH_MISMATCH, "{error}");
        let text = error.to_string();
        for part in [
            "acme-checked",
            "linux-x64-gnu",
            &want,
            &hex(PAYLOAD),
            ARTIFACT_URL,
        ] {
            assert!(text.contains(part), "{part} is not in\n{text}");
        }
        assert!(!file.exists(), "{verified:?}: the file is still there");
        assert!(dir.listing()?.is_empty());
    }
    Ok(())
}

#[test]
fn a_missing_file_is_an_error_not_a_pass() -> Test {
    let dir = Temp::new("lock-missing")?;
    let error = verify_against_lock(
        &dir.path().join("nothing"),
        "acme-checked",
        &locked(&hex(PAYLOAD), &["tofu"]),
    )
    .err()
    .ok_or("a missing file passed")?;
    assert_eq!(error.code(), codes::IO);
    Ok(())
}

#[test]
fn a_good_checksum_file_gives_a_checked_entry_with_the_right_hash() -> Test {
    let sums = format!(
        "{}  acme-checked_1.2.3_linux_aarch64.tar.gz\n{}  {ARTIFACT}\n{}  acme-checked_1.2.3_windows.zip\n",
        other_hash(),
        hex(PAYLOAD),
        other_hash()
    );
    let hosts = checked_hosts(&sums);
    let dir = Temp::new("entry-good")?;
    let made = entry(&manifest("acme-checked")?, &hosts, &dir).map_err(|e| e.render())?;
    assert_eq!(made.entry.id, "linux-x64-gnu");
    assert_eq!(made.entry.url, ARTIFACT_URL);
    assert_eq!(made.entry.sha256, hex(PAYLOAD));
    assert_eq!(made.entry.verified, ["checksums:sha256sum"]);
    assert_eq!(made.unverified_provenance, ["github-attestation"]);
    assert_eq!(hosts.requests().len(), 2);
    assert!(hosts.requests().contains(&SUMS_URL.to_owned()));
    assert!(dir.listing()?.is_empty(), "{:?}", dir.listing()?);
    Ok(())
}

#[test]
fn both_line_formats_crlf_blank_lines_and_uppercase_digits_are_accepted() -> Test {
    let good = hex(PAYLOAD);
    let upper = good.to_ascii_uppercase();
    let cases = [
        format!("{good}  {ARTIFACT}\n"),
        format!("{good} *{ARTIFACT}\n"),
        format!("{good}  {ARTIFACT}"),
        format!("{good}  {ARTIFACT}\r\n"),
        format!("{}  other\r\n{good} *{ARTIFACT}\r\n", other_hash()),
        format!("\n{good}  {ARTIFACT}\n\n"),
        format!("{upper}  {ARTIFACT}\n"),
    ];
    for sums in cases {
        let dir = Temp::new("entry-formats")?;
        let made = entry(&manifest("acme-checked")?, &checked_hosts(&sums), &dir)
            .map_err(|e| format!("{sums:?}: {}", e.render()))?;
        assert_eq!(made.entry.verified, ["checksums:sha256sum"], "{sums:?}");
        assert_eq!(made.entry.sha256, good, "{sums:?}");
    }
    Ok(())
}

#[test]
fn a_wrong_hash_in_the_checksum_file_is_an_error_and_makes_no_entry() -> Test {
    let sums = format!("{}  {ARTIFACT}\n", other_hash());
    let dir = Temp::new("entry-wrong")?;
    let error = entry(&manifest("acme-checked")?, &checked_hosts(&sums), &dir)
        .err()
        .ok_or("an entry was made from a wrong hash")?;
    assert_eq!(error.code(), codes::CHECKSUMS_MISMATCH, "{error}");
    let text = error.to_string();
    assert!(
        text.contains(&other_hash()) && text.contains(&hex(PAYLOAD)),
        "{text}"
    );
    assert!(dir.listing()?.is_empty(), "the download is removed");
    Ok(())
}

#[test]
fn a_checksum_file_that_lacks_or_repeats_the_name_is_an_error() -> Test {
    let good = hex(PAYLOAD);
    let lacking = [
        format!("{good}  other-{ARTIFACT}\n"),
        format!("{good}  {ARTIFACT}.sig\n"),
        format!("{good}  dir/{ARTIFACT}\n"),
        String::new(),
        "\n\n".to_owned(),
    ];
    for sums in lacking {
        let dir = Temp::new("entry-lacking")?;
        let error = entry(&manifest("acme-checked")?, &checked_hosts(&sums), &dir)
            .err()
            .ok_or_else(|| format!("{sums:?} was accepted"))?;
        assert_eq!(error.code(), codes::CHECKSUMS_NAME, "{sums:?}: {error}");
        assert!(error.to_string().contains(ARTIFACT), "{error}");
        assert!(dir.listing()?.is_empty());
    }
    let repeated = [
        format!("{good}  {ARTIFACT}\n{good}  {ARTIFACT}\n"),
        format!("{good}  {ARTIFACT}\n{}  {ARTIFACT}\n", other_hash()),
        format!("{good}  {ARTIFACT}\n{good} *{ARTIFACT}\n"),
    ];
    for sums in repeated {
        let dir = Temp::new("entry-repeated")?;
        let error = entry(&manifest("acme-checked")?, &checked_hosts(&sums), &dir)
            .err()
            .ok_or_else(|| format!("{sums:?} was accepted"))?;
        assert_eq!(error.code(), codes::CHECKSUMS_NAME, "{sums:?}: {error}");
        assert!(dir.listing()?.is_empty());
    }
    Ok(())
}

#[test]
fn a_line_that_is_not_in_the_sha256sum_format_is_an_error() -> Test {
    let good = hex(PAYLOAD);
    let malformed = [
        format!("{good}  {ARTIFACT}\nnot a checksum line\n"),
        format!("{}  {ARTIFACT}\n", &good[..63]),
        format!("{good}{ARTIFACT}\n"),
        format!("{good}   {ARTIFACT}\n"),
        format!("{good} {ARTIFACT}\n"),
        format!("{}g  {ARTIFACT}\n", &good[..63]),
        format!("{good}  \n"),
        format!("\\{good}  {ARTIFACT}\n"),
        format!("{good}  {ARTIFACT}\n# a comment\n"),
    ];
    for sums in malformed {
        let dir = Temp::new("entry-malformed")?;
        let error = entry(&manifest("acme-checked")?, &checked_hosts(&sums), &dir)
            .err()
            .ok_or_else(|| format!("{sums:?} was accepted"))?;
        assert_eq!(
            error.code(),
            codes::CHECKSUMS_UNREADABLE,
            "{sums:?}: {error}"
        );
        assert!(dir.listing()?.is_empty());
    }
    Ok(())
}

#[test]
fn without_a_checksum_file_the_entry_is_trust_on_first_use() -> Test {
    let hosts = Hosts::default().with(
        "https://downloads.acme.example/tofu/v1.2.3/acme-tofu-linux-x64.zip",
        PAYLOAD,
    );
    let dir = Temp::new("entry-tofu")?;
    let made = entry(&manifest("acme-tofu")?, &hosts, &dir).map_err(|e| e.render())?;
    assert_eq!(made.entry.verified, ["tofu"]);
    assert_eq!(made.entry.sha256, hex(PAYLOAD));
    assert_eq!(made.entry.id, "linux-x64-gnu");
    assert!(made.unverified_provenance.is_empty());
    assert_eq!(hosts.requests().len(), 1);
    assert!(dir.listing()?.is_empty());
    Ok(())
}

#[test]
fn a_declared_provenance_is_reported_and_claims_nothing_more() -> Test {
    // Provenance and no checksum file: trust on first use, and the kind is returned.
    let hosts = Hosts::default().with(
        "https://downloads.acme.example/signed/v1.2.3/acme-signed",
        PAYLOAD,
    );
    let dir = Temp::new("entry-signed")?;
    let made = entry(&manifest("acme-signed")?, &hosts, &dir).map_err(|e| e.render())?;
    assert_eq!(made.entry.verified, ["tofu"]);
    assert_eq!(made.unverified_provenance, ["sigstore"]);

    // Provenance and a matching checksum file: only the checksums are claimed.
    let sums = format!("{}  {ARTIFACT}\n", hex(PAYLOAD));
    let dir = Temp::new("entry-attested")?;
    let made =
        entry(&manifest("acme-checked")?, &checked_hosts(&sums), &dir).map_err(|e| e.render())?;
    assert_eq!(made.entry.verified, ["checksums:sha256sum"]);
    assert_eq!(made.unverified_provenance, ["github-attestation"]);
    for claimed in &made.entry.verified {
        assert!(!claimed.starts_with("attestation"), "{claimed}");
    }
    Ok(())
}

#[test]
fn the_other_platform_of_a_manifest_gets_its_own_url() -> Test {
    let url =
        "https://downloads.acme.example/checked/v1.2.3/acme-checked_1.2.3_linux_aarch64.tar.gz";
    let sums = format!(
        "{}  acme-checked_1.2.3_linux_aarch64.tar.gz\n{}  {ARTIFACT}\n",
        hex(b"arm"),
        other_hash()
    );
    let hosts = Hosts::default()
        .with(url, b"arm")
        .with(SUMS_URL, sums.as_bytes());
    let dir = Temp::new("entry-arm")?;
    let made = create_entry(
        &manifest("acme-checked")?,
        "1.2.3",
        Platform::LinuxArm64Gnu,
        &hosts,
        dir.path(),
        &Options::default(),
    )
    .map_err(|e| e.render())?;
    assert_eq!(made.entry.id, "linux-arm64-gnu");
    assert_eq!(made.entry.url, url);
    assert_eq!(made.entry.sha256, hex(b"arm"));
    Ok(())
}

#[test]
fn failures_before_the_hash_make_no_entry_and_leave_no_file() -> Test {
    let checked = manifest("acme-checked")?;
    // No artifact for the platform.
    let dir = Temp::new("entry-none")?;
    let hosts = Hosts::default();
    let error = create_entry(
        &checked,
        "1.2.3",
        Platform::DarwinArm64,
        &hosts,
        dir.path(),
        &Options::default(),
    )
    .err()
    .ok_or("a platform with no artifact got an entry")?;
    assert_eq!(error.code(), codes::NO_ARTIFACT, "{error}");
    assert!(error.to_string().contains("darwin-arm64"), "{error}");
    assert!(hosts.requests().is_empty());

    // A version that is not a plain version never reaches a URL.
    let error = create_entry(
        &checked,
        "../1.2.3",
        Platform::LinuxX64Gnu,
        &hosts,
        dir.path(),
        &Options::default(),
    )
    .err()
    .ok_or("a version with a path was accepted")?;
    assert!(hosts.requests().is_empty(), "{error}");

    // The artifact is not found.
    let sums = format!("{}  {ARTIFACT}\n", hex(PAYLOAD));
    let hosts = Hosts::default().with(SUMS_URL, sums.as_bytes());
    let error = entry(&checked, &hosts, &dir)
        .err()
        .ok_or("a 404 artifact got an entry")?;
    assert_eq!(error.code(), codes::HTTP_STATUS, "{error}");

    // The checksum file is not found: no entry from the artifact alone, and its file goes.
    let hosts = Hosts::default().with(ARTIFACT_URL, PAYLOAD);
    let error = entry(&checked, &hosts, &dir)
        .err()
        .ok_or("a missing checksum file was ignored")?;
    assert_eq!(error.code(), codes::HTTP_STATUS, "{error}");
    assert!(dir.listing()?.is_empty(), "{:?}", dir.listing()?);
    Ok(())
}

#[test]
fn an_oversized_checksum_file_and_an_offline_call_are_refused() -> Test {
    let dir = Temp::new("entry-limits")?;
    let checked = manifest("acme-checked")?;
    let sums = format!("{}  {ARTIFACT}\n", hex(PAYLOAD));
    let hosts = checked_hosts(&sums);
    let options = Options {
        limits: Limits {
            max_checksums_bytes: 10,
            ..Limits::default()
        },
        offline: false,
    };
    let error = create_entry(
        &checked,
        "1.2.3",
        Platform::LinuxX64Gnu,
        &hosts,
        dir.path(),
        &options,
    )
    .err()
    .ok_or("an oversized checksum file was read")?;
    assert_eq!(error.code(), codes::LIMIT_DOWNLOAD, "{error}");
    assert!(error.to_string().contains("max_checksums_bytes"), "{error}");
    assert!(dir.listing()?.is_empty());

    let hosts = checked_hosts(&sums);
    let options = Options {
        offline: true,
        ..Options::default()
    };
    let error = create_entry(
        &checked,
        "1.2.3",
        Platform::LinuxX64Gnu,
        &hosts,
        dir.path(),
        &options,
    )
    .err()
    .ok_or("an offline call made an entry")?;
    assert_eq!(error.code(), codes::OFFLINE);
    assert!(hosts.requests().is_empty());
    Ok(())
}

#[test]
fn the_entry_never_touches_a_lock_or_the_repository() -> Test {
    // `create_entry` is given a directory and writes there only: after the call the directory
    // holds nothing, and no `codebase.lock` appears in it or next to it.
    let sums = format!("{}  {ARTIFACT}\n", hex(PAYLOAD));
    let dir = Temp::new("entry-nolock")?;
    entry(&manifest("acme-checked")?, &checked_hosts(&sums), &dir).map_err(|e| e.render())?;
    assert!(dir.listing()?.is_empty());
    assert!(!dir.path().join("codebase.lock").exists());
    assert!(!dir.path().with_file_name("codebase.lock").exists());
    Ok(())
}
