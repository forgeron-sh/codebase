//! The commands of the tools (MIS-0022) against a loopback server: a repository with a contract
//! and the manifests of `tests/fixtures/toolcli/`, a store home of its own, and the binary run
//! with `CODEBASE_TEST_LOOPBACK`, which sends every `https://<host>/<path>` request to
//! `http://127.0.0.1:<port>/<host>/<path>` (debug builds only).
//!
//! The archives of `acme` are those of `tests/fixtures/store/`: `acme-hello.tar.gz` holds
//! `acme-hello/bin/acme-hello`, `acme-hello.zip` holds `acme-hello/bin/acme-hello.exe`. The
//! archive of `acme-b`, `tests/fixtures/toolcli/acme-b.zip`, holds `acme-b/acme-b.exe`: its
//! SHA-256 is not the one of any archive of `acme`, so that no install finds it already kept.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::{repo_root, sha256};

type Counts = Arc<Mutex<BTreeMap<String, usize>>>;

/// What the server answers: a path and its body.
pub type Routes = Vec<(String, Vec<u8>)>;

/// The versions of `acme` the server publishes, and the one its releases API calls latest.
pub const ACME_LATEST: &str = "1.3.0";

/// Serves fixed bodies by path and counts the requests of each path. Any other path is a 404.
pub struct Server {
    port: u16,
    counts: Counts,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

impl Server {
    pub fn start(routes: Routes) -> Result<Self, Box<dyn Error>> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let counts: Counts = Arc::new(Mutex::new(BTreeMap::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let routes: Arc<BTreeMap<String, Vec<u8>>> = Arc::new(routes.into_iter().collect());
        let accept = {
            let (counts, stop) = (counts.clone(), stop.clone());
            thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let (counts, routes) = (counts.clone(), routes.clone());
                            thread::spawn(move || answer(stream, &routes, &counts));
                        }
                        Err(_) => thread::sleep(Duration::from_millis(5)),
                    }
                }
            })
        };
        Ok(Self {
            port,
            counts,
            stop,
            accept: Some(accept),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The requests of `path` so far.
    pub fn count(&self, path: &str) -> usize {
        self.counts
            .lock()
            .map(|counts| counts.get(path).copied().unwrap_or(0))
            .unwrap_or(usize::MAX)
    }

    /// Every request so far.
    pub fn total(&self) -> usize {
        self.counts
            .lock()
            .map(|counts| counts.values().sum())
            .unwrap_or(usize::MAX)
    }
}

fn answer(mut stream: TcpStream, routes: &BTreeMap<String, Vec<u8>>, counts: &Counts) {
    drop(stream.set_nonblocking(false));
    drop(stream.set_read_timeout(Some(Duration::from_secs(10))));
    let mut request = Vec::new();
    let mut buffer = [0_u8; 1024];
    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(read) => request.extend_from_slice(buffer.get(..read).unwrap_or_default()),
        }
    }
    let text = String::from_utf8_lossy(&request);
    let path = text.split(' ').nth(1).unwrap_or("").to_owned();
    if let Ok(mut counts) = counts.lock() {
        *counts.entry(path.clone()).or_insert(0) += 1;
    }
    let reply = match routes.get(&path) {
        // A whole answer, written by `status_route`.
        Some(body) if body.starts_with(b"HTTP/1.1 ") => body.clone(),
        Some(body) => {
            let mut reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .into_bytes();
            reply.extend_from_slice(body);
            reply
        }
        None => {
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
        }
    };
    drop(stream.write_all(&reply));
    drop(stream.flush());
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(accept) = self.accept.take() {
            drop(accept.join());
        }
    }
}

pub fn fixture(name: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(fs::read(
        repo_root().join("tests/fixtures/toolcli").join(name),
    )?)
}

pub fn store_fixture(name: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(fs::read(
        repo_root().join("tests/fixtures/store").join(name),
    )?)
}

/// A file of `tests/expect/toolcli/`, with LF line ends.
pub fn expected(name: &str) -> Result<String, Box<dyn Error>> {
    Ok(
        fs::read_to_string(repo_root().join("tests/expect/toolcli").join(name))?
            .replace("\r\n", "\n"),
    )
}

/// `/downloads.acme.example/acme/v<version>/<file>`.
pub fn acme_path(version: &str, file: &str) -> String {
    format!("/downloads.acme.example/acme/v{version}/{file}")
}

/// `/downloads.acme.example/acme-b/<version>/acme-b.zip`.
pub fn acme_b_path(version: &str) -> String {
    format!("/downloads.acme.example/acme-b/{version}/acme-b.zip")
}

/// The path of the releases API answer for `acme/acme` on `api.github.com`.
pub const ACME_LATEST_PATH: &str = "/api.github.com/repos/acme/acme/releases/latest";

/// A route that answers `status`, with no body.
pub fn status_route(path: &str, status: u16) -> (String, Vec<u8>) {
    (
        path.to_owned(),
        format!("HTTP/1.1 {status} Failed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .into_bytes(),
    )
}

/// The answer of the releases API for a latest release.
pub fn release_json(tag: &str) -> Vec<u8> {
    format!(
        "{{\"url\":\"https://api.github.com/repos/acme/acme/releases/1\",\"tag_name\":\"{tag}\",\"name\":\"{tag}\",\"draft\":false,\"prerelease\":false,\"assets\":[]}}"
    )
    .into_bytes()
}

/// The two archives and the checksum file of `acme` at each version. `bad_sums` lists the
/// versions whose checksum file names another hash for the tar.gz.
pub fn acme_routes(versions: &[&str], bad_sums: &[&str]) -> Result<Routes, Box<dyn Error>> {
    let tar = store_fixture("acme-hello.tar.gz")?;
    let zip = store_fixture("acme-hello.zip")?;
    let mut routes = Vec::new();
    for version in versions {
        let tar_name = format!("acme-{version}.tar.gz");
        let zip_name = format!("acme-{version}-windows.zip");
        let tar_sum = if bad_sums.contains(version) {
            "0".repeat(64)
        } else {
            sha256(&tar)
        };
        let sums = format!("{tar_sum}  {tar_name}\n{}  {zip_name}\n", sha256(&zip));
        routes.push((acme_path(version, &tar_name), tar.clone()));
        routes.push((acme_path(version, &zip_name), zip.clone()));
        routes.push((acme_path(version, "checksums.txt"), sums.into_bytes()));
    }
    Ok(routes)
}

/// Every route of the tests: `acme` 1.2.0 and 1.3.0 (latest), `acme-b` 2.0.0.
pub fn all_routes() -> Result<Routes, Box<dyn Error>> {
    let mut routes = acme_routes(&["1.2.0", ACME_LATEST], &[])?;
    routes.push((
        ACME_LATEST_PATH.to_owned(),
        release_json(&format!("v{ACME_LATEST}")),
    ));
    routes.push((acme_b_path("2.0.0"), fixture("acme-b.zip")?));
    Ok(routes)
}

/// The binary reads `CODEBASE_TEST_LOOPBACK` in a debug build only; a test that needs the server
/// says so and passes in a release build.
pub fn no_loopback() -> bool {
    if cfg!(debug_assertions) {
        return false;
    }
    eprintln!("skipped: the loopback of the tests is in debug builds only");
    true
}

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A repository (`repo/`) and a store home (`home/`) side by side, removed at the end, the
/// read-only trees of the store included.
pub struct ToolRepo {
    root: PathBuf,
    pub dir: PathBuf,
    pub home: PathBuf,
}

impl ToolRepo {
    /// `codebase.toml` is `contract` as it is; `manifests` are copied from
    /// `tests/fixtures/toolcli/<name>.toml` to `tools/<name>.toml`.
    pub fn new(label: &str, contract: &str, manifests: &[&str]) -> Result<Self, Box<dyn Error>> {
        // Short: the trees of the store are nested a few levels under it.
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "tc-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if root.exists() {
            remove_tree(&root)?;
        }
        let dir = root.join("repo");
        let home = root.join("home");
        fs::create_dir_all(dir.join("tools"))?;
        fs::create_dir_all(&home)?;
        fs::write(dir.join("codebase.toml"), contract)?;
        for name in manifests {
            fs::write(
                dir.join("tools").join(format!("{name}.toml")),
                fixture(&format!("{name}.toml"))?,
            )?;
        }
        Ok(Self { root, dir, home })
    }

    /// A path beside the repository and the home, removed with them: for a git repository
    /// that stands in for a server (MIS-0031).
    pub fn beside(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub fn write(&self, file: &str, text: &str) -> Result<(), Box<dyn Error>> {
        fs::write(self.dir.join(file), text)?;
        Ok(())
    }

    /// The text of a file of the repository, or `None` when it does not exist.
    pub fn read(&self, file: &str) -> Option<String> {
        fs::read_to_string(self.dir.join(file)).ok()
    }

    /// Runs the binary in the repository with the store home, through `server` when given,
    /// with no `CODEBASE_OFFLINE` or `CODEBASE_GITHUB_API` but those of `env`.
    pub fn run(
        &self,
        server: Option<&Server>,
        args: &[&str],
        env: &[(&str, &str)],
    ) -> Result<Output, Box<dyn Error>> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_codebase"));
        command
            .args(args)
            .current_dir(&self.dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("CODEBASE_HOME", &self.home)
            .env_remove("CODEBASE_OFFLINE")
            .env_remove("CODEBASE_GITHUB_API")
            .env_remove("CODEBASE_TEST_LOOPBACK")
            .env_remove("CODEBASE_TEST_GIT_ROOT")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(server) = server {
            command.env("CODEBASE_TEST_LOOPBACK", server.port().to_string());
        }
        for (key, value) in env {
            command.env(key, value);
        }
        Ok(command.output()?)
    }

    /// Every file under `relative` in the home, sorted, `/`-separated.
    pub fn home_files(&self, relative: &str) -> Result<Vec<String>, Box<dyn Error>> {
        let mut out = Vec::new();
        let dir = self.home.join(relative);
        if dir.exists() {
            walk(&dir, "", &mut out)?;
        }
        out.sort();
        Ok(out)
    }
}

impl Drop for ToolRepo {
    fn drop(&mut self) {
        drop(remove_tree(&self.root));
    }
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.file_type()?.is_dir() {
            walk(&entry.path(), &format!("{name}/"), out)?;
        } else {
            out.push(name);
        }
    }
    Ok(())
}

/// Makes a tree writable again, then removes it: an installed tree is read-only, and Windows
/// refuses to remove a read-only file.
pub fn remove_tree(path: &Path) -> Result<(), Box<dyn Error>> {
    writable(path)?;
    fs::remove_dir_all(path)?;
    Ok(())
}

fn writable(path: &Path) -> Result<(), Box<dyn Error>> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    let mut permissions = meta.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        permissions.set_mode(permissions.mode() | 0o700);
    }
    #[cfg(not(unix))]
    {
        #[expect(
            clippy::permissions_set_readonly_false,
            reason = "outside Unix this only clears the read-only attribute"
        )]
        permissions.set_readonly(false);
    }
    fs::set_permissions(path, permissions)?;
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            writable(&entry?.path())?;
        }
    }
    Ok(())
}

/// The text of a lock entry of `acme` at `version` for the platforms given, made from the
/// fixtures: what `codebase tool add` writes for them.
pub fn acme_lock(version: &str, platforms: &[&str]) -> Result<String, Box<dyn Error>> {
    let manifest = sha256(&fixture("acme.toml")?);
    let tar = sha256(&store_fixture("acme-hello.tar.gz")?);
    let zip = sha256(&store_fixture("acme-hello.zip")?);
    let mut out = format!(
        "[[tool]]\nname = \"acme\"\nversion = \"{version}\"\nmanifest = \"sha256:{manifest}\"\n"
    );
    for platform in platforms {
        let (file, sum) = if platform.starts_with("windows") {
            (format!("acme-{version}-windows.zip"), &zip)
        } else {
            (format!("acme-{version}.tar.gz"), &tar)
        };
        out.push_str(&format!(
            "\n[tool.platform.{platform}]\nurl = \"https://downloads.acme.example/acme/v{version}/{file}\"\nsha256 = \"{sum}\"\nverified = [\"checksums:sha256sum\"]\n"
        ));
    }
    Ok(out)
}

/// The text of a lock entry of `acme-b` at `version` for the platforms given, trusted on first
/// use.
pub fn acme_b_lock(version: &str, platforms: &[&str]) -> Result<String, Box<dyn Error>> {
    zip_lock("acme-b", version, platforms)
}

/// The text of a lock entry of a tool whose manifest is `tests/fixtures/toolcli/<name>.toml`
/// and whose artifact is `acme-b.zip` at `https://downloads.acme.example/<name>/<version>/`,
/// for the platforms given, trusted on first use (`acme-b`, `acme-json`, `acme-git`).
pub fn zip_lock(name: &str, version: &str, platforms: &[&str]) -> Result<String, Box<dyn Error>> {
    let manifest = sha256(&fixture(&format!("{name}.toml"))?);
    let zip = sha256(&fixture("acme-b.zip")?);
    let mut out = format!(
        "[[tool]]\nname = \"{name}\"\nversion = \"{version}\"\nmanifest = \"sha256:{manifest}\"\n"
    );
    for platform in platforms {
        out.push_str(&format!(
            "\n[tool.platform.{platform}]\nurl = \"https://downloads.acme.example/{name}/{version}/acme-b.zip\"\nsha256 = \"{zip}\"\nverified = [\"tofu\"]\n"
        ));
    }
    Ok(out)
}

/// The path of the index of `acme-json` on the loopback server.
pub const ACME_JSON_INDEX_PATH: &str = "/acme.example/json/index.json";

/// The path of the index of `acme-b` on the loopback server.
pub const ACME_B_INDEX_PATH: &str = "/acme.example/b/index.json";

/// The index of `acme-json` (`tests/fixtures/toolcli/acme-json-index.json`: alphas and release
/// candidates first, a `v` before every version, build metadata, two entries without a string
/// version; the newest stable version is 2.10.0), and its archive at `versions`.
pub fn acme_json_routes(index: Vec<u8>, versions: &[&str]) -> Result<Routes, Box<dyn Error>> {
    let mut routes = vec![(ACME_JSON_INDEX_PATH.to_owned(), index)];
    for version in versions {
        routes.push((
            format!("/downloads.acme.example/acme-json/{version}/acme-b.zip"),
            fixture("acme-b.zip")?,
        ));
    }
    Ok(routes)
}
