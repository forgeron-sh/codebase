//! The typed tool manifest (design/05 section 3, `schema = 1`).
//!
//! These types are what [`crate::parse`] returns and what the JSON Schema is generated
//! from. A manifest built in code is not checked: [`crate::parse`] is the checked way in.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A tool described as data: where its versions come from, which artifact each platform
/// downloads, and how the download is verified.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(
    title = "codebase tool manifest, schema 1",
    deny_unknown_fields,
    extend("$id" = "https://docs.codebase.invalid/schema/codebase-tool-manifest-1.json")
)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Always `1`.
    #[schemars(extend("const" = 1))]
    pub schema: u32,
    /// The name of the tool: a plain file name, no `/`.
    pub name: String,
    /// The home page of the tool.
    pub homepage: String,
    /// An SPDX expression. A GPL, AGPL or LGPL tool is refused.
    pub licence: String,
    /// The executables the tool provides, relative `/`-separated paths.
    pub bins: Vec<String>,
    /// Where the versions of the tool are listed.
    pub versions: Versions,
    /// What each platform downloads. One or more.
    pub artifact: Vec<Artifact>,
    /// How a download is verified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify: Option<Verify>,
}

/// The source of the versions of a tool, by `source`. Versions are listed, never
/// resolved here: this crate reads no network.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "source", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Versions {
    /// The releases of a GitHub repository.
    GithubReleases {
        /// `owner/name`.
        repo: String,
        /// The tag of a version, with exactly one `{version}`: `v{version}`.
        tag: String,
    },
    /// A JSON document that lists the versions.
    JsonIndex {
        /// Where the document is, `https://` only.
        url: String,
        /// Where the version is in each entry of the document.
        path: String,
    },
    /// The tags of a git repository.
    GitTags {
        /// The repository, `https://` only.
        url: String,
        /// The tag of a version, with exactly one `{version}`: `bun-v{version}`. A tag the
        /// template does not make is not a version. Without it, a tag is taken whole.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tag: Option<String>,
    },
}

/// The download of one or more platforms.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    /// The platforms this download is for. One platform is listed in one `[[artifact]]`.
    pub platforms: Vec<Platform>,
    /// The download URL, `https://` only, with `{version}`, `{os}`, `{arch}`, `{libc}`
    /// and `{ext}`.
    pub url: String,
    /// What the download is.
    pub archive: Archive,
    /// Where the executable is in the download (the file name for `archive = "none"`).
    /// Relative, `/`-separated, same placeholders as `url`.
    pub bin_path: String,
    /// The word of `{os}` for each operating system (`darwin`, `linux`, `windows`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub os: BTreeMap<String, String>,
    /// The word of `{arch}` for each architecture (`arm64`, `x64`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub arch: BTreeMap<String, String>,
    /// The word of `{libc}` for each libc (`gnu`, `musl`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub libc: BTreeMap<String, String>,
}

/// What a download is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Archive {
    #[serde(rename = "tar.gz")]
    TarGz,
    #[serde(rename = "tar.xz")]
    TarXz,
    #[serde(rename = "zip")]
    Zip,
    /// The download is the executable itself.
    #[serde(rename = "none")]
    None,
}

impl Archive {
    /// The text of the manifest.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::TarGz => "tar.gz",
            Self::TarXz => "tar.xz",
            Self::Zip => "zip",
            Self::None => "none",
        }
    }

    /// The value of `{ext}`: the extension of the archive, without the dot. A bare
    /// executable has none.
    #[must_use]
    pub fn ext(self) -> Option<&'static str> {
        match self {
            Self::TarGz | Self::TarXz | Self::Zip => Some(self.id()),
            Self::None => None,
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        [Self::TarGz, Self::TarXz, Self::Zip, Self::None]
            .into_iter()
            .find(|archive| archive.id() == text)
    }
}

/// How a download is verified. This crate checks that the section is well formed; it
/// verifies nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct Verify {
    /// A file of checksums published with the release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksums: Option<Checksums>,
    /// A signature or an attestation published with the release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<Provenance>,
}

/// A file of checksums.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct Checksums {
    /// Where the file is, `https://` only, `{version}` is the only placeholder.
    pub url: String,
    /// How the file is written.
    pub format: ChecksumFormat,
}

/// The format of a file of checksums.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ChecksumFormat {
    /// The output of `sha256sum`: a digest, a space, a file name.
    #[serde(rename = "sha256sum")]
    Sha256sum,
}

/// What proves where a release comes from, by `kind`. Only a GitHub attestation has keys
/// in this schema; the keys of the other kinds come with the mission that verifies them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Provenance {
    /// A GitHub artifact attestation (SLSA provenance).
    GithubAttestation {
        /// `owner/name`, the repository that built the release.
        repo: String,
        /// The workflow that must have signed it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        signer_workflow: Option<String>,
    },
    /// A Sigstore bundle.
    Sigstore {},
    /// A minisign signature.
    Minisign {},
    /// A PGP signature of the checksums file.
    PgpChecksums {},
}

/// A platform: an operating system, an architecture and, on Linux, a libc.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub enum Platform {
    #[serde(rename = "darwin-arm64")]
    DarwinArm64,
    #[serde(rename = "darwin-x64")]
    DarwinX64,
    #[serde(rename = "linux-x64-gnu")]
    LinuxX64Gnu,
    #[serde(rename = "linux-x64-musl")]
    LinuxX64Musl,
    #[serde(rename = "linux-arm64-gnu")]
    LinuxArm64Gnu,
    #[serde(rename = "linux-arm64-musl")]
    LinuxArm64Musl,
    #[serde(rename = "windows-x64")]
    WindowsX64,
    #[serde(rename = "windows-arm64")]
    WindowsArm64,
    /// Either libc: a static build, or one that runs on both.
    #[serde(rename = "linux-x64")]
    LinuxX64,
    /// Either libc.
    #[serde(rename = "linux-arm64")]
    LinuxArm64,
}

impl Platform {
    /// Every platform id, the eight concrete ones first.
    pub const ALL: [Platform; 10] = [
        Self::DarwinArm64,
        Self::DarwinX64,
        Self::LinuxX64Gnu,
        Self::LinuxX64Musl,
        Self::LinuxArm64Gnu,
        Self::LinuxArm64Musl,
        Self::WindowsX64,
        Self::WindowsArm64,
        Self::LinuxX64,
        Self::LinuxArm64,
    ];

    /// The id used in manifests and locks.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::DarwinArm64 => "darwin-arm64",
            Self::DarwinX64 => "darwin-x64",
            Self::LinuxX64Gnu => "linux-x64-gnu",
            Self::LinuxX64Musl => "linux-x64-musl",
            Self::LinuxArm64Gnu => "linux-arm64-gnu",
            Self::LinuxArm64Musl => "linux-arm64-musl",
            Self::WindowsX64 => "windows-x64",
            Self::WindowsArm64 => "windows-arm64",
            Self::LinuxX64 => "linux-x64",
            Self::LinuxArm64 => "linux-arm64",
        }
    }

    /// The platform of an id, if it is one.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|platform| platform.id() == id)
    }

    /// `darwin`, `linux` or `windows`.
    #[must_use]
    pub fn os(self) -> &'static str {
        match self {
            Self::DarwinArm64 | Self::DarwinX64 => "darwin",
            Self::LinuxX64Gnu
            | Self::LinuxX64Musl
            | Self::LinuxArm64Gnu
            | Self::LinuxArm64Musl
            | Self::LinuxX64
            | Self::LinuxArm64 => "linux",
            Self::WindowsX64 | Self::WindowsArm64 => "windows",
        }
    }

    /// `arm64` or `x64`.
    #[must_use]
    pub fn arch(self) -> &'static str {
        match self {
            Self::DarwinArm64
            | Self::LinuxArm64Gnu
            | Self::LinuxArm64Musl
            | Self::WindowsArm64
            | Self::LinuxArm64 => "arm64",
            Self::DarwinX64
            | Self::LinuxX64Gnu
            | Self::LinuxX64Musl
            | Self::WindowsX64
            | Self::LinuxX64 => "x64",
        }
    }

    /// `gnu` or `musl`; none where there is no libc to name (macOS, Windows) or where it
    /// is either (`linux-x64`, `linux-arm64`).
    #[must_use]
    pub fn libc(self) -> Option<&'static str> {
        match self {
            Self::LinuxX64Gnu | Self::LinuxArm64Gnu => Some("gnu"),
            Self::LinuxX64Musl | Self::LinuxArm64Musl => Some("musl"),
            Self::DarwinArm64
            | Self::DarwinX64
            | Self::WindowsX64
            | Self::WindowsArm64
            | Self::LinuxX64
            | Self::LinuxArm64 => None,
        }
    }

    /// The platform this program was built for, when it is one of the eight concrete ones:
    /// the one `codebase setup` installs for by default.
    #[must_use]
    pub fn current() -> Option<Self> {
        let (os, arch, musl) = (
            std::env::consts::OS,
            std::env::consts::ARCH,
            cfg!(target_env = "musl"),
        );
        match (os, arch, musl) {
            ("macos", "aarch64", _) => Some(Self::DarwinArm64),
            ("macos", "x86_64", _) => Some(Self::DarwinX64),
            ("linux", "x86_64", false) => Some(Self::LinuxX64Gnu),
            ("linux", "x86_64", true) => Some(Self::LinuxX64Musl),
            ("linux", "aarch64", false) => Some(Self::LinuxArm64Gnu),
            ("linux", "aarch64", true) => Some(Self::LinuxArm64Musl),
            ("windows", "x86_64", _) => Some(Self::WindowsX64),
            ("windows", "aarch64", _) => Some(Self::WindowsArm64),
            _ => None,
        }
    }
}

/// The artifact a platform downloads for one version, every placeholder filled in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ResolvedArtifact {
    pub url: String,
    pub archive: Archive,
    pub bin_path: String,
}
