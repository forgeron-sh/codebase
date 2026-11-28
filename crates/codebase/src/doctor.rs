//! `codebase doctor` (design/05 section 9, MIS-0023): what in the machine would make an
//! install or an exec fail or differ from the lock, one finding per line with a severity:
//! `ok`, `info`, `warning` or `error`.
//!
//! It runs no process and changes nothing: it reads the contract, the lock, the store and the
//! environment, which is passed to the checks as a value. The one write is the check that the
//! home of the store takes a file: a small file is written, put on disk and removed.
//!
//! Exit codes, those of `codebase check`: 0 no error (warnings included), 1 an error, 2 the
//! contract or the lock is invalid or cannot be read.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use codebase_contract::Contract;
use codebase_store::{
    StoreError, codes as store_codes, escape_control, exec_codes, home_from_env, installed_archive,
    locate,
};
use codebase_tools::{LockedTool, Platform, frozen};

use crate::exec::{Environment, System, has_entry, lookup, ordered_tools, split_path};
use crate::tool_common::{load_contract, load_lock, read_manifest};

/// How much a finding matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Severity {
    Ok,
    Info,
    Warning,
    Error,
}

/// One line of the output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    severity: Severity,
    subject: String,
    text: String,
    /// The code and the fix of a warning or an error.
    problem: Option<(&'static str, String)>,
}

impl Line {
    fn ok(subject: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            severity: Severity::Ok,
            subject: subject.into(),
            text: text.into(),
            problem: None,
        }
    }

    fn info(subject: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            severity: Severity::Info,
            ..Self::ok(subject, text)
        }
    }

    fn warning(
        code: &'static str,
        subject: impl Into<String>,
        text: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            subject: subject.into(),
            text: text.into(),
            problem: Some((code, fix.into())),
        }
    }

    fn error(
        code: &'static str,
        subject: impl Into<String>,
        text: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Error,
            ..Self::warning(code, subject, text, fix)
        }
    }

    /// `ok: <subject>: <text>`, or `error[<code>]: <subject>: <text>; fix: <fix>`.
    pub(crate) fn render(&self) -> String {
        let severity = match self.severity {
            Severity::Ok => "ok",
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Error => "error",
        };
        match &self.problem {
            Some((code, fix)) => format!(
                "{severity}[{code}]: {}: {}; fix: {fix}",
                self.subject, self.text
            ),
            None => format!("{severity}: {}: {}", self.subject, self.text),
        }
    }
}

/// `codebase doctor`.
pub(crate) fn run() -> ExitCode {
    let loaded = match load_contract() {
        Ok(loaded) => loaded,
        Err(code) => return code,
    };
    let locked = match load_lock() {
        Ok(lock) => lock.map(|(_, lock)| lock.tools).unwrap_or_default(),
        Err(code) => return code,
    };
    let environment: Environment = std::env::vars_os().collect();
    let system = System::host();
    let mut lines = vec![home_line(home_from_env(None))];
    let ordered = ordered_tools(&loaded);
    let home = home_from_env(None).ok();
    lines.extend(tool_lines(
        &ordered,
        &locked,
        Platform::current(),
        home.as_deref(),
    ));
    lines.extend(toolchain_lines(
        &loaded.merged,
        &environment,
        system,
        sse42(),
    ));
    lines.extend(network_lines(&environment, system));
    for line in &lines {
        println!("{}", line.render());
    }
    if lines.iter().any(|line| line.severity == Severity::Error) {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

const HOME: &str = "home";

/// The home of the store exists or can be created, is writable, and its file system takes a
/// file.
fn home_line(home: Result<PathBuf, StoreError>) -> Line {
    let home = match home {
        Ok(home) => home,
        Err(error) => {
            let diagnostic = error.diagnostic();
            return Line::error(
                diagnostic.code,
                HOME,
                diagnostic.what.clone(),
                diagnostic.fix.clone(),
            );
        }
    };
    let unusable = |text: &str, fix: &str| Line::error(exec_codes::HOME_UNUSABLE, HOME, text, fix);
    let elsewhere = "set CODEBASE_HOME to a writable directory";
    match fs::metadata(&home) {
        Ok(meta) if !meta.is_dir() => unusable(
            "the tool store's home is not a directory",
            "set CODEBASE_HOME to a directory",
        ),
        Ok(meta) if read_only(&meta) => unusable(
            "the tool store's home is not writable",
            &format!("give your user write permission on it, or {elsewhere}"),
        ),
        Ok(_) => match probe(&home) {
            Ok(()) => Line::ok(HOME, "the tool store's home exists and is writable"),
            Err(error) if error.kind() == ErrorKind::StorageFull => unusable(
                "the file system of the tool store's home has no free space",
                "free space on it, or set CODEBASE_HOME to a directory on another file system",
            ),
            Err(error) => unusable(
                &format!("the tool store's home is not writable ({error})"),
                &format!("give your user write permission on it, or {elsewhere}"),
            ),
        },
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let parent = home.ancestors().skip(1).find(|dir| dir.exists());
            match parent.map(fs::metadata) {
                Some(Ok(meta)) if meta.is_dir() && !read_only(&meta) => Line::ok(
                    HOME,
                    "the tool store's home does not exist yet; `codebase setup` creates it",
                ),
                Some(_) | None => unusable(
                    "the tool store's home does not exist and cannot be created: the directory it would be made in is not writable",
                    elsewhere,
                ),
            }
        }
        Err(error) => unusable(
            &format!("the tool store's home cannot be read ({error})"),
            elsewhere,
        ),
    }
}

/// No write permission at all, on Unix. The read-only attribute of a directory does not stop
/// writes in it on Windows, and is not read there.
fn read_only(meta: &fs::Metadata) -> bool {
    cfg!(unix) && meta.permissions().readonly()
}

/// Writes a small file in `dir`, puts it on disk and removes it: the directory is writable and
/// its file system has free space.
fn probe(dir: &Path) -> std::io::Result<()> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.subsec_nanos());
    let path = dir.join(format!(".doctor-{:x}-{nanos:x}", std::process::id()));
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|mut file| {
            file.write_all(b"codebase doctor: the home takes a file\n")?;
            file.sync_all()
        });
    let removed = fs::remove_file(&path);
    match (written, removed) {
        (Err(error), _) => {
            if let Err(cleanup) = fs::remove_file(&path)
                && cleanup.kind() != ErrorKind::NotFound
            {
                return Err(cleanup);
            }
            Err(error)
        }
        (Ok(()), removed) => removed,
    }
}

/// One line per tool of the contract, then whether the lock has each for the platform.
fn tool_lines(
    ordered: &[(String, String)],
    locked: &[LockedTool],
    platform: Option<Platform>,
    home: Option<&Path>,
) -> Vec<Line> {
    if ordered.is_empty() {
        return vec![Line::ok("tools", "no tool in [toolchain.tools]")];
    }
    let Some(platform) = platform else {
        return vec![Line::error(
            store_codes::UNKNOWN_PLATFORM,
            "platform",
            format!(
                "this machine ({} {}) is not one of the platforms of the tools",
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
            "pass `--platform <id>` to `codebase setup` and `codebase exec` with the platform whose artifacts run here",
        )];
    };
    let Some(home) = home else {
        // The home line says why.
        return Vec::new();
    };
    let mut lines: Vec<Line> = ordered
        .iter()
        .map(|(name, version)| tool_line(name, version, locked, platform, home))
        .collect();
    let wanted = ordered.iter().cloned().collect();
    match frozen(locked, &wanted, platform) {
        Ok(()) => lines.push(Line::ok(
            "lock",
            format!(
                "codebase.lock has every tool of the contract for {}",
                platform.id()
            ),
        )),
        Err(diagnostics) => lines.extend(diagnostics.iter().map(|diagnostic| {
            Line::error(
                diagnostic.code,
                "lock",
                diagnostic.what.clone(),
                diagnostic.fix.clone(),
            )
        })),
    }
    lines
}

fn tool_line(
    name: &str,
    version: &str,
    locked: &[LockedTool],
    platform: Platform,
    home: &Path,
) -> Line {
    let subject = format!("tool {name}");
    let id = platform.id();
    let read = match read_manifest(name) {
        Ok(read) => read,
        Err(diagnostics) => {
            let (code, what, fix) = diagnostics.first().map_or(
                (store_codes::NO_MANIFEST, String::new(), String::new()),
                |d| (d.code, d.what.clone(), d.fix.clone()),
            );
            return Line::error(code, subject, what, fix);
        }
    };
    let found = match installed_archive(home, name, version, platform) {
        Ok(found) => found,
        Err(error) => {
            let d = error.diagnostic();
            return Line::error(d.code, subject, d.what.clone(), d.fix.clone());
        }
    };
    let Some(found) = found else {
        return Line::warning(
            store_codes::NOT_INSTALLED,
            subject,
            format!("{version} is not installed for {id}"),
            "run `codebase setup`",
        );
    };
    let entry = locked
        .iter()
        .find(|tool| tool.name == name && tool.version == version)
        .and_then(|tool| tool.platform(id));
    if let Some(entry) = entry
        && entry.sha256 != found
    {
        return Line::error(
            exec_codes::TREE_NOT_LOCKED,
            subject,
            format!(
                "the tree of {version} for {id} is from the archive {}, the lock says {}",
                escape_control(&found),
                entry.sha256
            ),
            "run `codebase setup`, which installs the archive of the lock",
        );
    }
    match locate(home, name, version, platform, &read.manifest) {
        Ok(_) => {}
        Err(error) if error.code() == store_codes::NOT_INSTALLED => {
            return Line::error(
                store_codes::NOT_INSTALLED,
                subject,
                format!("the tree of {version} for {id} is incomplete: its binary is missing"),
                "run `codebase setup`, which replaces it",
            );
        }
        Err(error) => {
            let d = error.diagnostic();
            return Line::error(d.code, subject, d.what.clone(), d.fix.clone());
        }
    }
    if entry.is_none() {
        return Line::info(
            subject,
            format!("{version} is installed for {id}; the lock has no entry to check it against"),
        );
    }
    Line::ok(
        subject,
        format!("{version} is installed for {id}, from the archive of the lock"),
    )
}

/// The checks of the toolchains the contract names: Rust, Go, Bun.
fn toolchain_lines(
    contract: &Contract,
    environment: &Environment,
    system: System,
    sse42: Option<bool>,
) -> Vec<Line> {
    let mut lines = Vec::new();
    if has_entry(contract, "rust") {
        lines.push(rust_line(environment, system));
    }
    if has_entry(contract, "go") {
        lines.extend(go_lines(environment, system));
    }
    if has_entry(contract, "bun")
        && let Some(line) = bun_line(sse42)
    {
        lines.push(line);
    }
    lines
}

/// A variable of the environment that is set and not empty, as text.
fn variable(environment: &Environment, name: &str, system: System) -> Option<String> {
    lookup(environment, name, system)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string_lossy().into_owned())
}

/// The directories where rustup puts its proxies: `$CARGO_HOME/bin`, the `.cargo/bin` sibling
/// of `$RUSTUP_HOME`, and `~/.cargo/bin`.
pub(crate) fn rustup_bins(environment: &Environment, system: System) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(cargo_home) = variable(environment, "CARGO_HOME", system) {
        dirs.push(Path::new(&cargo_home).join("bin"));
    }
    if let Some(rustup_home) = variable(environment, "RUSTUP_HOME", system)
        && let Some(parent) = Path::new(&rustup_home).parent()
    {
        dirs.push(parent.join(".cargo").join("bin"));
    }
    let user = match system {
        System::Unix => "HOME",
        System::Windows => "USERPROFILE",
    };
    if let Some(home) = variable(environment, user, system) {
        dirs.push(Path::new(&home).join(".cargo").join("bin"));
    }
    dirs
}

/// `cargo` on PATH is a rustup proxy: its directory is one of [`rustup_bins`]. The proxy is
/// `cargo` on Unix, `cargo.exe` on Windows; nothing is run.
fn rust_line(environment: &Environment, system: System) -> Line {
    let file = match system {
        System::Unix => "cargo",
        System::Windows => "cargo.exe",
    };
    let dirs = lookup(environment, "PATH", system)
        .map(|path| split_path(path, system))
        .unwrap_or_default();
    let found = dirs
        .iter()
        .map(|dir| dir.join(file))
        .find(|path| crate::exec::is_runnable(path));
    let Some(found) = found else {
        return Line::warning(
            exec_codes::CARGO_NOT_RUSTUP,
            "rust",
            "cargo is not on PATH",
            "install Rust with rustup",
        );
    };
    let shown = escape_control(&found.display().to_string());
    let proxies = rustup_bins(environment, system);
    let parent = found.parent().unwrap_or(Path::new(""));
    let same = |dir: &PathBuf| {
        dir == parent
            || matches!(
                (fs::canonicalize(dir), fs::canonicalize(parent)),
                (Ok(a), Ok(b)) if a == b
            )
    };
    if proxies.iter().any(same) {
        return Line::ok(
            "rust",
            format!("cargo on PATH is a rustup proxy: `{shown}`"),
        );
    }
    match proxies.first() {
        Some(proxy) => {
            let proxy = escape_control(&proxy.display().to_string());
            Line::error(
                exec_codes::CARGO_NOT_RUSTUP,
                "rust",
                format!("cargo on PATH is `{shown}`, not a rustup proxy of `{proxy}`"),
                format!(
                    "put `{proxy}` first on PATH, or install Rust with rustup: another cargo ignores rust-toolchain.toml"
                ),
            )
        }
        None => Line::warning(
            exec_codes::CARGO_NOT_RUSTUP,
            "rust",
            format!(
                "cargo on PATH is `{shown}`, and the rustup home cannot be found: CARGO_HOME, RUSTUP_HOME and the user's home are not set"
            ),
            "set CARGO_HOME to the directory rustup installed into",
        ),
    }
}

/// What replaces a word that may hold a credential.
const REDACTED: &str = "<redacted>";

/// A word that may hold a credential: a URL, or anything with an `@` (a userinfo, whatever
/// characters its password has).
fn may_hold_a_secret(word: &str) -> bool {
    word.contains('@') || word.contains("://")
}

/// `value` as it is seen, each word (between spaces and commas) that may hold a credential
/// replaced as a whole by `<redacted>`, and control characters escaped.
pub(crate) fn shown_value(value: &str) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if may_hold_a_secret(word) {
            out.push_str(REDACTED);
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    for c in value.chars() {
        if c.is_whitespace() || c == ',' {
            flush(&mut word, &mut out);
            out.push(c);
        } else {
            word.push(c);
        }
    }
    flush(&mut word, &mut out);
    escape_control(&out)
}

/// The names of the flags of `GOFLAGS`, never their values: `-ldflags=-X=...` is `-ldflags`.
/// A word that is not a flag is `<redacted>`.
pub(crate) fn flag_names(value: &str) -> String {
    let names: Vec<&str> = value
        .split_whitespace()
        .map(|word| {
            let name = word.split('=').next().unwrap_or_default();
            let flag = name.starts_with('-')
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
            if flag { name } else { REDACTED }
        })
        .collect();
    names.join(" ")
}

/// `GOTOOLCHAIN`, `GOSUMDB` and `GOFLAGS` as they are seen, and what `GOSUMDB=off` breaks
/// (design/05 section 9): explained, not worked around.
fn go_lines(environment: &Environment, system: System) -> Vec<Line> {
    let mut lines = Vec::new();
    lines.push(match variable(environment, "GOTOOLCHAIN", system) {
        None => Line::ok(
            "go",
            "GOTOOLCHAIN is not set; `codebase exec` sets it to local",
        ),
        Some(value) if value == "local" => Line::ok("go", "GOTOOLCHAIN=local"),
        Some(value) => Line::info(
            "go",
            format!(
                "GOTOOLCHAIN={}; `codebase exec` sets it to local",
                shown_value(&value)
            ),
        ),
    });
    lines.push(match variable(environment, "GOSUMDB", system) {
        None => Line::ok("go", "GOSUMDB is not set"),
        Some(value) if value == "off" => Line::warning(
            exec_codes::GOSUMDB_OFF,
            "go",
            "GOSUMDB=off: Go toolchain downloads fail with it, and GOPRIVATE does not apply to toolchains",
            "let Go toolchains come through GOPROXY (in an air-gapped company, a proxy that serves them) and leave GOSUMDB on; Codebase does not work around it",
        ),
        Some(value) => Line::info("go", format!("GOSUMDB={}", shown_value(&value))),
    });
    lines.push(match variable(environment, "GOFLAGS", system) {
        None => Line::ok("go", "GOFLAGS is not set"),
        Some(value) => Line::info(
            "go",
            format!("GOFLAGS is set, flags: {}", flag_names(&value)),
        ),
    });
    lines
}

/// Whether the CPU has SSE4.2, read from its feature flags; `None` on a machine that is not
/// x86-64, where the question does not arise.
fn sse42() -> Option<bool> {
    #[cfg(target_arch = "x86_64")]
    {
        Some(std::arch::is_x86_feature_detected!("sse4.2"))
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        None
    }
}

/// Bun needs SSE4.2 on x86-64 (design/05 section 9).
fn bun_line(sse42: Option<bool>) -> Option<Line> {
    sse42.map(|has| {
        if has {
            Line::ok("bun", "the CPU has SSE4.2, which Bun needs")
        } else {
            Line::warning(
                exec_codes::NO_SSE42,
                "bun",
                "the CPU has no SSE4.2, which Bun needs",
                "run Bun on a machine whose CPU has SSE4.2",
            )
        }
    })
}

/// The host of a proxy URL (`http://user:password@host:port/`, or `host:port`), without its
/// userinfo, port or path; `None` when there is none to read. The host is what follows the
/// last `@` of the whole value, whatever characters the password before it has.
pub(crate) fn proxy_host(value: &str) -> Option<String> {
    let rest = match value.rsplit_once('@') {
        Some((_, after)) => after,
        None => value.split_once("://").map_or(value, |(_, rest)| rest),
    };
    let host = if let Some(bracketed) = rest.strip_prefix('[') {
        format!("[{}]", bracketed.split_once(']')?.0)
    } else {
        rest.split(['/', '?', '#', ':']).next()?.to_owned()
    };
    let allowed = host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '[' | ']' | ':'));
    let starts = host
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '[');
    (starts && allowed).then_some(host)
}

/// The variable of `names` that is set: the first, or on Unix the lower-case one.
fn first_set(
    environment: &Environment,
    names: &[&str],
    system: System,
) -> Option<(String, String)> {
    names.iter().find_map(|name| {
        let (key, value) = environment
            .iter()
            .find(|(key, _)| key.to_str().is_some_and(|key| system.same_name(key, name)))?;
        (!value.is_empty()).then(|| {
            let shown = match system {
                System::Unix => key.to_string_lossy().into_owned(),
                System::Windows => (*name).to_owned(),
            };
            (shown, value.to_string_lossy().into_owned())
        })
    })
}

/// The network settings as seen: present or absent, and the host of a proxy, never a value.
fn network_lines(environment: &Environment, system: System) -> Vec<Line> {
    let mut lines = Vec::new();
    lines.push(
        match first_set(environment, &["HTTPS_PROXY", "https_proxy"], system) {
            None => Line::ok("network", "HTTPS_PROXY is not set"),
            Some((name, value)) => match proxy_host(&value) {
                Some(host) => Line::info("network", format!("{name} is set (host {host})")),
                None => Line::warning(
                    exec_codes::PROXY_UNREADABLE,
                    "network",
                    format!("{name} is set (not readable)"),
                    "write it as http://host:port",
                ),
            },
        },
    );
    for names in [&["NO_PROXY", "no_proxy"][..], &["CODEBASE_OFFLINE"][..]] {
        let first = names.first().copied().unwrap_or_default();
        lines.push(match first_set(environment, names, system) {
            None => Line::ok("network", format!("{first} is not set")),
            Some((name, _)) => Line::info("network", format!("{name} is set")),
        });
    }
    lines
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Environment {
        pairs
            .iter()
            .map(|(key, value)| (OsString::from(key), OsString::from(value)))
            .collect()
    }

    #[test]
    fn a_proxy_shows_its_host_only() {
        assert_eq!(
            proxy_host("http://user:secret@proxy.example:3128/x").as_deref(),
            Some("proxy.example")
        );
        assert_eq!(
            proxy_host("proxy.example:8080").as_deref(),
            Some("proxy.example")
        );
        assert_eq!(proxy_host("http://[::1]:3128").as_deref(), Some("[::1]"));
        assert_eq!(proxy_host("http://:3128"), None);
        assert_eq!(proxy_host("http://a b"), None);
        let lines = network_lines(
            &env(&[("https_proxy", "http://u:p@h.example:1"), ("no_proxy", "x")]),
            System::Unix,
        );
        let text: Vec<String> = lines.iter().map(Line::render).collect();
        assert_eq!(
            text,
            [
                "info: network: https_proxy is set (host h.example)",
                "info: network: no_proxy is set",
                "ok: network: CODEBASE_OFFLINE is not set",
            ]
        );
        let unreadable = network_lines(&env(&[("HTTPS_PROXY", "http://:1")]), System::Unix);
        assert_eq!(
            unreadable.first().map(|line| line.severity),
            Some(Severity::Warning)
        );
    }

    #[test]
    fn a_word_with_userinfo_is_never_shown() {
        let gosumdb = |value: &str| {
            go_lines(&env(&[("GOSUMDB", value)]), System::Unix)
                .get(1)
                .map(Line::render)
                .unwrap_or_default()
        };
        assert_eq!(
            gosumdb("sum.golang.org https://user:pa/ss+tok@sum.example"),
            "info: go: GOSUMDB=sum.golang.org <redacted>"
        );
        assert_eq!(
            gosumdb("https://u:p#w@sum.example"),
            "info: go: GOSUMDB=<redacted>"
        );
        assert_eq!(
            gosumdb("https://user:tok,en@sum.example"),
            "info: go: GOSUMDB=<redacted>,<redacted>"
        );
        assert_eq!(
            gosumdb("-x https://me:a b@h.example"),
            "info: go: GOSUMDB=-x <redacted> <redacted>"
        );
        // A value with no userinfo is shown as it is seen.
        assert_eq!(
            gosumdb("sum.golang.org+033de0ae+Ac4zctda0e5eza"),
            "info: go: GOSUMDB=sum.golang.org+033de0ae+Ac4zctda0e5eza"
        );
    }

    #[test]
    fn goflags_shows_the_names_of_the_flags_only() {
        let goflags = |value: &str| {
            go_lines(&env(&[("GOFLAGS", value)]), System::Unix)
                .get(2)
                .map(Line::render)
                .unwrap_or_default()
        };
        assert_eq!(
            goflags("-x https://me:a b@h.example"),
            "info: go: GOFLAGS is set, flags: -x <redacted> <redacted>"
        );
        assert_eq!(
            goflags("-ldflags=-X=main.token=abc -modfile=/home/me/go.mod  -mod=mod"),
            "info: go: GOFLAGS is set, flags: -ldflags -modfile -mod"
        );
    }

    #[test]
    fn the_host_of_a_proxy_is_after_the_last_at_sign() {
        assert_eq!(
            proxy_host("http://alice:pa/ss@proxy.example").as_deref(),
            Some("proxy.example")
        );
        assert_eq!(
            proxy_host("http://alice:p@ss@proxy.example:8080/x").as_deref(),
            Some("proxy.example")
        );
        assert_eq!(proxy_host("http://alice:secret@"), None);
        assert_eq!(proxy_host("http://alice:secret@/x"), None);
        let lines = network_lines(
            &env(&[("HTTPS_PROXY", "http://alice:secret@")]),
            System::Unix,
        );
        assert_eq!(
            lines.first().map(Line::render).unwrap_or_default(),
            format!(
                "warning[{}]: network: HTTPS_PROXY is set (not readable); fix: write it as http://host:port",
                exec_codes::PROXY_UNREADABLE
            )
        );
    }

    #[test]
    fn gosumdb_off_is_a_warning_and_other_values_are_shown() {
        let lines = go_lines(&env(&[("GOSUMDB", "off")]), System::Unix);
        let severities: Vec<Severity> = lines.iter().map(|line| line.severity).collect();
        assert_eq!(severities, [Severity::Ok, Severity::Warning, Severity::Ok]);
        let lines = go_lines(
            &env(&[("GOSUMDB", "sum.golang.org"), ("GOTOOLCHAIN", "local")]),
            System::Unix,
        );
        let text: Vec<String> = lines.iter().map(Line::render).collect();
        assert_eq!(
            text,
            [
                "ok: go: GOTOOLCHAIN=local",
                "info: go: GOSUMDB=sum.golang.org",
                "ok: go: GOFLAGS is not set",
            ]
        );
    }

    #[test]
    fn a_cpu_without_sse42_is_a_warning_for_bun_and_other_machines_say_nothing() {
        assert_eq!(
            bun_line(Some(false)).map(|line| line.render()),
            Some(format!(
                "warning[{}]: bun: the CPU has no SSE4.2, which Bun needs; fix: run Bun on a machine whose CPU has SSE4.2",
                exec_codes::NO_SSE42
            ))
        );
        assert_eq!(
            bun_line(Some(true)).map(|line| line.severity),
            Some(Severity::Ok)
        );
        assert_eq!(bun_line(None), None);
    }

    #[test]
    fn the_rustup_proxies_are_found_from_the_variables_of_each_system() {
        let unix = env(&[
            ("CARGO_HOME", "/c"),
            ("RUSTUP_HOME", "/r/.rustup"),
            ("HOME", "/h"),
            ("USERPROFILE", "/u"),
        ]);
        assert_eq!(
            rustup_bins(&unix, System::Unix),
            [
                PathBuf::from("/c/bin"),
                PathBuf::from("/r/.cargo/bin"),
                PathBuf::from("/h/.cargo/bin")
            ]
        );
        let windows = env(&[("UserProfile", "/u"), ("HOME", "/h")]);
        assert_eq!(
            rustup_bins(&windows, System::Windows),
            [PathBuf::from("/u/.cargo/bin")]
        );
        // No PATH: cargo is not found, which is a warning.
        assert_eq!(
            rust_line(&env(&[]), System::Unix).severity,
            Severity::Warning
        );
    }

    #[test]
    fn an_unknown_platform_is_an_error_line() {
        let ordered = vec![("acme".to_owned(), "1.0.0".to_owned())];
        let lines = tool_lines(&ordered, &[], None, None);
        assert_eq!(
            lines
                .first()
                .map(|line| (line.severity, line.subject.as_str())),
            Some((Severity::Error, "platform"))
        );
        assert_eq!(
            tool_lines(&[], &[], None, None).first().map(Line::render),
            Some("ok: tools: no tool in [toolchain.tools]".to_owned())
        );
    }
}
