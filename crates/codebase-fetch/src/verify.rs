//! Check a download against the lock, and make a lock entry from a download.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use codebase_tools::{LockedPlatform, Manifest, Platform, Provenance};
use sha2::{Digest, Sha256};

use crate::download::{Cap, fetch, fetch_capped};
use crate::error::{FetchError, codes, io_error};
use crate::limits::Options;
use crate::transport::Transport;
use crate::url;

/// A lock entry for one platform, made from a download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewEntry {
    /// The platform id, the URL, the SHA-256 and how it was verified: `["tofu"]`, or
    /// `["checksums:sha256sum"]` when the checksum file of the manifest matched. Nothing else
    /// is ever claimed.
    pub entry: LockedPlatform,
    /// The kinds of `[verify].provenance` the manifest declares: nothing here checked them, so
    /// a command can say so.
    pub unverified_provenance: Vec<String>,
}

/// Checks the SHA-256 of `file` against `entry`, always, whatever `entry.verified` says
/// (a trust-on-first-use entry is checked too). A file that does not match is removed.
///
/// # Errors
///
/// The hashes differ ([`codes::HASH_MISMATCH`], naming `tool`, the platform, both hashes and
/// the URL), or the file cannot be read.
pub fn verify_against_lock(
    file: &Path,
    tool: &str,
    entry: &LockedPlatform,
) -> Result<(), FetchError> {
    let found = hash_file(file)?;
    if found == entry.sha256 {
        return Ok(());
    }
    // The file is not what the lock vouches for: it must not be installed by mistake later.
    drop(fs::remove_file(file));
    Err(FetchError::new(
        codes::HASH_MISMATCH,
        format!(
            "the download of `{tool}` for `{}` has the SHA-256 {found}, the lock says {} (URL {})",
            entry.id, entry.sha256, entry.url
        ),
        "the lock is the trust anchor of a tool: only the bytes it names are installed, even for an entry that was trusted on first use",
        format!(
            "if the release was replaced on purpose, review it and lock `{tool}` again; otherwise do not install it. The downloaded file was removed"
        ),
        entry.url.as_str(),
        tool,
    ))
}

/// Downloads the artifact of `platform` for `version` into `dir`, hashes it and, when the
/// manifest has a checksum file, downloads that too and checks the artifact against it. The
/// files are removed before the call returns: the result is the entry, not the bytes.
///
/// # Errors
///
/// The manifest has no artifact for the platform, a download fails, the checksum file is
/// unreadable, lacks the artifact or does not match it.
pub fn create_entry(
    manifest: &Manifest,
    version: &str,
    platform: Platform,
    transport: &dyn Transport,
    dir: &Path,
    options: &Options,
) -> Result<NewEntry, FetchError> {
    let artifact = manifest
        .artifact(platform, version)?
        .ok_or_else(|| no_artifact(manifest, platform))?;
    let downloaded = fetch(&artifact.url, dir, options, transport)?;
    let outcome = checked(
        manifest,
        version,
        &artifact.url,
        &downloaded.sha256,
        transport,
        dir,
        options,
    );
    // The artifact stays on disk only when something else asks for it: this call does not.
    drop(fs::remove_file(&downloaded.path));
    let verified = outcome?;
    Ok(NewEntry {
        entry: LockedPlatform::new(platform.id(), artifact.url, downloaded.sha256, verified),
        unverified_provenance: provenance_kinds(manifest),
    })
}

/// How the download was verified: the `verified` value of the entry.
fn checked(
    manifest: &Manifest,
    version: &str,
    artifact_url: &str,
    sha256: &str,
    transport: &dyn Transport,
    dir: &Path,
    options: &Options,
) -> Result<Vec<String>, FetchError> {
    let Some(checksums) = manifest.verify.as_ref().and_then(|v| v.checksums.as_ref()) else {
        return Ok(vec!["tofu".to_owned()]);
    };
    let sums_url = checksums.url.replace("{version}", version);
    if sums_url.contains(['{', '}']) {
        return Err(FetchError::new(
            codes::URL_REFUSED,
            format!("the checksum URL {sums_url:?} has a placeholder other than `{{version}}`"),
            "the URL of a checksum file has `{version}` as its only placeholder",
            "check the manifest with `parse`, which says what to change",
            manifest.name.as_str(),
            "verify.checksums.url",
        ));
    }
    // A scratch directory of its own, so that the checksum file cannot replace the artifact
    // whatever the two URLs end with.
    let scratch = dir.join(".checksums");
    let cap = Cap {
        bytes: options.limits.max_checksums_bytes,
        name: "max_checksums_bytes",
    };
    let outcome = fetch_capped(&sums_url, &scratch, options, transport, cap).and_then(|file| {
        let bytes = fs::read(&file.path)
            .map_err(|e| io_error("read", &file.path.display().to_string(), &e))?;
        compare(&bytes, &sums_url, artifact_url, sha256)
    });
    drop(fs::remove_dir_all(&scratch));
    outcome?;
    Ok(vec!["checksums:sha256sum".to_owned()])
}

fn compare(
    bytes: &[u8],
    sums_url: &str,
    artifact_url: &str,
    sha256: &str,
) -> Result<(), FetchError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| unreadable(sums_url, 0, "the file is not UTF-8 text"))?;
    let name = url::last_segment(artifact_url);
    let mut found: Vec<String> = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            continue;
        }
        let (digest, listed) = parse_line(line).ok_or_else(|| {
            unreadable(
                sums_url,
                index + 1,
                "it is not `<64 hex>  <name>` or `<64 hex> *<name>`",
            )
        })?;
        if listed == name {
            found.push(digest.to_ascii_lowercase());
        }
    }
    let expected = match found.as_slice() {
        [one] => one,
        [] => return Err(name_error(sums_url, name, "does not list it")),
        _ => return Err(name_error(sums_url, name, "lists it more than once")),
    };
    if expected == sha256 {
        return Ok(());
    }
    Err(FetchError::new(
        codes::CHECKSUMS_MISMATCH,
        format!(
            "the download of {artifact_url} has the SHA-256 {sha256}, the checksum file {sums_url} says {expected}"
        ),
        "a release is accepted only when the checksum file published with it names the bytes that were downloaded",
        "do not install this file; try again later, and report it to the publisher if it persists",
        artifact_url,
        name,
    ))
}

/// `<64 hex>  <name>` (text) or `<64 hex> *<name>` (binary), the name not empty and not
/// starting with a space.
fn parse_line(line: &str) -> Option<(&str, &str)> {
    let digest = line.get(..64)?;
    if !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let rest = line.get(64..)?;
    let name = rest
        .strip_prefix("  ")
        .or_else(|| rest.strip_prefix(" *"))?;
    if name.is_empty() || name.starts_with(char::is_whitespace) {
        return None;
    }
    Some((digest, name))
}

fn unreadable(sums_url: &str, line: usize, detail: &str) -> FetchError {
    let place = if line == 0 {
        String::new()
    } else {
        format!(" line {line}")
    };
    FetchError::new(
        codes::CHECKSUMS_UNREADABLE,
        format!("the checksum file {sums_url} cannot be read:{place} {detail}"),
        "a checksum file is read in the `sha256sum` format only, and a file that is not understood is not trusted",
        "check that the manifest points at a `sha256sum` file for this version",
        sums_url,
        "format",
    )
}

fn name_error(sums_url: &str, name: &str, problem: &str) -> FetchError {
    FetchError::new(
        codes::CHECKSUMS_NAME,
        format!("the checksum file {sums_url} {problem}: the name of the artifact is `{name}`"),
        "the artifact is checked against the one line that names it",
        "check the checksum URL and the artifact URL of the manifest for this version",
        sums_url,
        name,
    )
}

fn no_artifact(manifest: &Manifest, platform: Platform) -> FetchError {
    FetchError::new(
        codes::NO_ARTIFACT,
        format!(
            "the manifest of `{}` has no artifact for `{}`",
            manifest.name,
            platform.id()
        ),
        "a tool is downloaded for the platforms its manifest lists",
        "add the platform to an `[[artifact]]` of the manifest, or leave the platform out of the contract",
        manifest.name.as_str(),
        platform.id(),
    )
}

fn provenance_kinds(manifest: &Manifest) -> Vec<String> {
    let kind = match manifest.verify.as_ref().and_then(|v| v.provenance.as_ref()) {
        None => return Vec::new(),
        Some(Provenance::GithubAttestation { .. }) => "github-attestation",
        Some(Provenance::Sigstore {}) => "sigstore",
        Some(Provenance::Minisign {}) => "minisign",
        Some(Provenance::PgpChecksums {}) => "pgp-checksums",
    };
    vec![kind.to_owned()]
}

fn hash_file(path: &Path) -> Result<String, FetchError> {
    let shown = path.display().to_string();
    let mut file = File::open(path).map_err(|e| io_error("open", &shown, &e))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|e| io_error("read", &shown, &e))?;
        if read == 0 {
            break;
        }
        hasher.update(buffer.get(..read).unwrap_or_default());
    }
    let mut out = String::with_capacity(64);
    for byte in hasher.finalize().iter() {
        out.push_str(&format!("{byte:02x}"));
    }
    Ok(out)
}
