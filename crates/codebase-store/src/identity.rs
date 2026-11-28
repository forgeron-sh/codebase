//! The toolchain identity (design/05 section 6, MIS-0023): an exact, stable text naming the
//! toolchain that is on the PATH `codebase exec` builds, and a hash of it, the input the task
//! engine will put in cache keys. It is a pure read: the markers of the store, and the native
//! files whose bytes the caller read. Nothing is executed.
//!
//! ```text
//! codebase-identity/1
//! platform linux-x64-gnu
//! tool acme 1.0.0 linux-x64-gnu sha256:<sha256 of its archive>
//! from rust rust-toolchain.toml channel=1.93.0 sha256:<sha256 of the file>
//! ```
//!
//! One line per tool of `[toolchain.tools]` and per entry read `from` a native file, sorted;
//! LF line ends, no absolute path, no time. The hash is `sha256:` and the SHA-256 of the text.

use std::path::Path;

use codebase_tools::{
    LockedPlatform, Manifest, Platform, manifest_digest, native_file, native_pin,
};

use crate::error::StoreError;
use crate::exec_codes;
use crate::install::{installed_archive, locate};

/// The first line of the text: the format, which changes when a line changes meaning.
pub const IDENTITY_FORMAT: &str = "codebase-identity/1";

/// A tool of `[toolchain.tools]`, with its exact version, manifest and lock entry for the
/// platform (`None` when the lock has none).
#[derive(Clone, Copy, Debug)]
pub struct IdentityTool<'a> {
    pub version: &'a str,
    pub manifest: &'a Manifest,
    pub entry: Option<&'a LockedPlatform>,
}

/// A toolchain entry read `from` a native file: the entry (`rust`, `go`, or a tool's name),
/// the `from` value as the contract writes it, and the bytes of its file, or why they could
/// not be read.
#[derive(Clone, Copy, Debug)]
pub struct NativeFile<'a> {
    pub entry: &'a str,
    pub from: &'a str,
    pub bytes: Result<&'a [u8], &'a str>,
}

/// The identity: its text and the hash of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub text: String,
    /// `sha256:<hex>` of `text`.
    pub hash: String,
}

/// The identity of the tools and native files given, for `platform`, from the store at `home`.
///
/// # Errors
///
/// Every problem found: a tool that is not installed (the codes of [`locate`]), a tree whose
/// marker is not the SHA-256 of the lock entry, or a tool the lock has no entry of
/// ([`exec_codes::TREE_NOT_LOCKED`]), a native file that cannot be read or holds no pin
/// ([`exec_codes::NATIVE_PIN`]).
pub fn identity(
    tools: &[IdentityTool<'_>],
    native: &[NativeFile<'_>],
    home: &Path,
    platform: Platform,
) -> Result<Identity, Vec<StoreError>> {
    let id = platform.id();
    let mut lines = Vec::new();
    let mut problems = Vec::new();
    for tool in tools {
        match tool_line(tool, home, platform) {
            Ok(line) => lines.push(line),
            Err(error) => problems.push(error),
        }
    }
    let mut from_lines = Vec::new();
    for file in native {
        match native_line(file) {
            Ok(line) => from_lines.push(line),
            Err(error) => problems.push(error),
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    lines.sort();
    from_lines.sort();
    let mut text = format!("{IDENTITY_FORMAT}\nplatform {id}\n");
    for line in lines.iter().chain(&from_lines) {
        text.push_str(line);
        text.push('\n');
    }
    let hash = manifest_digest(text.as_bytes());
    Ok(Identity { text, hash })
}

fn tool_line(
    tool: &IdentityTool<'_>,
    home: &Path,
    platform: Platform,
) -> Result<String, StoreError> {
    let name = tool.manifest.name.as_str();
    let id = platform.id();
    locate(home, name, tool.version, platform, tool.manifest)?;
    let found = installed_archive(home, name, tool.version, platform)?.unwrap_or_default();
    let place = format!("tools/{name}/{}/{id}", tool.version);
    let Some(entry) = tool.entry else {
        return Err(StoreError::new(
            exec_codes::TREE_NOT_LOCKED,
            format!(
                "the lock has no entry of `{name}` at `{}` for `{id}` to check its tree against",
                tool.version
            ),
            "the identity names the archive of the lock that is installed",
            "run `codebase setup`",
            place,
            name,
        ));
    };
    if entry.sha256 != found {
        return Err(StoreError::new(
            exec_codes::TREE_NOT_LOCKED,
            format!(
                "the tree of `{name}` {} for `{id}` is from the archive {found}, the lock says {}",
                tool.version, entry.sha256
            ),
            "the identity names the archive of the lock that is installed: the marker of a tree holds the SHA-256 of its archive",
            "run `codebase setup`, which installs the archive of the lock",
            place,
            name,
        ));
    }
    Ok(format!("tool {name} {} {id} sha256:{found}", tool.version))
}

fn native_line(file: &NativeFile<'_>) -> Result<String, StoreError> {
    let shown = native_file(file.from);
    let refused = |what: String| {
        StoreError::new(
            exec_codes::NATIVE_PIN,
            what,
            "an entry read `from` a native file is named in the identity by the pin the file holds and the hash of its bytes",
            format!(
                "write the pin in `{shown}`, or change `from` of `{}` in codebase.toml",
                file.entry
            ),
            shown,
            file.entry,
        )
    };
    let bytes = file.bytes.map_err(|why| {
        refused(format!(
            "cannot read `{shown}`, which `{}` is read from: {why}",
            file.entry
        ))
    })?;
    // A checkout with `core.autocrlf=true` writes CRLF: the identity of a commit is the same
    // on every system.
    let bytes = crlf_to_lf(bytes);
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| refused(format!("`{shown}` is not valid UTF-8")))?;
    let pin = native_pin(file.from, text).ok_or_else(|| {
        refused(format!(
            "`{shown}` holds no pin of `{}` that can be read",
            file.entry
        ))
    })?;
    if file
        .entry
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
        || file
            .from
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(refused(format!(
            "`{}` cannot be named on one line of the identity",
            file.from
        )));
    }
    Ok(format!(
        "from {} {} {}={} {}",
        file.entry,
        file.from,
        pin.key,
        pin.value,
        manifest_digest(&bytes)
    ))
}

/// The bytes with every CRLF made LF.
fn crlf_to_lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut iter = bytes.iter().peekable();
    while let Some(&byte) = iter.next() {
        if byte == b'\r' && iter.peek() == Some(&&b'\n') {
            continue;
        }
        out.push(byte);
    }
    out
}
