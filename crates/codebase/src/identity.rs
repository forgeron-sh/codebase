//! `codebase exec --print-identity` (MIS-0023): the toolchain identity of the repository, from
//! `codebase_store::identity`. This module reads the native files the contract names; the
//! store reads its markers. Nothing is run.

use std::fs;
use std::path::{Component, Path};
use std::process::ExitCode;

use codebase_contract::{Contract, ToolchainEntry};
use codebase_store::{Identity, IdentityTool, NativeFile, identity};
use codebase_tools::{Diagnostic, Platform, native_file};

use crate::exec::{Tool, store_diagnostic};
use crate::tool_common::Loaded;

/// The entries of the contract read `from` a native file: the entry and the `from` value.
fn native_entries(contract: &Contract) -> Vec<(String, String)> {
    let Some(toolchain) = &contract.toolchain else {
        return Vec::new();
    };
    let named = [
        ("node", &toolchain.node),
        ("bun", &toolchain.bun),
        ("rust", &toolchain.rust),
        ("go", &toolchain.go),
        ("python", &toolchain.python),
    ];
    let mut out = Vec::new();
    for (name, entry) in named {
        if let Some(ToolchainEntry::Spec(spec)) = entry
            && let Some(from) = &spec.from
        {
            out.push((name.to_owned(), from.clone()));
        }
    }
    for (name, entry) in &toolchain.tools {
        match entry {
            ToolchainEntry::Spec(spec) => {
                if let Some(from) = &spec.from {
                    out.push((name.clone(), from.clone()));
                }
            }
            ToolchainEntry::Version(_) => {}
        }
    }
    out
}

/// The bytes of the file of `from`, read relative to the root of the repository; a path that
/// leaves it, or is absolute, is not read.
fn read_native(from: &str) -> Result<Vec<u8>, String> {
    let file = native_file(from);
    let path = Path::new(file);
    let inside = !file.is_empty()
        && !file.contains('\\')
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)));
    if !inside {
        return Err("it is not a relative path inside the repository".to_owned());
    }
    fs::read(path).map_err(|error| error.to_string())
}

/// The identity of the tools and native files of the repository, for `platform`. The one
/// function `exec --print-identity` and the task key (MIS-0054) both call.
pub(crate) fn compute(
    loaded: &Loaded,
    tools: &[Tool],
    home: &Path,
    platform: Platform,
) -> Result<Identity, Vec<Diagnostic>> {
    let inputs: Vec<IdentityTool<'_>> = tools
        .iter()
        .map(|tool| IdentityTool {
            version: &tool.version,
            manifest: &tool.read.manifest,
            entry: tool.entry.as_ref(),
        })
        .collect();
    let entries = native_entries(&loaded.merged);
    let read: Vec<Result<Vec<u8>, String>> =
        entries.iter().map(|(_, from)| read_native(from)).collect();
    let native: Vec<NativeFile<'_>> = entries
        .iter()
        .zip(&read)
        .map(|((entry, from), bytes)| NativeFile {
            entry,
            from,
            bytes: bytes.as_deref().map_err(String::as_str),
        })
        .collect();
    identity(&inputs, &native, home, platform)
        .map_err(|errors| errors.iter().map(store_diagnostic).collect::<Vec<_>>())
}

/// Prints the identity: its text, then `identity <hash>`.
pub(crate) fn print(
    loaded: &Loaded,
    tools: &[Tool],
    home: &Path,
    platform: Platform,
) -> Result<ExitCode, Vec<Diagnostic>> {
    let identity = compute(loaded, tools, home, platform)?;
    print!("{}", identity.text);
    println!("identity {}", identity.hash);
    Ok(ExitCode::SUCCESS)
}
