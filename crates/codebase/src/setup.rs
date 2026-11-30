//! `codebase setup`, and `codebase install` with the same flags (design/05 sections 5, 7 and 8,
//! MIS-0022): installs every tool of `[toolchain.tools]` into the store, for the platform of the
//! machine or the one `--platform` names, from the lock.
//!
//! Every install verifies the download against the SHA-256 of the lock (`codebase_store::install`).
//! A tool or a platform the lock lacks is locked first, as `codebase tool add` would, and the
//! lock is written; every such tool is checked before the first download, and an artifact that
//! cannot be extracted is refused as `tool add` refuses it (MIS-0031). With `--frozen` a missing
//! entry is an error instead, and the lock is never written: the only requests are the
//! downloads of the URLs of the lock. Nothing asks a question.

use std::path::Path;
use std::process::ExitCode;

use codebase_store::{Outcome, codes as store_codes, home_from_env, install};
use codebase_template::{Lock, write_atomic};
use codebase_tools::{LOCK_FILE, LockedTool, Platform, codes as tool_codes, frozen};

use crate::tool_add::{lock_platforms, print_locked};
use crate::tool_check::{contract_platforms, contract_tools};
use crate::tool_common::{
    Read, load_contract, load_lock, problem, read_manifest, report, tofu_refused, transport,
    unextractable,
};
use crate::workspace::EXIT_ENVIRONMENT;

/// What the command line asked for.
pub(crate) struct Options {
    /// Never write the lock: what it lacks is an error.
    pub(crate) frozen: bool,
    /// No network: install from the kept downloads only.
    pub(crate) offline: bool,
    /// Another platform than the machine's.
    pub(crate) platform: Option<Platform>,
}

/// `codebase setup`.
pub(crate) fn run(options: &Options) -> ExitCode {
    match setup(options) {
        Ok(code) | Err(code) => code,
    }
}

const TOFU_INFO: &str = "the lock entry was trusted on first use: nothing signed the release, only its SHA-256 in the lock is checked";

fn setup(options: &Options) -> Result<ExitCode, ExitCode> {
    let loaded = load_contract()?;
    let wanted = contract_tools(&loaded.merged);
    let Some(platform) = options.platform.or_else(Platform::current) else {
        return Err(ExitCode::from(report(&[problem(
            store_codes::UNKNOWN_PLATFORM,
            format!(
                "this machine ({} {}) is not one of the platforms of the tools",
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
            "a tool is installed from the artifact its manifest lists for a platform",
            "pass `--platform <id>` with the platform whose artifacts run here",
            LOCK_FILE,
            "",
        )])));
    };
    let id = platform.id();
    let lock = load_lock()?;
    if wanted.is_empty() {
        println!("no tool in `[toolchain.tools]`: nothing to install");
        return Ok(ExitCode::SUCCESS);
    }
    let mut tools: Vec<LockedTool> = lock
        .as_ref()
        .map(|(_, lock)| lock.tools.clone())
        .unwrap_or_default();

    if options.frozen
        && let Err(mut diagnostics) = frozen(&tools, &wanted, platform)
    {
        // A tool missing at its version is missing for every platform: say which one this is.
        for diagnostic in &mut diagnostics {
            if !diagnostic.what.contains(&format!("`{id}`")) {
                diagnostic.what = format!("{} (platform `{id}`)", diagnostic.what);
            }
        }
        let code = report(&diagnostics);
        eprintln!(
            "error: `--frozen` installs from {LOCK_FILE} as it is: nothing was installed, and {LOCK_FILE} was not written"
        );
        return Err(ExitCode::from(code));
    }

    let home = home_from_env(None)
        .map_err(|error| ExitCode::from(report(std::slice::from_ref(error.diagnostic()))))?;
    let store_options = codebase_store::Options {
        offline: options.offline || codebase_store::offline_from_env(),
        ..codebase_store::Options::default()
    };
    let transport = transport();

    if !options.frozen {
        let contract = contract_platforms(&loaded.merged);
        // Every tool to lock is checked first, before any download or write: what `tool add`
        // refuses without the network (no checksum file under the policy, a changed manifest,
        // an artifact `setup` cannot extract) is refused here for every tool at once.
        let mut to_lock: Vec<(&String, &String, Read, Vec<Platform>)> = Vec::new();
        let mut refused = Vec::new();
        for (name, version) in &wanted {
            let entry = tools
                .iter()
                .find(|tool| &tool.name == name && &tool.version == version);
            if entry.is_some_and(|tool| tool.platform(id).is_some()) {
                continue;
            }
            let read = read_manifest(name).map_err(|d| nothing_done(&d))?;
            if let Some(refused) = tofu_refused(&read, loaded.merged.allow_tofu()) {
                return Err(nothing_done(&[refused]));
            }
            if let Some(tool) = entry
                && tool.manifest != read.digest
            {
                return Err(nothing_done(&[manifest_changed(name, version)]));
            }
            // A tool the lock lacks is locked as `tool add` locks it, with the platform asked;
            // a platform the entry lacks is added to it.
            let mut platforms: Vec<Platform> = match entry {
                Some(_) => Vec::new(),
                None => contract
                    .iter()
                    .copied()
                    .filter(|p| matches!(read.manifest.artifact(*p, version), Ok(Some(_))))
                    .collect(),
            };
            if !platforms.contains(&platform) {
                platforms.push(platform);
            }
            refused
                .extend(unextractable(&read, version, &platforms).map_err(|d| nothing_done(&d))?);
            to_lock.push((name, version, read, platforms));
        }
        if !refused.is_empty() {
            return Err(nothing_done(&refused));
        }
        let mut changed = false;
        for (name, version, read, platforms) in &to_lock {
            let entry = tools
                .iter()
                .find(|tool| &tool.name == *name && &tool.version == *version);
            let made = lock_platforms(
                read,
                version,
                platforms,
                entry,
                &home,
                transport.as_ref(),
                &store_options,
            )
            .map_err(|d| nothing_done(&d))?;
            print_locked(name, version, &made, &[]);
            tools.retain(|tool| &tool.name != *name);
            tools.push(made.tool);
            changed = true;
        }
        if changed {
            let mut lock = lock.map_or_else(
                || Lock {
                    layers: Vec::new(),
                    tools: Vec::new(),
                    files: std::collections::BTreeMap::new(),
                },
                |(_, lock)| lock,
            );
            tools.sort_by(|a, b| a.name.cmp(&b.name));
            lock.tools = tools.clone();
            if let Err(error) = write_atomic(Path::new(LOCK_FILE), lock.to_toml().as_bytes()) {
                eprintln!(
                    "error: cannot write `{LOCK_FILE}`: {error}; nothing was installed, and {LOCK_FILE} is as it was"
                );
                return Err(ExitCode::from(EXIT_ENVIRONMENT));
            }
        }
    }

    let mut failed: Vec<(&str, u8)> = Vec::new();
    for (name, version) in &wanted {
        if let Err(code) = install_one(
            name,
            version,
            platform,
            &tools,
            loaded.merged.allow_tofu(),
            &home,
            transport.as_ref(),
            &store_options,
        ) {
            failed.push((name, code));
        }
    }
    let Some((_, code)) = failed.first() else {
        return Ok(ExitCode::SUCCESS);
    };
    let names: Vec<&str> = failed.iter().map(|(name, _)| *name).collect();
    eprintln!(
        "error: {} of {} tools not installed for {id}: {}",
        failed.len(),
        wanted.len(),
        names.join(", ")
    );
    Err(ExitCode::from(*code))
}

/// Prints what stopped the command before anything was installed or written.
fn nothing_done(diagnostics: &[codebase_tools::Diagnostic]) -> ExitCode {
    let code = report(diagnostics);
    eprintln!("error: nothing was installed, and {LOCK_FILE} was not written");
    ExitCode::from(code)
}

fn manifest_changed(name: &str, version: &str) -> codebase_tools::Diagnostic {
    problem(
        tool_codes::LOCK_MANIFEST_CHANGED,
        format!("the manifest of `{name}` changed since its entry at {version} was made"),
        "an install uses the manifest the lock entry was made from: the hash of its bytes is in the entry",
        format!("review `tools/{name}.toml`, then run `codebase tool add {name}@{version}` again"),
        LOCK_FILE,
        &format!("tool[{name}].manifest"),
    )
}

/// Installs one tool from its entry, and says how; a failure is printed and its exit status
/// returned.
#[expect(
    clippy::too_many_arguments,
    reason = "the inputs of one install, read once by the caller"
)]
fn install_one(
    name: &str,
    version: &str,
    platform: Platform,
    tools: &[LockedTool],
    allow_tofu: bool,
    home: &std::path::Path,
    transport: &dyn codebase_fetch::Transport,
    options: &codebase_store::Options,
) -> Result<(), u8> {
    let id = platform.id();
    let entry = tools
        .iter()
        .find(|tool| tool.name == name && tool.version == version)
        .and_then(|tool| tool.platform(id).map(|entry| (tool, entry)));
    let Some((tool, entry)) = entry else {
        // Not reached: the lock was completed, or `--frozen` checked it.
        return Err(report(&[problem(
            tool_codes::FROZEN,
            format!("the lock has no entry of `{name}` at `{version}` for `{id}`"),
            "a tool is installed from its entry in the lock",
            format!("run `codebase tool add {name}@{version}`"),
            LOCK_FILE,
            &format!("tool[{name}].platform.{id}"),
        )]));
    };
    let read = read_manifest(name).map_err(|d| report(&d))?;
    if tool.manifest != read.digest {
        return Err(report(&[manifest_changed(name, version)]));
    }
    if entry.verified.iter().any(|value| value == "tofu") {
        if !allow_tofu {
            return Err(report(&[problem(
                tool_codes::LOCK_TOFU,
                format!(
                    "the lock entry of `{name}` {version} for `{id}` was trusted on first use, which `[policy.tools] allow_tofu = false` forbids"
                ),
                "an entry that nothing verified is trusted on first use, which the policy of the repository forbids",
                format!("lock `{name}` from a release with a checksum file, or use another tool"),
                LOCK_FILE,
                &format!("tool[{name}].platform.{id}.verified"),
            )]));
        }
        println!(
            "{name} {version} {id}: info[{}]: {TOFU_INFO}",
            tool_codes::LOCK_TOFU
        );
    }
    let installed = install(
        home,
        entry,
        &read.manifest,
        version,
        platform,
        transport,
        options,
    )
    .map_err(|error| report(std::slice::from_ref(error.diagnostic())))?;
    let how = match installed.outcome {
        Outcome::AlreadyInstalled => "already installed",
        Outcome::FromDownloads => "installed from the kept downloads",
        Outcome::Downloaded => "installed (downloaded)",
    };
    println!("{name} {version} {id}: {how}");
    Ok(())
}

/// The ids `--platform` accepts.
pub(crate) fn platform_ids() -> Vec<&'static str> {
    Platform::ALL.iter().map(|platform| platform.id()).collect()
}
