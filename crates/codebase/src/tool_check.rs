//! The tool entries of `codebase.lock` in `codebase check` (MIS-0019, design/05 section 5).
//!
//! The checks themselves are pure functions of `codebase-tools`; this module reads what they
//! need (the lock, the manifests of `tools/`) and turns their diagnostics into findings of one
//! rule, `tool-lock`. A repository with no `[toolchain.tools]` and no `[[tool]]` entry is not
//! looked at.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use codebase_contract::{Contract, Severity, ToolchainEntry};
use codebase_model::Finding;
use codebase_tools::{
    DEFAULT_PLATFORMS, Diagnostic, LOCK_FILE, LockedTool, Manifest, ManifestRef, Platform,
    check_contract, check_lock, check_manifests, codes, manifest_digest, parse, parse_lock,
    tofu_entries,
};

/// The id of the rule the findings belong to.
const RULE: &str = "tool-lock";

/// Where the manifests of the tools of the repository are, as `tools/<name>.toml`.
pub(crate) const MANIFESTS: &str = "tools";

fn finding(diagnostic: &Diagnostic, severity: Severity) -> Finding {
    Finding::new(
        RULE,
        diagnostic.code,
        severity,
        diagnostic.what.as_str(),
        diagnostic.why.as_str(),
        diagnostic.fix.as_str(),
    )
    .at(&diagnostic.manifest, diagnostic.line)
}

/// The tools of `[toolchain.tools]` that a manifest and the lock describe, by exact version.
/// A tool read `from` a native file, or installed by another `source` or `manager`, is not one:
/// it has no entry in the lock.
pub(crate) fn contract_tools(contract: &Contract) -> BTreeMap<String, String> {
    let mut tools = BTreeMap::new();
    let Some(toolchain) = &contract.toolchain else {
        return tools;
    };
    for (name, entry) in &toolchain.tools {
        match entry {
            ToolchainEntry::Version(version) => {
                tools.insert(name.clone(), version.clone());
            }
            ToolchainEntry::Spec(spec) => {
                if spec.from.is_none()
                    && spec.source.is_none()
                    && spec.manager.is_none()
                    && let Some(version) = &spec.version
                {
                    tools.insert(name.clone(), version.clone());
                }
            }
        }
    }
    tools
}

/// The platforms the lock records for the tools: `[toolchain] platforms`, or the default ones.
pub(crate) fn contract_platforms(contract: &Contract) -> Vec<Platform> {
    match &contract.toolchain {
        Some(toolchain) if !toolchain.platforms.is_empty() => toolchain
            .platforms
            .iter()
            .filter_map(|id| Platform::from_id(id))
            .collect(),
        Some(_) | None => DEFAULT_PLATFORMS.to_vec(),
    }
}

/// A name that is a plain file name: it is put in a path, so nothing else is read.
pub(crate) fn is_plain(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// A manifest of `tools/`, parsed, with the hash of its bytes.
struct Read {
    manifest: Manifest,
    digest: String,
}

/// The manifests of the locked tools that the repository holds, and the findings of the ones
/// that are not valid.
fn manifests(root: &Path, tools: &[LockedTool]) -> (BTreeMap<String, Read>, Vec<Finding>) {
    let mut found = BTreeMap::new();
    let mut problems = Vec::new();
    for tool in tools {
        if !is_plain(&tool.name) || found.contains_key(&tool.name) {
            continue;
        }
        let path = format!("{MANIFESTS}/{}.toml", tool.name);
        let Ok(bytes) = fs::read(root.join(&path)) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        match parse(&path, &text) {
            Ok(manifest) => {
                found.insert(
                    tool.name.clone(),
                    Read {
                        manifest,
                        digest: manifest_digest(&bytes),
                    },
                );
            }
            Err(diagnostics) => {
                problems.extend(
                    diagnostics
                        .iter()
                        .map(|diagnostic| finding(diagnostic, Severity::Error)),
                );
            }
        }
    }
    (found, problems)
}

/// The findings about the tools of the repository at `root`, or `None` when it has none.
pub(crate) fn findings(root: &Path, contract: &Contract) -> Option<Vec<Finding>> {
    let wanted = contract_tools(contract);
    let has_table = contract
        .toolchain
        .as_ref()
        .is_some_and(|toolchain| !toolchain.tools.is_empty());
    let text = match fs::read_to_string(root.join(LOCK_FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => {
            let diagnostic = Diagnostic::new(
                codes::LOCK_UNREADABLE,
                format!("cannot read `{LOCK_FILE}`: {error}"),
                "the tool entries of the lock are what an install verifies against",
                "check the permissions of the file",
                LOCK_FILE,
                "",
                None,
            );
            return Some(vec![finding(&diagnostic, Severity::Error)]);
        }
    };
    let tools = match parse_lock(&text) {
        Ok(tools) => tools,
        Err(diagnostics) => {
            return Some(
                diagnostics
                    .iter()
                    .map(|diagnostic| finding(diagnostic, Severity::Error))
                    .collect(),
            );
        }
    };
    if !has_table && tools.is_empty() {
        return None;
    }

    let (read, mut out) = manifests(root, &tools);
    let refs: BTreeMap<String, ManifestRef<'_>> = read
        .iter()
        .map(|(name, one)| {
            (
                name.clone(),
                ManifestRef {
                    manifest: &one.manifest,
                    digest: &one.digest,
                },
            )
        })
        .collect();
    let platforms = contract_platforms(contract);

    let errors = check_lock(&tools)
        .into_iter()
        .chain(check_manifests(&tools, &refs, &platforms))
        .chain(check_contract(&tools, &wanted));
    out.extend(errors.map(|diagnostic| finding(&diagnostic, Severity::Error)));
    // Trust on first use is worth knowing about; a layer or the repository may forbid it.
    let tofu = if contract.allow_tofu() {
        Severity::Info
    } else {
        Severity::Error
    };
    out.extend(
        tofu_entries(&tools)
            .iter()
            .map(|diagnostic| finding(diagnostic, tofu)),
    );
    Some(out)
}
