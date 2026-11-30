//! `codebase tool add <name>@<version>` (design/05 sections 4 and 5, MIS-0022): pins the exact
//! version in `[toolchain.tools]` of `codebase.toml` and writes the lock entry of the tool for
//! every platform of the contract that its manifest lists.
//!
//! `latest` is resolved for a tool whose versions come from GitHub releases; every other alias
//! and range is refused. Every download and checksum is made before anything is written: a
//! failure leaves both files as they were. `codebase.toml` is edited in place, its comments and
//! order kept (DEC-0048, the edit `codebase update` makes to a contract).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use codebase_contract::ToolchainEntry;
use codebase_fetch::{Transport, create_entry};
use codebase_model::CONTRACT_FILE;
use codebase_store::{
    codes as store_codes, github_api_from_env, home_from_env, is_plain_version, latest_release,
};
use codebase_template::{Lock, set_toml_key, stage};
use codebase_tools::{
    LOCK_FILE, LockedPlatform, LockedTool, Platform, Versions, codes as tool_codes,
};

use crate::tool_check::contract_platforms;
use crate::tool_common::{
    Loaded, Read, load_contract, load_lock, problem, read_manifest, report, tofu_refused, transport,
};
use crate::workspace::EXIT_ENVIRONMENT;

/// What the command line asked for.
pub(crate) struct Options {
    /// `<name>@<version>`.
    pub(crate) tool: String,
    /// `--github-api`: the base URL of the releases API.
    pub(crate) github_api: Option<String>,
}

/// `codebase tool add`.
pub(crate) fn run(options: &Options) -> ExitCode {
    match add(options) {
        Ok(code) => code,
        Err(Stop::Before(code)) => {
            eprintln!(
                "error: nothing was written: `{CONTRACT_FILE}` and `{LOCK_FILE}` are as they were"
            );
            code
        }
        Err(Stop::Written(code)) => code,
    }
}

/// Why the command stopped.
enum Stop {
    /// Before anything was written.
    Before(ExitCode),
    /// While writing: the message says what was written.
    Written(ExitCode),
}

fn before(diagnostics: &[codebase_tools::Diagnostic]) -> Stop {
    Stop::Before(ExitCode::from(report(diagnostics)))
}

const WHY_EXACT: &str = "a repository never resolves a version at run time: `codebase.toml` and the lock hold exact versions (design/05 section 4)";

fn add(options: &Options) -> Result<ExitCode, Stop> {
    let Some((name, requested)) = options
        .tool
        .split_once('@')
        .filter(|(name, version)| !name.is_empty() && !version.is_empty())
    else {
        return Err(before(&[problem(
            store_codes::VERSION_NOT_EXACT,
            format!("`{}` does not name a version", options.tool),
            WHY_EXACT,
            "write the tool as `<name>@<version>`, such as `acme@1.2.0`",
            CONTRACT_FILE,
            "",
        )]));
    };
    let loaded = load_contract().map_err(Stop::Before)?;
    let read = read_manifest(name).map_err(|diagnostics| before(&diagnostics))?;
    let manifest = &read.manifest;

    // What can be refused without the network is refused first.
    let github = match &manifest.versions {
        Versions::GithubReleases { repo, tag } => Some((repo.as_str(), tag.as_str())),
        Versions::JsonIndex { .. } | Versions::GitTags { .. } => None,
    };
    if requested == "latest" && github.is_none() {
        let source = match &manifest.versions {
            Versions::JsonIndex { .. } => "json-index",
            Versions::GitTags { .. } | Versions::GithubReleases { .. } => "git-tags",
        };
        return Err(before(&[problem(
            store_codes::VERSION_NOT_EXACT,
            format!(
                "`latest` cannot be resolved for `{name}`: its versions come from `{source}`, and only an exact version works for that source in this version"
            ),
            WHY_EXACT,
            format!("pin an exact version: `codebase tool add {name}@<version>`"),
            &read.path,
            "versions.source",
        )]));
    }
    if requested != "latest" && !is_plain_version(requested) {
        return Err(before(&[problem(
            store_codes::VERSION_NOT_EXACT,
            format!(
                "`{requested}` is not an exact version of `{name}`: write an exact version, or `latest` for a tool whose versions come from GitHub releases"
            ),
            WHY_EXACT,
            format!("pin an exact version: `codebase tool add {name}@<version>`"),
            CONTRACT_FILE,
            "",
        )]));
    }
    if let Some(refused) = tofu_refused(&read, loaded.merged.allow_tofu()) {
        return Err(before(&[refused]));
    }
    let (contract_key, previous) = contract_key(&loaded, name).map_err(|d| before(&d))?;

    let home = home_from_env(None).map_err(|error| before(&[error.diagnostic().clone()]))?;
    let transport = transport();
    let store_options = codebase_store::Options {
        offline: codebase_store::offline_from_env(),
        ..codebase_store::Options::default()
    };
    let version = match (requested, github) {
        ("latest", Some((repo, tag))) => {
            let api = github_api_from_env(options.github_api.as_deref());
            let release =
                latest_release(&home, &api, repo, tag, transport.as_ref(), &store_options)
                    .map_err(|error| before(&[error.diagnostic().clone()]))?;
            println!(
                "{name}: `latest` is {} (release {} of {repo})",
                release.version, release.tag
            );
            release.version
        }
        _ => requested.to_owned(),
    };

    let (covered, uncovered) =
        coverage(&read, &version, &contract_platforms(&loaded.merged)).map_err(|d| before(&d))?;
    if covered.is_empty() {
        let missing: Vec<&str> = uncovered.iter().map(|p| p.id()).collect();
        return Err(before(&[problem(
            codebase_fetch::codes::NO_ARTIFACT,
            format!(
                "the manifest of `{name}` has no artifact for any platform of the contract ({})",
                missing.join(", ")
            ),
            "a tool is locked for the platforms of `[toolchain] platforms` that its manifest lists",
            format!(
                "add the platforms to an `[[artifact]]` of `{}`, or other platforms to `[toolchain] platforms`",
                read.path
            ),
            &read.path,
            "artifact",
        )]));
    }

    let refused = unextractable(&read, &version, &covered).map_err(|d| before(&d))?;
    if !refused.is_empty() {
        return Err(before(&refused));
    }

    let lock = load_lock().map_err(Stop::Before)?;
    let existing = lock
        .as_ref()
        .and_then(|(_, lock)| lock.tools.iter().find(|tool| tool.name == name))
        .filter(|tool| tool.version == version && tool.manifest == read.digest);
    let complete = existing.is_some_and(|tool| {
        covered
            .iter()
            .all(|platform| tool.platform(platform.id()).is_some())
    });
    let new_contract = set_toml_key(
        &loaded.text,
        &contract_key,
        &toml::Value::String(version.clone()),
    )
    .map_err(|_| {
        before(&[contract_edit(
            name,
            "its entry, `[toolchain.tools]` or `[toolchain]` is an inline table, which this command does not rewrite",
        )])
    })?;
    if complete && new_contract.is_none() {
        println!("{name} {version}: already pinned and locked; nothing written");
        return Ok(ExitCode::SUCCESS);
    }

    let made = lock_platforms(
        &read,
        &version,
        &covered,
        existing,
        &home,
        transport.as_ref(),
        &store_options,
    )
    .map_err(|diagnostics| before(&diagnostics))?;

    // Every download and check is done: write the lock, then the contract.
    let mut lock = lock.map_or_else(
        || Lock {
            layers: Vec::new(),
            tools: Vec::new(),
            files: std::collections::BTreeMap::new(),
        },
        |(_, lock)| lock,
    );
    lock.tools.retain(|tool| tool.name != name);
    lock.tools.push(made.tool.clone());
    lock.tools.sort_by(|a, b| a.name.cmp(&b.name));
    // Both files are prepared under temporary names first: a failure before the first rename
    // leaves both as they were. Between the two renames, the lock has an entry the contract
    // does not pin, which `codebase check` reports and a second `tool add` repairs.
    let cannot_write = |file: &str, error: std::io::Error| {
        eprintln!("error: cannot write `{file}`: {error}");
        Stop::Before(ExitCode::from(EXIT_ENVIRONMENT))
    };
    let staged_lock = stage(Path::new(LOCK_FILE), lock.to_toml().as_bytes())
        .map_err(|error| cannot_write(LOCK_FILE, error))?;
    let staged_contract = match &new_contract {
        Some(text) => Some(
            stage(Path::new(CONTRACT_FILE), text.as_bytes())
                .map_err(|error| cannot_write(CONTRACT_FILE, error))?,
        ),
        None => None,
    };
    staged_lock
        .commit()
        .map_err(|error| cannot_write(LOCK_FILE, error))?;
    if let Some(staged) = staged_contract
        && let Err(error) = staged.commit()
    {
        eprintln!(
            "error: cannot write `{CONTRACT_FILE}`: {error}; `{LOCK_FILE}` was written, `{CONTRACT_FILE}` was not: run the command again, or pin `{name} = \"{version}\"` in `[toolchain.tools]` by hand"
        );
        return Err(Stop::Written(ExitCode::from(EXIT_ENVIRONMENT)));
    }

    match (&new_contract, previous.as_deref()) {
        (None, _) => println!("{name} {version}: already pinned in {CONTRACT_FILE}"),
        (Some(_), Some(old)) if old != version => {
            println!("{name} {version}: pinned in {CONTRACT_FILE}, in place of {old}");
        }
        (Some(_), Some(_) | None) => println!("{name} {version}: pinned in {CONTRACT_FILE}"),
    }
    print_locked(name, &version, &made, &uncovered);
    Ok(ExitCode::SUCCESS)
}

/// The key of the version of `name` in `codebase.toml`, and the version it has now. A tool the
/// contract reads `from` a native file, or installs with another `source` or `manager`, is
/// not one `tool add` may change.
fn contract_key(
    loaded: &Loaded,
    name: &str,
) -> Result<(String, Option<String>), Vec<codebase_tools::Diagnostic>> {
    if name.contains('.') {
        return Err(vec![contract_edit(
            name,
            "a name with a `.` cannot be written as a key of `[toolchain.tools]` by this version",
        )]);
    }
    let entry = loaded
        .own
        .toolchain
        .as_ref()
        .and_then(|toolchain| toolchain.tools.get(name));
    let key = format!("toolchain.tools.{name}");
    match entry {
        None => Ok((key, None)),
        Some(ToolchainEntry::Version(version)) => Ok((key, Some(version.clone()))),
        Some(ToolchainEntry::Spec(spec))
            if spec.from.is_none() && spec.source.is_none() && spec.manager.is_none() =>
        {
            Ok((format!("{key}.version"), spec.version.clone()))
        }
        Some(ToolchainEntry::Spec(_)) => Err(vec![contract_edit(
            name,
            "the contract installs it with `from`, `source` or `manager`, not from a manifest",
        )]),
    }
}

fn contract_edit(name: &str, reason: &str) -> codebase_tools::Diagnostic {
    problem(
        store_codes::CONTRACT_EDIT,
        format!("`{name}` cannot be pinned in `[toolchain.tools]` of `{CONTRACT_FILE}`: {reason}"),
        "`codebase tool add` changes one key of the contract and keeps the rest of the file as it is",
        format!(
            "write `{name} = \"<version>\"` in a `[toolchain.tools]` table by hand, then run the command again"
        ),
        CONTRACT_FILE,
        &format!("toolchain.tools.{name}"),
    )
}

/// The platforms the manifest lists among `platforms`, and the others, each in the order of
/// the platform list.
fn coverage(
    read: &Read,
    version: &str,
    platforms: &[Platform],
) -> Result<(Vec<Platform>, Vec<Platform>), Vec<codebase_tools::Diagnostic>> {
    let mut covered = Vec::new();
    let mut uncovered = Vec::new();
    for platform in Platform::ALL {
        if !platforms.contains(&platform) {
            continue;
        }
        match read.manifest.artifact(platform, version) {
            Ok(Some(_)) => covered.push(platform),
            Ok(None) => uncovered.push(platform),
            Err(diagnostic) => return Err(vec![*diagnostic]),
        }
    }
    Ok((covered, uncovered))
}

/// One refusal for each platform of `platforms` whose artifact is of a kind `codebase setup`
/// cannot extract (`codebase_fetch::EXTRACTABLE`): a lock entry is never made that no machine can
/// install from. Made before any download.
fn unextractable(
    read: &Read,
    version: &str,
    platforms: &[Platform],
) -> Result<Vec<codebase_tools::Diagnostic>, Vec<codebase_tools::Diagnostic>> {
    let kinds: Vec<&str> = codebase_fetch::EXTRACTABLE
        .iter()
        .map(|kind| kind.id())
        .collect();
    let archives: Vec<&str> = codebase_fetch::EXTRACTABLE
        .iter()
        .filter(|kind| kind.ext().is_some())
        .map(|kind| kind.id())
        .collect();
    let name = &read.manifest.name;
    let mut refused = Vec::new();
    for platform in platforms {
        let Some(artifact) = read
            .manifest
            .artifact(*platform, version)
            .map_err(|diagnostic| vec![*diagnostic])?
        else {
            continue;
        };
        if codebase_fetch::can_extract(artifact.archive) {
            continue;
        }
        let id = platform.id();
        refused.push(problem(
            codebase_fetch::codes::XZ_UNSUPPORTED,
            format!(
                "`{name}` cannot be locked for {id}: its artifact is a `{}` archive, which `codebase setup` cannot extract",
                artifact.archive.id()
            ),
            format!(
                "a lock entry is made only for an archive that can be installed from it, and this version extracts {}",
                and_list(&kinds)
            ),
            format!(
                "use another archive the vendor publishes for {id} ({}) in `{}`, or leave {id} out of `[toolchain] platforms`",
                archives.join(" or "),
                read.path
            ),
            &read.path,
            "artifact.archive",
        ));
    }
    Ok(refused)
}

/// `a`, `a and b`, `a, b and c`.
fn and_list(items: &[&str]) -> String {
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// A lock entry made for some platforms.
pub(crate) struct Made {
    pub(crate) tool: LockedTool,
    /// The kinds of provenance the manifest declares and nothing checked.
    pub(crate) unverified_provenance: Vec<String>,
}

/// The entry of the tool at `version` for `platforms`: the entries of `existing` (made from
/// the same manifest at the same version) are kept, the others downloaded and checked now, in
/// a temporary directory of the store that is removed before the call returns.
pub(crate) fn lock_platforms(
    read: &Read,
    version: &str,
    platforms: &[Platform],
    existing: Option<&LockedTool>,
    home: &std::path::Path,
    transport: &dyn Transport,
    options: &codebase_store::Options,
) -> Result<Made, Vec<codebase_tools::Diagnostic>> {
    let mut entries: Vec<LockedPlatform> = existing
        .map(|tool| tool.platforms.clone())
        .unwrap_or_default();
    let mut unverified_provenance = Vec::new();
    let scratch = Scratch::new(home)?;
    let fetch_options = codebase_fetch::Options {
        limits: options.limits.clone(),
        offline: options.offline,
    };
    for platform in platforms {
        if entries.iter().any(|entry| entry.id == platform.id()) {
            continue;
        }
        let made = create_entry(
            &read.manifest,
            version,
            *platform,
            transport,
            &scratch.0,
            &fetch_options,
        )
        .map_err(|error| vec![error.diagnostic().clone()])?;
        entries.push(made.entry);
        unverified_provenance = made.unverified_provenance;
    }
    Ok(Made {
        tool: LockedTool::new(
            read.manifest.name.clone(),
            version,
            read.digest.clone(),
            entries,
        ),
        unverified_provenance,
    })
}

/// A directory of `tools/.downloads/` for the downloads of an entry, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(home: &std::path::Path) -> Result<Self, Vec<codebase_tools::Diagnostic>> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.subsec_nanos());
        let dir = home
            .join("tools")
            .join(".downloads")
            .join(format!("tmp-add-{:x}-{nanos:x}", std::process::id()));
        fs::create_dir_all(&dir).map_err(|error| {
            vec![problem(
                store_codes::IO,
                format!("cannot create a temporary directory in `tools/.downloads` of the tool store: {error}"),
                "the downloads of a lock entry are checked in the tool store, then removed",
                "check the permissions and the free space of the home of the store (`CODEBASE_HOME`)",
                "tools/.downloads",
                "",
            )]
        })?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

/// What was locked, what was not, and how it was verified.
pub(crate) fn print_locked(name: &str, version: &str, made: &Made, uncovered: &[Platform]) {
    let ids: Vec<&str> = Platform::ALL
        .iter()
        .filter(|platform| made.tool.platform(platform.id()).is_some())
        .map(|platform| platform.id())
        .collect();
    let mut verified: Vec<&str> = Vec::new();
    for entry in &made.tool.platforms {
        for value in &entry.verified {
            if !verified.contains(&value.as_str()) {
                verified.push(value);
            }
        }
    }
    println!(
        "{name} {version}: locked in {LOCK_FILE} for {} ({})",
        ids.join(", "),
        verified.join(", ")
    );
    for platform in uncovered {
        println!(
            "{name} {version}: not locked for {}: the manifest has no artifact for it",
            platform.id()
        );
    }
    if !made.unverified_provenance.is_empty() {
        println!(
            "{name} {version}: the manifest declares provenance ({}), which this version does not check",
            made.unverified_provenance.join(", ")
        );
    }
    if made
        .tool
        .platforms
        .iter()
        .any(|entry| entry.verified == ["tofu"])
    {
        println!(
            "{name} {version}: info[{}]: no checksum file or signature: the downloads were trusted on first use",
            tool_codes::LOCK_TOFU
        );
    }
}
