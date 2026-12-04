//! MIS-0040, milestone J4: `codebase check --annotate github` end to end, against a local server
//! on `127.0.0.1` (a debug build reads `CODEBASE_TEST_LOOPBACK`), with a fake token; and the
//! drop line of a SARIF output past GitHub's limits. Linux, macOS and Windows alike: no shell.
//!
//! Every `GITHUB_*` variable the test runner may have is removed from the command, so that a
//! run of these tests inside GitHub Actions sees only what each test sets.

/// A loopback HTTP server written with `std::net`, a copy of the one of the client crate's
/// tests (not shared across crates): it binds `127.0.0.1` only, answers each request with what
/// its handler says, and records every request.
mod server {
    use std::error::Error;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    /// One request as the server read it.
    #[derive(Clone, Debug)]
    pub struct Request {
        pub method: String,
        pub path: String,
        /// Names in lowercase.
        pub headers: Vec<(String, String)>,
        pub body: String,
        /// The head and the body as received.
        pub raw: String,
    }

    impl Request {
        pub fn header(&self, name: &str) -> Option<&str> {
            self.headers
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        }
    }

    /// An answer: a status, headers and a body.
    pub struct Reply {
        pub status: u16,
        pub headers: Vec<(String, String)>,
        pub body: String,
    }

    impl Reply {
        pub fn new(status: u16, body: &str) -> Self {
            Self {
                status,
                headers: Vec::new(),
                body: body.to_owned(),
            }
        }

        pub fn header(mut self, name: &str, value: &str) -> Self {
            self.headers.push((name.to_owned(), value.to_owned()));
            self
        }
    }

    type Handler = dyn Fn(usize, &Request) -> Reply + Send + Sync;

    pub struct Server {
        port: u16,
        connections: Arc<AtomicUsize>,
        requests: Arc<Mutex<Vec<Request>>>,
        stop: Arc<AtomicBool>,
        accept: Option<JoinHandle<()>>,
    }

    impl Server {
        /// Starts a server whose answer to the `n`-th request (from 0) is the handler's.
        pub fn start(
            handler: impl Fn(usize, &Request) -> Reply + Send + Sync + 'static,
        ) -> Result<Self, Box<dyn Error>> {
            let listener = TcpListener::bind("127.0.0.1:0")?;
            listener.set_nonblocking(true)?;
            let port = listener.local_addr()?.port();
            let connections = Arc::new(AtomicUsize::new(0));
            let requests = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let handler: Arc<Handler> = Arc::new(handler);
            let accept = {
                let (connections, requests, stop) =
                    (connections.clone(), requests.clone(), stop.clone());
                thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        match listener.accept() {
                            Ok((stream, _)) => {
                                connections.fetch_add(1, Ordering::SeqCst);
                                // One request at a time: the order of the requests is the order
                                // they are answered in.
                                serve(stream, &*handler, &requests);
                            }
                            Err(_) => thread::sleep(Duration::from_millis(5)),
                        }
                    }
                })
            };
            Ok(Self {
                port,
                connections,
                requests,
                stop,
                accept: Some(accept),
            })
        }

        pub fn port(&self) -> u16 {
            self.port
        }

        pub fn connections(&self) -> usize {
            self.connections.load(Ordering::SeqCst)
        }

        pub fn requests(&self) -> Vec<Request> {
            self.requests
                .lock()
                .map(|requests| requests.clone())
                .unwrap_or_default()
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(accept) = self.accept.take() {
                drop(accept.join());
            }
        }
    }

    fn serve(mut stream: TcpStream, handler: &Handler, requests: &Mutex<Vec<Request>>) {
        drop(stream.set_nonblocking(false));
        drop(stream.set_read_timeout(Some(Duration::from_secs(5))));
        let mut data = Vec::new();
        let mut chunk = [0u8; 4096];
        let head_end = loop {
            if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                break at + 4;
            }
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(n) => data.extend_from_slice(chunk.get(..n).unwrap_or_default()),
            }
        };
        let head = String::from_utf8_lossy(data.get(..head_end).unwrap_or_default()).into_owned();
        let mut lines = head.split("\r\n");
        let mut first = lines.next().unwrap_or_default().split_whitespace();
        let method = first.next().unwrap_or_default().to_owned();
        let path = first.next().unwrap_or_default().to_owned();
        let headers: Vec<(String, String)> = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
            .collect();
        let length: usize = headers
            .iter()
            .find(|(name, _)| name == "content-length")
            .and_then(|(_, value)| value.parse().ok())
            .unwrap_or(0);
        while data.len() < head_end + length {
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => data.extend_from_slice(chunk.get(..n).unwrap_or_default()),
            }
        }
        let body = String::from_utf8_lossy(data.get(head_end..).unwrap_or_default()).into_owned();
        let request = Request {
            method,
            path,
            headers,
            body,
            raw: String::from_utf8_lossy(&data).into_owned(),
        };
        let index = match requests.lock() {
            Ok(mut requests) => {
                requests.push(request.clone());
                requests.len() - 1
            }
            Err(_) => return,
        };
        let reply = handler(index, &request);
        let mut out = format!(
            "HTTP/1.1 {} Status\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n",
            reply.status,
            reply.body.len()
        );
        for (name, value) in &reply.headers {
            out.push_str(&format!("{name}: {value}\r\n"));
        }
        out.push_str("\r\n");
        out.push_str(&reply.body);
        drop(stream.write_all(out.as_bytes()));
        drop(stream.flush());
    }
}

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;
use server::{Reply, Server};

type Test = Result<(), Box<dyn Error>>;

const CANARY: &str = "codebase-canary-token-not-a-secret-7f3a";
const API: &str = "https://github.example/api/v3";
const HEAD: &str = "1111111111111111111111111111111111111111";
const MERGE: &str = "2222222222222222222222222222222222222222";
const CREATE: &str = "POST /github.example/api/v3/repos/octo/demo/check-runs";
const UPDATE: &str = "PATCH /github.example/api/v3/repos/octo/demo/check-runs/7";

/// The variables of GitHub Actions and of the loopback, removed from every command.
const INHERITED: [&str; 8] = [
    "GITHUB_TOKEN",
    "GITHUB_REPOSITORY",
    "GITHUB_SHA",
    "GITHUB_EVENT_NAME",
    "GITHUB_EVENT_PATH",
    "GITHUB_API_URL",
    "GITHUB_ACTIONS",
    "CODEBASE_TEST_LOOPBACK",
];

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn scratch(name: &str) -> Result<Scratch, Box<dyn Error>> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "codebase-annotate-{name}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(Scratch(dir))
}

fn git(dir: &Path, args: &[&str]) -> Test {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("git {args:?}: {}", String::from_utf8_lossy(&output.stderr)).into())
    }
}

const CONTRACT: &str = "schema = 1\n\n[kinds.app]\npaths = [\"apps/*\"]\n\n[[rule]]\nid = \"apps-have-readme\"\nfor = \"kind:app\"\nrequires = [\"README.md\"]\n";

/// A repository with one app; without its README when `violating`.
fn repository(violating: bool) -> Result<Scratch, Box<dyn Error>> {
    let scratch = scratch("repo")?;
    let dir = &scratch.0;
    fs::create_dir_all(dir.join("apps/web"))?;
    fs::write(dir.join("codebase.toml"), CONTRACT)?;
    fs::write(
        dir.join("apps/web/package.json"),
        "{ \"name\": \"web\", \"version\": \"1.0.0\" }\n",
    )?;
    if !violating {
        fs::write(dir.join("apps/web/README.md"), "# web\n")?;
    }
    git(dir, &["init", "-q"])?;
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", "fixture"])?;
    Ok(scratch)
}

/// `codebase check` in `dir` with `args`, every inherited GitHub variable removed, then `env`.
fn check(dir: &Path, args: &[&str], env: &[(&str, String)]) -> Result<Output, Box<dyn Error>> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codebase"));
    command
        .args(["check", "--today", "2026-11-23"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1");
    for name in INHERITED {
        command.env_remove(name);
    }
    for (name, value) in env {
        command.env(name, value);
    }
    Ok(command.output()?)
}

/// The variables of a `pull_request` run whose event file is written in `events`.
fn pull_request(
    server: &Server,
    events: &Path,
) -> Result<Vec<(&'static str, String)>, Box<dyn Error>> {
    let event = events.join("event.json");
    fs::write(
        &event,
        format!(
            "{{\"action\": \"synchronize\", \"pull_request\": {{\"number\": 3, \"head\": {{\"sha\": \"{HEAD}\"}}, \"base\": {{\"sha\": \"{MERGE}\"}}}}}}\n"
        ),
    )?;
    Ok(vec![
        ("CODEBASE_TEST_LOOPBACK", server.port().to_string()),
        ("GITHUB_TOKEN", CANARY.to_owned()),
        ("GITHUB_REPOSITORY", "octo/demo".to_owned()),
        ("GITHUB_SHA", MERGE.to_owned()),
        ("GITHUB_EVENT_NAME", "pull_request".to_owned()),
        ("GITHUB_EVENT_PATH", event.to_string_lossy().into_owned()),
        ("GITHUB_API_URL", API.to_owned()),
    ])
}

fn accepting() -> Result<Server, Box<dyn Error>> {
    Server::start(|index, _| {
        if index == 0 {
            Reply::new(201, r#"{"id": 7}"#)
        } else {
            Reply::new(200, "{}")
        }
    })
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// No output and no file under `dirs` holds the canary.
fn assert_no_canary(outputs: &[&Output], dirs: &[&Path]) -> Test {
    for output in outputs {
        assert!(!text(&output.stdout).contains(CANARY), "stdout");
        assert!(!text(&output.stderr).contains(CANARY), "stderr");
    }
    for dir in dirs {
        let mut stack = vec![dir.to_path_buf()];
        while let Some(at) = stack.pop() {
            for entry in fs::read_dir(&at)? {
                let path = entry?.path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    let bytes = fs::read(&path)?;
                    assert!(
                        !text(&bytes).contains(CANARY),
                        "the token is in {}",
                        path.display()
                    );
                }
            }
        }
    }
    Ok(())
}

fn requests(server: &Server) -> Vec<String> {
    server
        .requests()
        .iter()
        .map(|r| format!("{} {}", r.method, r.path))
        .collect()
}

#[test]
fn a_pull_request_is_annotated_on_its_head_commit() -> Test {
    for violating in [true, false] {
        let repo = repository(violating)?;
        let events = scratch("events")?;
        let server = accepting()?;
        let env = pull_request(&server, &events.0)?;
        let plain = check(&repo.0, &[], &[])?;
        let annotated = check(&repo.0, &["--annotate", "github"], &env)?;

        assert_eq!(
            annotated.status.code(),
            plain.status.code(),
            "the exit code is the check's"
        );
        assert_eq!(plain.status.code(), Some(if violating { 1 } else { 0 }));
        assert_eq!(text(&annotated.stdout), text(&plain.stdout), "no fallback");
        assert!(!text(&annotated.stdout).contains("::error"));
        assert_eq!(requests(&server), vec![CREATE, UPDATE]);

        let sent = server.requests();
        let create: Value = serde_json::from_str(&sent.first().ok_or("POST")?.body)?;
        assert_eq!(
            create.get("head_sha"),
            Some(&Value::from(HEAD)),
            "not the merge commit"
        );
        assert_eq!(create.get("name"), Some(&Value::from("codebase check")));
        assert_eq!(create.get("status"), Some(&Value::from("in_progress")));
        let update: Value = serde_json::from_str(&sent.get(1).ok_or("PATCH")?.body)?;
        assert_eq!(update.get("status"), Some(&Value::from("completed")));
        assert_eq!(
            update.get("conclusion"),
            Some(&Value::from(if violating { "failure" } else { "success" }))
        );
        let annotations = update
            .pointer("/output/annotations")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        assert_eq!(annotations, usize::from(violating));
        if violating {
            assert_eq!(
                update.pointer("/output/annotations/0/path"),
                Some(&Value::from("apps/web/README.md"))
            );
        }
        for request in &sent {
            assert_eq!(
                request.header("authorization"),
                Some(format!("Bearer {CANARY}").as_str())
            );
            assert_eq!(
                request.raw.matches(CANARY).count(),
                1,
                "in that header only"
            );
        }
        assert_no_canary(&[&plain, &annotated], &[&repo.0, &events.0])?;
    }
    Ok(())
}

#[test]
fn a_push_is_annotated_on_github_sha() -> Test {
    let repo = repository(true)?;
    let server = accepting()?;
    let env = vec![
        ("CODEBASE_TEST_LOOPBACK", server.port().to_string()),
        ("GITHUB_TOKEN", CANARY.to_owned()),
        ("GITHUB_REPOSITORY", "octo/demo".to_owned()),
        ("GITHUB_SHA", MERGE.to_owned()),
        ("GITHUB_EVENT_NAME", "push".to_owned()),
        ("GITHUB_API_URL", API.to_owned()),
    ];
    let output = check(&repo.0, &["--annotate", "github"], &env)?;
    assert_eq!(output.status.code(), Some(1));
    let sent = server.requests();
    let create: Value = serde_json::from_str(&sent.first().ok_or("POST")?.body)?;
    assert_eq!(create.get("head_sha"), Some(&Value::from(MERGE)));
    assert_no_canary(&[&output], &[&repo.0])?;
    Ok(())
}

const WORKFLOW_COMMAND: &str = "::error file=apps/web/README.md,title=CBK-0310 apps-have-readme::`apps/web` is missing `README.md`%0Afix: create the file `apps/web/README.md`\n";

#[test]
fn a_token_that_cannot_write_gives_workflow_commands_on_stdout() -> Test {
    let repo = repository(true)?;
    let events = scratch("events")?;
    let server = Server::start(|_, _| {
        Reply::new(
            403,
            &format!(r#"{{"message": "Resource not accessible by integration ({CANARY})"}}"#),
        )
        .header("x-echo", CANARY)
    })?;
    let env = pull_request(&server, &events.0)?;
    let plain = check(&repo.0, &[], &[])?;
    let output = check(&repo.0, &["--annotate", "github"], &env)?;
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        text(&output.stdout),
        format!("{}{WORKFLOW_COMMAND}", text(&plain.stdout)),
        "the text output, then the workflow commands (F4: stdout)"
    );
    let stderr = text(&output.stderr);
    assert!(stderr.contains("CBK-0543"), "{stderr}");
    assert!(stderr.contains("10 errors and 10 warnings"), "{stderr}");
    assert!(
        stderr.contains("Resource not accessible by integration"),
        "{stderr}"
    );
    assert_eq!(requests(&server), vec![CREATE], "no PATCH");
    assert_no_canary(&[&output], &[&repo.0, &events.0])?;
    Ok(())
}

#[test]
fn without_a_token_nothing_is_sent() -> Test {
    let repo = repository(true)?;
    let events = scratch("events")?;
    let server = accepting()?;
    let env: Vec<_> = pull_request(&server, &events.0)?
        .into_iter()
        .filter(|(name, _)| *name != "GITHUB_TOKEN")
        .collect();
    let output = check(&repo.0, &["--annotate", "github"], &env)?;
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stdout).ends_with(WORKFLOW_COMMAND));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("CBK-0542"), "{stderr}");
    assert!(stderr.contains("GITHUB_TOKEN"), "{stderr}");
    assert_eq!(server.connections(), 0);
    Ok(())
}

#[test]
fn a_pull_request_without_its_head_commit_sends_nothing() -> Test {
    let repo = repository(true)?;
    let events = scratch("events")?;
    let server = accepting()?;
    let mut env = pull_request(&server, &events.0)?;
    fs::write(events.0.join("event.json"), "{\"pull_request\": {}}\n")?;
    env.retain(|(name, _)| *name != "GITHUB_SHA");
    let output = check(&repo.0, &["--annotate", "github"], &env)?;
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).contains("CBK-0542"));
    assert_eq!(server.connections(), 0);
    Ok(())
}

#[test]
fn a_base_url_that_is_not_https_sends_nothing() -> Test {
    let repo = repository(true)?;
    let events = scratch("events")?;
    let server = accepting()?;
    let mut env = pull_request(&server, &events.0)?;
    env.push(("GITHUB_API_URL", "http://github.example/api/v3".to_owned()));
    let output = check(&repo.0, &["--annotate", "github"], &env)?;
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).contains("CBK-0546"));
    assert!(text(&output.stdout).ends_with(WORKFLOW_COMMAND));
    assert_eq!(server.connections(), 0);
    Ok(())
}

/// Fix round 1 (B1): the token written in `GITHUB_API_URL` (credentials, query, fragment, an
/// `http://` URL) is refused without being printed: not on stdout, not on stderr, not in a file.
#[test]
fn a_token_in_the_api_url_is_never_printed() -> Test {
    let repo = repository(true)?;
    let events = scratch("events")?;
    let server = accepting()?;
    for url in [
        format!("https://x-access-token:{CANARY}@ghe.example/api/v3"),
        format!("https://ghe.example/api/v3?access_token={CANARY}"),
        format!("https://ghe.example/api/v3#{CANARY}"),
        format!("http://{CANARY}@ghe.example"),
    ] {
        let mut env = pull_request(&server, &events.0)?;
        env.retain(|(name, _)| *name != "GITHUB_API_URL");
        env.push(("GITHUB_API_URL", url.clone()));
        let output = check(&repo.0, &["--annotate", "github"], &env)?;
        assert_eq!(output.status.code(), Some(1), "{url}");
        assert!(text(&output.stderr).contains("CBK-0546"), "{url}");
        assert!(text(&output.stdout).ends_with(WORKFLOW_COMMAND));
        assert_no_canary(&[&output], &[&repo.0, &events.0])?;
    }
    assert_eq!(server.connections(), 0);
    Ok(())
}

#[test]
fn usage_errors_exit_2() -> Test {
    let repo = repository(true)?;
    // Each with the code that names it (fix round 1, N2): exit 2 alone is also what an unknown
    // flag gives.
    for (args, code) in [
        (
            &["--format", "github", "--annotate", "github"][..],
            "CBK-0547",
        ),
        (&["--format", "json", "--annotate", "github"], "CBK-0547"),
        (&["--format", "sarif", "--annotate", "github"], "CBK-0547"),
        (
            &["--format", "sarif", "--sarif-category", "/lead"],
            "CBK-0541",
        ),
        (
            &["--format", "sarif", "--sarif-category", "a b"],
            "CBK-0541",
        ),
        (&["--format", "sarif", "--sarif-category", ""], "CBK-0541"),
        (&["--sarif-category", "fine/one"], "CBK-0541"),
    ] {
        let output = check(&repo.0, args, &[])?;
        let stderr = text(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {stderr}");
        assert!(stderr.contains(code), "{args:?}: {stderr}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
    let output = check(&repo.0, &["--annotate", "gitlab"], &[])?;
    assert_eq!(output.status.code(), Some(2));
    Ok(())
}

#[test]
fn the_sarif_category_option_names_the_run() -> Test {
    let repo = repository(true)?;
    let output = check(
        &repo.0,
        &["--format", "sarif", "--sarif-category", "lint/web"],
        &[],
    )?;
    assert_eq!(output.status.code(), Some(1));
    let document: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(
        document.pointer("/runs/0/automationDetails/id"),
        Some(&Value::from("lint/web/"))
    );
    let output = check(&repo.0, &["--format", "sarif"], &[])?;
    let document: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(
        document.pointer("/runs/0/automationDetails/id"),
        Some(&Value::from("codebase/check/"))
    );
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    Ok(())
}

#[test]
fn past_25000_findings_the_sarif_drop_is_said_and_the_exit_code_kept() -> Test {
    // 12,501 forbidden files of an error rule and 12,500 of a warning rule.
    let scratch = scratch("many")?;
    let dir = &scratch.0;
    fs::create_dir_all(dir.join("apps/web/e"))?;
    fs::create_dir_all(dir.join("apps/web/w"))?;
    fs::write(
        dir.join("codebase.toml"),
        "schema = 1\n\n[kinds.app]\npaths = [\"apps/*\"]\n\n[[rule]]\nid = \"no-e\"\nfor = \"kind:app\"\nforbids = [\"e/*.txt\"]\n\n[[rule]]\nid = \"no-w\"\nfor = \"kind:app\"\nseverity = \"warning\"\nforbids = [\"w/*.txt\"]\n",
    )?;
    fs::write(
        dir.join("apps/web/package.json"),
        "{ \"name\": \"web\", \"version\": \"1.0.0\" }\n",
    )?;
    for index in 0..12_501 {
        fs::write(dir.join(format!("apps/web/e/{index}.txt")), "")?;
        if index < 12_500 {
            fs::write(dir.join(format!("apps/web/w/{index}.txt")), "")?;
        }
    }
    git(dir, &["init", "-q"])?;
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", "fixture"])?;

    let json = check(dir, &["--format", "json"], &[])?;
    let summary: Value = serde_json::from_slice(&json.stdout)?;
    assert_eq!(
        summary.pointer("/summary/errors"),
        Some(&Value::from(12_501))
    );
    assert_eq!(
        summary.pointer("/summary/warnings"),
        Some(&Value::from(12_500))
    );

    let sarif = check(dir, &["--format", "sarif"], &[])?;
    assert_eq!(sarif.status.code(), json.status.code());
    assert_eq!(sarif.status.code(), Some(1));
    assert!(
        sarif.stdout.len() <= 10_000_000,
        "{} bytes",
        sarif.stdout.len()
    );
    let document: Value = serde_json::from_slice(&sarif.stdout)?;
    let results = document
        .pointer("/runs/0/results")
        .and_then(Value::as_array)
        .ok_or("results")?;
    // Findings with a path weigh about 500 bytes each: past 25,000 results, the 10,000,000
    // bytes of the file are the limit that drops (the 25,000 results alone are tested in
    // `codebase-report`). One line says which limit and how many were dropped.
    let kept = results.len();
    let dropped = 25_001 - kept;
    assert!(kept <= 25_000 && dropped >= 1);
    let stderr = text(&sarif.stderr);
    let expected = format!(
        "codebase: warning[CBK-0540]: the SARIF output keeps {kept} of 25001 results, {dropped} dropped: "
    );
    assert!(stderr.starts_with(&expected), "{stderr}");
    assert!(stderr.contains("10000000 bytes"), "{stderr}");
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert_eq!(
        document.pointer("/runs/0/properties/codebaseDropped"),
        Some(&Value::from(dropped))
    );
    // The errors were kept before any warning.
    let errors = results
        .iter()
        .filter(|result| result.get("level") == Some(&Value::from("error")))
        .count();
    assert_eq!(errors, kept.min(12_501));
    Ok(())
}
