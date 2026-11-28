//! The made-up tools of the tests: a manifest built in code (a test serves it from a loopback
//! `http://` URL, which `codebase_tools::parse` would refuse) and the lock entry of the one
//! platform the tests install, whatever system runs them.
//!
//! The archives are in `tests/fixtures/store/`, made once with Python's `tarfile`, `gzip` and
//! `zipfile` with fixed times: `acme-hello.tar.gz` and `acme-hello.zip` hold
//! `acme-hello/bin/acme-hello` (`.exe` in the zip) and `acme-hello/README.txt`;
//! `acme-marker.tar.gz` holds `bin/acme-marker` and a `.codebase-installed` of its own.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use codebase_tools::{Archive, Artifact, LockedPlatform, Manifest, Platform, Versions};
use sha2::{Digest, Sha256};

pub const VERSION: &str = "1.0.0";
pub const PLATFORM: Platform = Platform::LinuxX64Gnu;

pub struct Tool {
    pub manifest: Manifest,
    pub entry: LockedPlatform,
    /// The bytes of the archive.
    pub bytes: Vec<u8>,
}

impl Tool {
    /// `name`, served from `url`, whose archive is the fixture `file` of `kind`, and whose
    /// binary is at `bin_path` in it.
    pub fn new(
        name: &str,
        file: &str,
        kind: Archive,
        bin_path: &str,
        url: &str,
    ) -> Result<Self, Box<dyn Error>> {
        let bytes = fixture(file)?;
        let manifest = Manifest {
            schema: 1,
            name: name.to_owned(),
            homepage: "https://acme.example/".to_owned(),
            licence: "MIT".to_owned(),
            bins: vec![name.to_owned()],
            versions: Versions::GithubReleases {
                repo: format!("acme/{name}"),
                tag: "v{version}".to_owned(),
            },
            artifact: vec![Artifact {
                platforms: vec![PLATFORM],
                url: url.to_owned(),
                archive: kind,
                bin_path: bin_path.to_owned(),
                os: BTreeMap::new(),
                arch: BTreeMap::new(),
                libc: BTreeMap::new(),
            }],
            verify: None,
        };
        let entry = LockedPlatform::new(PLATFORM.id(), url, hex(&bytes), vec!["tofu".to_owned()]);
        Ok(Self {
            manifest,
            entry,
            bytes,
        })
    }

    /// The SHA-256 of the archive.
    pub fn sha256(&self) -> &str {
        &self.entry.sha256
    }

    /// `tools/<name>/1.0.0/linux-x64-gnu`, relative to the home.
    pub fn tree(&self) -> String {
        format!("tools/{}/{VERSION}/{}", self.manifest.name, PLATFORM.id())
    }
}

pub fn fixture(file: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/store")
        .join(file);
    Ok(fs::read(path)?)
}

pub fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
