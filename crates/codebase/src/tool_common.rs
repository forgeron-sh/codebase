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
    Release, StoreError, escape_control, latest_in_index, latest_in_index_cached, latest_in_tags,
    latest_in_tags_cached, latest_release, latest_release_cached,
};
use codebase_template::Lock;
use codebase_tools::{Diagnostic, LOCK_FILE, Manifest, Platform, Versions, manifest_digest};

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

/// One refusal for each platform of `platforms` whose artifact is of a kind `codebase setup`
/// cannot extract (`codebase_fetch::EXTRACTABLE`): a lock entry is never made that no machine can
/// install from. Made before any download, by `tool add` and by `setup` (MIS-0029, MIS-0031).
pub(crate) fn unextractable(
    read: &Read,
    version: &str,
    platforms: &[Platform],
) -> Result<Vec<Diagnostic>, Vec<Diagnostic>> {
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
            codebase_fetch::codes::NOT_EXTRACTABLE,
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
    // The layers, and the workflow problems of the merged contract, checked as `codebase
    // check` checks them (MIS-0036): exit 2.
    let (merged, _) = crate::extends::load(own.clone(), &text)?;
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
        Versions::GitTags { url, tag } => {
            // Without a template, a tag is taken whole (MIS-0031); with one, only the tags it
            // makes are versions (MIS-0032).
            let template = tag.as_deref();
            let target = git_url(url)?;
            let list = || {
                codebase_vcs::list_tag_names(&target).map_err(|error| tags_unreachable(url, &error))
            };
            let (release, cached) = match cache {
                Some(age) => latest_in_tags_cached(home, url, template, options, age, list)?,
                None => (latest_in_tags(url, template, options, list)?, false),
            };
            let from = format!("tag `{}` of {url}", release.tag);
            Ok(Latest {
                release,
                from,
                cached,
            })
        }
    }
}

/// The error of a listing of tags that failed: the repository cannot be reached, or `git` is
/// not installed. An environment failure, as a download that fails is.
fn tags_unreachable(url: &str, error: &codebase_vcs::GitError) -> StoreError {
    let fix = match error.kind {
        codebase_vcs::GitErrorKind::NotInstalled => {
            "install `git` and put it on the PATH, or pin an exact version"
        }
        codebase_vcs::GitErrorKind::NotARepository | codebase_vcs::GitErrorKind::Failed => {
            "check the network and `versions.url` of the manifest, or pin an exact version"
        }
    };
    StoreError::from_diagnostic(problem(
        codebase_fetch::codes::NETWORK,
        format!(
            "the tags of {url} cannot be listed: {}",
            escape_control(&error.message)
        ),
        "the versions of a `git-tags` source are the tags `git ls-remote --tags --refs` lists",
        fix,
        url,
        "versions.url",
    ))
}

/// The variable that moves the repositories of `git-tags` sources to a directory, for the tests
/// of the commands. Read by debug builds only, and only with [`LOOPBACK_VARIABLE`].
#[cfg(debug_assertions)]
const GIT_ROOT_VARIABLE: &str = "CODEBASE_TEST_GIT_ROOT";

/// What `git ls-remote` is given for the `git-tags` source `url`: `url`, which must be
/// `https://` (the manifest is checked so). In a debug build, with both
/// `CODEBASE_TEST_LOOPBACK` and `CODEBASE_TEST_GIT_ROOT` set, `https://<host>/<path>` is
/// `file://<root>/<host>/<path>`: a local bare repository of the tests, the one place a
/// `file://` URL is used.
fn git_url(url: &str) -> Result<String, StoreError> {
    let Some(_rest) = url.strip_prefix("https://") else {
        return Err(StoreError::from_diagnostic(problem(
            codebase_fetch::codes::URL_REFUSED,
            format!("the tags of {url} are not listed: only an `https://` repository is"),
            "a `git-tags` source is read over HTTPS, as every URL of a manifest is",
            "write an `https://` URL in `versions.url` of the manifest",
            url,
            "versions.url",
        )));
    };
    #[cfg(debug_assertions)]
    if let (Some(_), Some(root)) = (
        std::env::var(LOOPBACK_VARIABLE)
            .ok()
            .and_then(|value| value.parse::<u16>().ok()),
        std::env::var(GIT_ROOT_VARIABLE)
            .ok()
            .filter(|value| !value.is_empty()),
    ) {
        let root = root.replace('\\', "/");
        let root = root.trim_end_matches('/');
        let slash = if root.starts_with('/') { "" } else { "/" };
        return Ok(format!("file://{slash}{root}/{_rest}"));
    }
    Ok(url.to_owned())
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
