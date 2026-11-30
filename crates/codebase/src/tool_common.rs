//! What the commands of the tools share (MIS-0022): the contract and the lock as they are read,
//! the manifests of `tools/`, the transport, and how a failure is printed and which exit code
//! it gives.
//!
//! Exit codes, those of `codebase check` (design/03 section 6): 0 done, 1 the command refused or
//! a verification failed, 2 the contract or the lock is invalid or cannot be read, 4 the
//! environment: the network, the store, the platform of the machine.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use codebase_contract::{
    Contract, Diagnostic as ContractDiagnostic, codes as contract_codes, parse,
};
use codebase_fetch::{HttpTransport, Transport};
use codebase_model::CONTRACT_FILE;
use codebase_store::{
    Release, StoreError, escape_control, latest_in_index, latest_in_index_cached, latest_release,
    latest_release_cached,
};
use codebase_template::Lock;
use codebase_tools::{Diagnostic, LOCK_FILE, Manifest, Versions, manifest_digest};

use crate::tool_check::{MANIFESTS, is_plain};
use crate::workspace::{EXIT_CONTRACT, EXIT_ENVIRONMENT, fail};

/// The exit status of a refusal or a failed verification.
pub(crate) const EXIT_FAILED: u8 = 1;

/// The exit status of an error, by its code.
pub(crate) fn exit_of(code: &str) -> u8 {
    use codebase_fetch::codes as fetch;
    use codebase_store::codes as store;
    let environment = [
        fetch::NETWORK,
        fetch::TIMEOUT,
        fetch::OFFLINE,
        fetch::IO,
        fetch::HTTP_STATUS,
        store::HOME,
        store::IO,
        store::LOCK_TIMEOUT,
        store::OFFLINE_MISSING,
        store::RATE_LIMITED,
        store::UNKNOWN_PLATFORM,
    ];
    if environment.contains(&code) {
        EXIT_ENVIRONMENT
    } else {
        EXIT_FAILED
    }
}

/// The text of a diagnostic for a terminal, with the control characters of its fields (a text
/// a server sent may be in them) escaped.
pub(crate) fn rendered(diagnostic: &Diagnostic) -> String {
    let mut shown = diagnostic.clone();
    for field in [
        &mut shown.what,
        &mut shown.why,
        &mut shown.fix,
        &mut shown.manifest,
        &mut shown.key,
    ] {
        *field = escape_control(field);
    }
    shown.render()
}

/// Prints the diagnostics on stderr and returns the exit status of the first.
pub(crate) fn report(diagnostics: &[Diagnostic]) -> u8 {
    for diagnostic in diagnostics {
        eprint!("{}", rendered(diagnostic));
    }
    diagnostics
        .first()
        .map_or(EXIT_FAILED, |first| exit_of(first.code))
}

/// A diagnostic of the commands of the tools, located in `file` at `key`.
pub(crate) fn problem(
    code: &'static str,
    what: impl Into<String>,
    why: impl Into<String>,
    fix: impl Into<String>,
    file: &str,
    key: &str,
) -> Diagnostic {
    Diagnostic::new(code, what, why, fix, file, key, None)
}

/// The refusal of a tool that has no checksum file when the policy forbids trust on first use:
/// made before any download, so that nothing is written (`tool add`, `setup`).
pub(crate) fn tofu_refused(read: &Read, allow_tofu: bool) -> Option<Diagnostic> {
    let will_be_tofu = read
        .manifest
        .verify
        .as_ref()
        .and_then(|verify| verify.checksums.as_ref())
        .is_none();
    (will_be_tofu && !allow_tofu).then(|| {
        problem(
            codebase_tools::codes::LOCK_TOFU,
            format!(
                "`{}` has no checksum file or signature, and `[policy.tools] allow_tofu = false` forbids trust on first use",
                read.manifest.name
            ),
            "an entry that nothing verified is trusted on first use, which the policy of the repository forbids",
            format!("add `[verify]` to `{}`, or use another tool", read.path),
            &read.path,
            "verify",
        )
    })
}

/// `codebase.toml` as it is written, and the contract with its layers.
pub(crate) struct Loaded {
    pub(crate) text: String,
    /// The repository's own contract, without its layers: what the file says.
    pub(crate) own: Contract,
    /// With the rules of the layers of `extends`: the platforms and the policy that apply.
    pub(crate) merged: Contract,
}

/// Reads `codebase.toml` of the current directory and resolves its layers.
pub(crate) fn load_contract() -> Result<Loaded, ExitCode> {
    let text = match fs::read_to_string(CONTRACT_FILE) {
        Ok(text) => text,
        Err(error) => {
            let diagnostic = ContractDiagnostic::new(
                contract_codes::UNREADABLE,
                format!("cannot read `{CONTRACT_FILE}`: {error}"),
                "the tools are those of the contract",
                "run the command at the root of the repository, where codebase.toml is",
                None,
            );
            return Err(fail(CONTRACT_FILE, "", &[diagnostic], EXIT_CONTRACT));
        }
    };
    let own = parse(&text)
        .map_err(|diagnostics| fail(CONTRACT_FILE, &text, &diagnostics, EXIT_CONTRACT))?;
    let merged = crate::extends::resolve(own.clone())
        .map_err(|diagnostics| fail(CONTRACT_FILE, &text, &diagnostics, EXIT_CONTRACT))?;
    Ok(Loaded { text, own, merged })
}

/// `codebase.lock` of the current directory, as it is written and read, or `None` when there
/// is none.
pub(crate) fn load_lock() -> Result<Option<(String, Lock)>, ExitCode> {
    let text = match fs::read_to_string(LOCK_FILE) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            eprintln!("error: cannot read `{LOCK_FILE}`: {error}");
            return Err(ExitCode::from(EXIT_CONTRACT));
        }
    };
    match Lock::parse(&text) {
        Ok(lock) => Ok(Some((text, lock))),
        Err(error) => {
            eprint!("{}", error.rendered());
            Err(ExitCode::from(EXIT_CONTRACT))
        }
    }
}

/// A manifest of `tools/`, with the hash of its bytes.
pub(crate) struct Read {
    pub(crate) manifest: Manifest,
    pub(crate) digest: String,
    /// `tools/<name>.toml`.
    pub(crate) path: String,
}

/// The manifest of the tool `name`, `tools/<name>.toml`, parsed and checked.
pub(crate) fn read_manifest(name: &str) -> Result<Read, Vec<Diagnostic>> {
    let path = format!("{MANIFESTS}/{name}.toml");
    let why = "a tool is installed from its manifest, `tools/<name>.toml` in the repository";
    if !is_plain(name) {
        return Err(vec![problem(
            codebase_store::codes::NO_MANIFEST,
            format!("`{name}` is not the name of a tool: letters, digits, `.`, `_` and `-` only"),
            why,
            "name the tool as its manifest does",
            CONTRACT_FILE,
            "",
        )]);
    }
    let bytes = fs::read(&path).map_err(|error| {
        vec![problem(
            codebase_store::codes::NO_MANIFEST,
            format!("cannot read the manifest of `{name}`, `{path}`: {error}"),
            why,
            format!("write the manifest of `{name}` in `{path}`"),
            &path,
            "",
        )]
    })?;
    let text = String::from_utf8_lossy(&bytes);
    let manifest = codebase_tools::parse(&path, &text)?;
    if manifest.name != name {
        return Err(vec![problem(
            codebase_store::codes::INVALID_INPUT,
            format!(
                "`{path}` is the manifest of `{}`, not of `{name}`",
                manifest.name
            ),
            why,
            format!("write `name = \"{name}\"` in `{path}`, or rename the file"),
            &path,
            "name",
        )]);
    }
    Ok(Read {
        manifest,
        digest: manifest_digest(&bytes),
        path,
    })
}

/// What `latest` is for a tool, and where it was read.
pub(crate) struct Latest {
    pub(crate) release: Release,
    /// Where the version was read, for the output of `tool add`: `release v1.3.0 of acme/acme`.
    pub(crate) from: String,
    /// The answer was kept under `cache/releases/` of the home.
    pub(crate) cached: bool,
}

/// Where `latest` is asked: the home of the store, the base URL of the releases API, the
/// transport and the options of the store.
pub(crate) struct Sources<'a> {
    pub(crate) home: &'a Path,
    pub(crate) api: &'a str,
    pub(crate) transport: &'a dyn Transport,
    pub(crate) options: &'a codebase_store::Options,
}

/// `latest` of the tool of `read`, from the source of its manifest, by the rule of
/// `docs/tools.md`; with `cache`, from an answer younger than it when one is kept (`tool
/// outdated`), else always asked (`tool add`).
pub(crate) fn latest(
    read: &Read,
    sources: &Sources<'_>,
    cache: Option<Duration>,
) -> Result<Latest, StoreError> {
    let Sources {
        home,
        api,
        transport,
        options,
    } = *sources;
    match &read.manifest.versions {
        Versions::GithubReleases { repo, tag } => {
            let (release, cached) = match cache {
                Some(age) => latest_release_cached(home, api, repo, tag, transport, options, age)?,
                None => (
                    latest_release(home, api, repo, tag, transport, options)?,
                    false,
                ),
            };
            let from = format!("release {} of {repo}", release.tag);
            Ok(Latest {
                release,
                from,
                cached,
            })
        }
        Versions::JsonIndex { url, path } => {
            let (release, skipped, cached) = match cache {
                Some(age) => {
                    let (release, cached) =
                        latest_in_index_cached(home, url, path, transport, options, age)?;
                    (release, 0, cached)
                }
                None => {
                    let answer = latest_in_index(home, url, path, transport, options)?;
                    (answer.release, answer.skipped, false)
                }
            };
            let mut from = format!("`{}` in {url}", release.tag);
            match skipped {
                0 => {}
                1 => from.push_str(&format!("; 1 entry without a string `{path}` was skipped")),
                n => from.push_str(&format!(
                    "; {n} entries without a string `{path}` were skipped"
                )),
            }
            Ok(Latest {
                release,
                from,
                cached,
            })
        }
        Versions::GitTags { .. } => Err(StoreError::from_diagnostic(problem(
            codebase_store::codes::VERSION_NOT_EXACT,
            format!(
                "`latest` cannot be resolved for `{}`: its versions come from `git-tags`, and only an exact version works for that source in this version",
                read.manifest.name
            ),
            "a repository never resolves a version at run time: `codebase.toml` and the lock hold exact versions (design/05 section 4)",
            format!(
                "pin an exact version: `codebase tool add {}@<version>`",
                read.manifest.name
            ),
            &read.path,
            "versions.source",
        ))),
    }
}

/// The variable that sends every request to a server on the loopback, for the tests of the
/// commands. Read by debug builds only.
#[cfg(debug_assertions)]
const LOOPBACK_VARIABLE: &str = "CODEBASE_TEST_LOOPBACK";

/// The transport of the commands: HTTPS through the proxy of the environment.
pub(crate) fn transport() -> Box<dyn Transport> {
    #[cfg(debug_assertions)]
    if let Some(port) = std::env::var(LOOPBACK_VARIABLE)
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
    {
        return Box::new(loopback::Loopback::new(port));
    }
    Box::new(HttpTransport::new())
}

#[cfg(debug_assertions)]
mod loopback {
    use codebase_fetch::{HttpTransport, Limits, Response, Transport, TransportError, UrlPolicy};

    /// Every URL is checked as an `https://` one, then asked of `127.0.0.1:<port>` with the host
    /// as the first segment of the path: `https://a.example/x` is `/a.example/x`.
    pub(super) struct Loopback {
        port: u16,
        inner: HttpTransport,
    }

    impl Loopback {
        pub(super) fn new(port: u16) -> Self {
            Self {
                port,
                inner: HttpTransport::loopback_http_for_tests(),
            }
        }
    }

    impl Transport for Loopback {
        fn policy(&self) -> UrlPolicy {
            UrlPolicy::HttpsOnly
        }

        fn get(&self, url: &str, limits: &Limits) -> Result<Response, TransportError> {
            let rest = url
                .strip_prefix("https://")
                .ok_or_else(|| TransportError::Other(format!("{url} is not an https URL")))?;
            self.inner
                .get(&format!("http://127.0.0.1:{}/{rest}", self.port), limits)
        }
    }
}
