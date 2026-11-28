//! `codebase tool outdated` (design/05 section 4, MIS-0022): for each tool of the contract whose
//! versions come from GitHub releases, the latest release and whether it differs from the
//! pin. Updating a pin is `codebase tool add`'s job, or Renovate's.
//!
//! It writes no file of the repository. The answers of the releases API are kept for 24 hours
//! under `cache/releases/` of `CODEBASE_HOME`, and a line that used one says so.
//!
//! Exit codes, as `codebase check-update`: 0 every pin checked is the latest release, 10 one
//! differs, and those of the other commands of the tools when a tool could not be checked (the
//! first one's), which win over 10.

use std::process::ExitCode;

use codebase_store::{
    RELEASE_CACHE_AGE, escape_control, github_api_from_env, home_from_env, latest_release_cached,
};
use codebase_tools::Versions;

use crate::tool_check::contract_tools;
use crate::tool_common::{exit_of, load_contract, read_manifest, rendered, report, transport};

/// The exit status when a newer pin is available, as `codebase check-update`.
const EXIT_DIFFERS: u8 = 10;

/// What the command line asked for.
pub(crate) struct Options {
    /// `--github-api`: the base URL of the releases API.
    pub(crate) github_api: Option<String>,
}

/// `codebase tool outdated`.
pub(crate) fn run(options: &Options) -> ExitCode {
    let loaded = match load_contract() {
        Ok(loaded) => loaded,
        Err(code) => return code,
    };
    let wanted = contract_tools(&loaded.merged);
    if wanted.is_empty() {
        println!("no tool in `[toolchain.tools]`: nothing to compare");
        return ExitCode::SUCCESS;
    }
    let home = match home_from_env(None) {
        Ok(home) => home,
        Err(error) => return ExitCode::from(report(std::slice::from_ref(error.diagnostic()))),
    };
    let api = github_api_from_env(options.github_api.as_deref());
    let transport = transport();
    let store_options = codebase_store::Options {
        offline: codebase_store::offline_from_env(),
        ..codebase_store::Options::default()
    };
    let mut differs = false;
    let mut failed: Option<u8> = None;
    for (name, version) in &wanted {
        let read = match read_manifest(name) {
            Ok(read) => read,
            Err(diagnostics) => {
                println!("{name} {version}: not checked: its manifest cannot be read");
                failed = failed.or(Some(report(&diagnostics)));
                continue;
            }
        };
        let (repo, tag) = match &read.manifest.versions {
            Versions::GithubReleases { repo, tag } => (repo, tag),
            Versions::JsonIndex { .. } => {
                println!("{name} {version}: not checked: source not supported yet (json-index)");
                continue;
            }
            Versions::GitTags { .. } => {
                println!("{name} {version}: not checked: source not supported yet (git-tags)");
                continue;
            }
        };
        match latest_release_cached(
            &home,
            &api,
            repo,
            tag,
            transport.as_ref(),
            &store_options,
            RELEASE_CACHE_AGE,
        ) {
            Ok((release, cached)) => {
                let how = if &release.version == version {
                    "same as the pin"
                } else {
                    differs = true;
                    "differs from the pin"
                };
                let note = if cached { " (cached answer)" } else { "" };
                println!(
                    "{name} {version}: latest release {}, {how}{note}",
                    release.version
                );
            }
            Err(error) => {
                let diagnostic = error.diagnostic();
                println!(
                    "{name} {version}: not checked: {}",
                    escape_control(&diagnostic.what)
                );
                eprint!("{}", rendered(diagnostic));
                failed = failed.or(Some(exit_of(diagnostic.code)));
            }
        }
    }
    match (failed, differs) {
        (Some(code), _) => ExitCode::from(code),
        (None, true) => ExitCode::from(EXIT_DIFFERS),
        (None, false) => ExitCode::SUCCESS,
    }
}
