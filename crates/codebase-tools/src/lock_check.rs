//! What is wrong with the tool entries of a lock, as functions over the lock, the manifests
//! and the contract. No file is read: the caller gives what it read.

use std::collections::BTreeMap;

use crate::diagnostic::{Diagnostic, codes};
use crate::lock::{LOCK_FILE, Line, LockedPlatform, LockedTool, VERIFIED_KINDS};
use crate::model::{Manifest, Platform};

/// The platforms a lock records when the contract does not say: the five common ones
/// (design/05 section 5, rule 1).
pub const DEFAULT_PLATFORMS: [Platform; 5] = [
    Platform::DarwinArm64,
    Platform::DarwinX64,
    Platform::LinuxX64Gnu,
    Platform::LinuxArm64Gnu,
    Platform::WindowsX64,
];

/// A manifest and the digest of its bytes, as the caller read them.
#[derive(Clone, Copy, Debug)]
pub struct ManifestRef<'a> {
    pub manifest: &'a Manifest,
    /// `sha256:<hex>`, from [`crate::manifest_digest`].
    pub digest: &'a str,
}

/// The problems of the entries themselves: an unknown platform id, a bad `sha256` or
/// `manifest`, a URL that is not `https://`, a duplicated tool, a version that is not exact,
/// an empty or ill-formed `verified`. In the order of the file.
#[must_use]
pub fn check_lock(tools: &[LockedTool]) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for tool in tools {
        let name = tool.name.as_str();
        let at = format!("tool[{name}]");
        if seen.contains(&name) {
            out.push(diagnostic(
                codes::LOCK_DUPLICATE_TOOL,
                &at,
                tool.at.name,
                format!("`{name}` is listed twice in the lock"),
                "a tool has one entry: two would say two different things about one tool",
                "remove one of the entries, then run `codebase tool add` to write it again",
            ));
        }
        seen.push(name);
        if !is_exact_version(&tool.version) {
            out.push(diagnostic(
                codes::LOCK_VERSION,
                &format!("{at}.version"),
                tool.at.version,
                format!(
                    "the version of `{name}` is `{}`, which is not an exact version",
                    tool.version
                ),
                "the lock records the exact version that was resolved, never a range or an alias (design/05 section 4)",
                format!("run `codebase tool add {name}@<version>` to lock an exact version"),
            ));
        }
        if !is_digest(&tool.manifest) {
            out.push(diagnostic(
                codes::LOCK_BAD_HASH,
                &format!("{at}.manifest"),
                tool.at.manifest,
                format!(
                    "the manifest hash of `{name}` is `{}`, not `sha256:` and 64 lowercase hex digits",
                    tool.manifest
                ),
                "the hash of the manifest makes a changed manifest visible (design/05 section 5)",
                format!("run `codebase tool add {name}` to write the entry again"),
            ));
        }
        for platform in &tool.platforms {
            platform_problems(&mut out, tool, platform);
        }
    }
    out.sort_by_key(|d| d.line);
    out
}

fn diagnostic(
    code: &'static str,
    key: &str,
    line: Line,
    what: String,
    why: &str,
    fix: impl Into<String>,
) -> Diagnostic {
    Diagnostic::new(code, what, why, fix, LOCK_FILE, key, line.0)
}

fn is_digest(text: &str) -> bool {
    text.strip_prefix("sha256:").is_some_and(is_hex64)
}

fn is_hex64(text: &str) -> bool {
    text.len() == 64
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// An exact version: starts with a digit, no range operator, no wildcard, no alias. The test
/// the lock applies to its versions, and `codebase tool add` to the version it is given.
#[must_use]
pub fn is_exact_version(text: &str) -> bool {
    text.chars().next().is_some_and(|c| c.is_ascii_digit())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'))
        && !text.split('.').any(|part| part.eq_ignore_ascii_case("x"))
}

/// `tofu`, or `<kind>:<detail>` with a known kind and a detail.
fn is_verified_shape(text: &str) -> bool {
    if text == "tofu" {
        return true;
    }
    match text.split_once(':') {
        Some((kind, detail)) => {
            VERIFIED_KINDS.contains(&kind)
                && !detail.is_empty()
                && !detail.chars().any(|c| c.is_whitespace() || c.is_control())
        }
        None => false,
    }
}

fn platform_problems(out: &mut Vec<Diagnostic>, tool: &LockedTool, platform: &LockedPlatform) {
    let name = tool.name.as_str();
    let id = platform.id.as_str();
    let at = format!("tool[{name}].platform.{id}");
    if Platform::from_id(id).is_none() {
        out.push(diagnostic(
            codes::LOCK_UNKNOWN_PLATFORM,
            &at,
            platform.at.table,
            format!("`{id}` of `{name}` is not a platform id"),
            "a lock records the platforms of the platform list, nothing else",
            format!("use one of {}", platform_list()),
        ));
    }
    if !is_hex64(&platform.sha256) {
        out.push(diagnostic(
            codes::LOCK_BAD_HASH,
            &format!("{at}.sha256"),
            platform.at.sha256,
            format!(
                "the sha256 of `{name}` on `{id}` is `{}`, not 64 lowercase hex digits",
                platform.sha256
            ),
            "an install verifies the download against this hash, always (design/05 section 5, rule 2)",
            format!("run `codebase tool add {name}` to write the entry again"),
        ));
    }
    if !(platform.url.starts_with("https://") && platform.url.len() > "https://".len()) {
        out.push(diagnostic(
            codes::LOCK_INSECURE_URL,
            &format!("{at}.url"),
            platform.at.url,
            format!(
                "the URL of `{name}` on `{id}` is `{}`, not an https URL",
                platform.url
            ),
            "a tool is only ever downloaded over https",
            "use an `https://` URL",
        ));
    }
    if platform.verified.is_empty() {
        out.push(diagnostic(
            codes::LOCK_VERIFIED_EMPTY,
            &format!("{at}.verified"),
            platform.at.verified,
            format!("`verified` of `{name}` on `{id}` is empty"),
            "an entry says how it was verified, `tofu` when nothing else could be (design/05 section 5, rule 3)",
            "write `verified = [\"tofu\"]` for trust on first use, or the methods that were used",
        ));
    }
    for (index, value) in platform.verified.iter().enumerate() {
        if !is_verified_shape(value) {
            out.push(diagnostic(
                codes::LOCK_VERIFIED_SHAPE,
                &format!("{at}.verified[{index}]"),
                platform.at.verified,
                format!("`{value}` of `{name}` on `{id}` is not `tofu` or `<kind>:<detail>`"),
                format!(
                    "a verification is `tofu`, or a kind ({}) and its detail",
                    kinds()
                )
                .as_str(),
                "write, for example, `checksums:pgp:acme-release-keys` or `attestation:github:acme/acme-scan`",
            ));
        }
    }
}

fn platform_list() -> String {
    Platform::ALL
        .iter()
        .map(|platform| format!("`{}`", platform.id()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn kinds() -> String {
    VERIFIED_KINDS
        .iter()
        .map(|kind| format!("`{kind}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The problems that need the manifests, by tool name: a changed manifest, a platform of
/// `platforms` the manifest lists and the lock lacks, a URL that is not the manifest's.
/// A tool with no manifest in `manifests` is not looked at.
#[must_use]
pub fn check_manifests(
    tools: &[LockedTool],
    manifests: &BTreeMap<String, ManifestRef<'_>>,
    platforms: &[Platform],
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for tool in tools {
        let Some(known) = manifests.get(&tool.name) else {
            continue;
        };
        let name = tool.name.as_str();
        let at = format!("tool[{name}]");
        if known.digest != tool.manifest {
            out.push(diagnostic(
                codes::LOCK_MANIFEST_CHANGED,
                &format!("{at}.manifest"),
                tool.at.manifest,
                format!("the manifest of `{name}` is not the one its lock entry was made from"),
                "the lock records the hash of the manifest it was made from, so that a changed manifest is visible (design/05 section 5)",
                format!("review the change of the manifest, then run `codebase tool add {name}` to lock it again"),
            ));
        }
        for platform in platforms {
            let id = platform.id();
            let listed = matches!(
                known.manifest.artifact(*platform, &tool.version),
                Ok(Some(_))
            );
            if listed && tool.platform(id).is_none() {
                out.push(diagnostic(
                    codes::LOCK_PLATFORM_MISSING,
                    &format!("{at}.platform.{id}"),
                    tool.at.table,
                    format!(
                        "the lock has no entry of `{name}` for `{id}`, which the manifest lists and the contract names"
                    ),
                    "the lock records every platform the repository declares, so that CI on another system verifies what a developer locked (design/05 section 5, rule 1)",
                    format!("run `codebase tool add {name}` to lock the platform, or leave `{id}` out of `[toolchain] platforms`"),
                ));
            }
        }
        for locked in &tool.platforms {
            let Some(platform) = Platform::from_id(&locked.id) else {
                continue;
            };
            let key = format!("{at}.platform.{}.url", locked.id);
            match known.manifest.artifact(platform, &tool.version) {
                Ok(Some(resolved)) if resolved.url != locked.url => {
                    out.push(diagnostic(
                        codes::LOCK_URL_MISMATCH,
                        &key,
                        locked.at.url,
                        format!(
                            "the locked URL of `{name}` on `{}` is `{}`, the manifest gives `{}`",
                            locked.id, locked.url, resolved.url
                        ),
                        "an entry is made from the manifest: a URL the manifest does not give is a hand edit or a stale entry",
                        format!("run `codebase tool add {name}` to lock the tool again"),
                    ));
                }
                Ok(None) => out.push(diagnostic(
                    codes::LOCK_URL_MISMATCH,
                    &key,
                    locked.at.url,
                    format!(
                        "the lock has `{}` for `{name}`, and the manifest has no artifact for it",
                        locked.id
                    ),
                    "an entry is made from the manifest: it has none for a platform the manifest does not list",
                    format!("remove the platform from the entry, or run `codebase tool add {name}` to lock the tool again"),
                )),
                Ok(Some(_)) | Err(_) => {}
            }
        }
    }
    out.sort_by_key(|d| d.line);
    out
}

/// The problems between the lock and the contract. `contract` is name to exact version
/// of `[toolchain.tools]`: a tool with no entry of that version in the lock, and an entry of
/// a tool the contract no longer lists.
#[must_use]
pub fn check_contract(
    tools: &[LockedTool],
    contract: &BTreeMap<String, String>,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (name, version) in contract {
        let entries: Vec<&LockedTool> = tools.iter().filter(|tool| &tool.name == name).collect();
        if entries.iter().any(|tool| &tool.version == version) {
            continue;
        }
        let at = format!("tool[{name}]");
        let fix = format!("run `codebase tool add {name}` to lock `{version}`");
        let why = "every tool of `[toolchain.tools]` is locked at its exact version, so that an install verifies what it downloads (design/05 section 5)";
        match entries.first() {
            None => out.push(diagnostic(
                codes::LOCK_TOOL_MISSING,
                &at,
                Line::default(),
                format!(
                    "the contract lists `{name}` at `{version}` and the lock has no entry for it"
                ),
                why,
                fix,
            )),
            Some(entry) => out.push(diagnostic(
                codes::LOCK_TOOL_MISSING,
                &at,
                entry.at.table,
                format!(
                    "the contract lists `{name}` at `{version}` and the lock has it at `{}`",
                    entry.version
                ),
                why,
                fix,
            )),
        }
    }
    for tool in tools {
        if !contract.contains_key(&tool.name) {
            let name = tool.name.as_str();
            out.push(diagnostic(
                codes::LOCK_TOOL_UNLISTED,
                &format!("tool[{name}]"),
                tool.at.table,
                format!("the lock has an entry for `{name}`, which the contract no longer lists"),
                "the lock holds the tools of the contract and no other",
                "run `codebase tool add` to lock the tools of the contract, or remove the entry",
            ));
        }
    }
    out.sort_by_key(|d| d.line);
    out
}

/// One diagnostic for every entry that is `verified = ["tofu"]`.
#[must_use]
pub fn tofu_entries(tools: &[LockedTool]) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for tool in tools {
        for platform in &tool.platforms {
            if platform.verified == ["tofu"] {
                let (name, id) = (tool.name.as_str(), platform.id.as_str());
                out.push(diagnostic(
                    codes::LOCK_TOFU,
                    &format!("tool[{name}].platform.{id}.verified"),
                    platform.at.verified,
                    format!("`{name}` on `{id}` is verified by trust on first use only"),
                    "nothing signed this release, so the first download was trusted: the lock is what later installs are checked against (design/05 section 5, rule 3)",
                    "check the hash against the vendor's page and review the entry, or lock a release that has a signature or an attestation",
                ));
            }
        }
    }
    out
}

/// The check of `codebase install --frozen` (design/05 section 5, rule 5): every tool of
/// `contract` has an entry for `platform` at the contract's version.
///
/// # Errors
///
/// What is missing, one diagnostic per tool, each naming the tool and the platform.
pub fn frozen(
    tools: &[LockedTool],
    contract: &BTreeMap<String, String>,
    platform: Platform,
) -> Result<(), Vec<Diagnostic>> {
    let id = platform.id();
    let why = "`--frozen` installs from the lock and changes nothing: what the lock lacks is an error, not something to resolve (design/05 section 5, rule 5)";
    let fix = "run `codebase tool add` on a machine that may change the lock, and commit it";
    let mut out = Vec::new();
    for (name, version) in contract {
        let entries: Vec<&LockedTool> = tools.iter().filter(|tool| &tool.name == name).collect();
        let at = format!("tool[{name}]");
        let Some(entry) = entries.iter().find(|tool| &tool.version == version) else {
            match entries.first() {
                None => out.push(diagnostic(
                    codes::FROZEN,
                    &at,
                    Line::default(),
                    format!("the lock has no entry of `{name}` at `{version}`"),
                    why,
                    fix,
                )),
                Some(other) => out.push(diagnostic(
                    codes::FROZEN,
                    &at,
                    other.at.table,
                    format!(
                        "the lock has `{name}` at `{}`, the contract wants `{version}`",
                        other.version
                    ),
                    why,
                    fix,
                )),
            }
            continue;
        };
        if entry.platform(id).is_none() {
            out.push(diagnostic(
                codes::FROZEN,
                &format!("{at}.platform.{id}"),
                entry.at.table,
                format!("the lock has no entry of `{name}` for `{id}`"),
                why,
                fix,
            ));
        }
    }
    if out.is_empty() { Ok(()) } else { Err(out) }
}
