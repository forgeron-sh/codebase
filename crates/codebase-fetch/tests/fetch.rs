//! Milestone J2 acceptance check: download and URL hygiene. A loopback server written with
//! `std::net` stands for the network; the in-memory transport stands for `https://` hosts.

#[path = "common/memory.rs"]
mod memory;
#[path = "common/server.rs"]
mod server;
#[path = "common/temp.rs"]
mod temp;

use std::error::Error;
use std::fs;
use std::process::Command;
use std::time::{Duration, Instant};

use codebase_fetch::{HttpTransport, Limits, Options, codes, fetch};
use sha2::{Digest, Sha256};

use memory::{Memory, Reply as Mem};
use server::{Reply, Server};
use temp::Temp;

type Test = Result<(), Box<dyn Error>>;

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Bytes that do not compress and are not all alike.
fn sample(len: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes().first().copied().unwrap_or_default()
        })
        .collect()
}

fn loopback_options() -> Options {
    Options::default()
}

#[test]
fn a_good_download_streams_to_a_file_and_its_hash_is_the_hash_of_the_served_bytes() -> Test {
    let bytes = sample(3 * 1024 * 1024 + 17);
    let served = bytes.clone();
    let server = Server::start(move |_| Reply::Body(served.clone()))?;
    let dir = Temp::new("good")?;
    let got = fetch(
        &server.url("/dl/acme-scan_1.0.0_linux.tar.gz"),
        dir.path(),
        &loopback_options(),
        &HttpTransport::loopback_http_for_tests(),
    )
    .map_err(|e| e.render())?;
    assert_eq!(fs::read(&got.path)?, bytes);
    assert_eq!(got.sha256, hex(&bytes));
    assert_eq!(got.size, u64::try_from(bytes.len())?);
    assert_eq!(got.path.parent(), Some(dir.path()));
    assert_eq!(
        got.path.file_name().and_then(|n| n.to_str()),
        Some("acme-scan_1.0.0_linux.tar.gz")
    );
    assert_eq!(
        dir.listing()?,
        vec!["acme-scan_1.0.0_linux.tar.gz".to_owned()]
    );
    Ok(())
}

#[test]
fn no_credential_is_sent_even_after_a_redirect() -> Test {
    let server = Server::start(|path| match path {
        "/start" => Reply::Redirect("/final".to_owned()),
        _ => Reply::Body(b"ok".to_vec()),
    })?;
    let dir = Temp::new("headers")?;
    fetch(
        &server.url("/start"),
        dir.path(),
        &loopback_options(),
        &HttpTransport::loopback_http_for_tests(),
    )
    .map_err(|e| e.render())?;
    let requests = server.requests();
    assert_eq!(requests.len(), 2, "{requests:?}");
    for request in requests {
        let lower = request.to_ascii_lowercase();
        assert!(!lower.contains("authorization"), "{request}");
        assert!(!lower.contains("cookie"), "{request}");
    }
    Ok(())
}

#[test]
fn an_unacceptable_url_is_refused_before_any_connection() -> Test {
    let server = Server::start(|_| Reply::Body(b"never".to_vec()))?;
    let port = server.port();
    let dir = Temp::new("urls")?;
    let urls = [
        format!("https://127.0.0.1:{port}/a b"),
        format!("https://127.0.0.1:{port}/a\nb"),
        format!("https://127.0.0.1:{port}/a\rb"),
        format!("https://127.0.0.1:{port}/a\tb"),
        format!("https://127.0.0.1:{port}/a\0b"),
        format!("https://127.0.0.1:{port}/a\u{7f}b"),
        format!("https://127.0.0.1:{port}/a\u{85}b"),
        format!("https://127.0.0.1:{port}/a\\b"),
        format!("https://good.example\\@127.0.0.1:{port}/"),
        " https://example.invalid/x".to_owned(),
        "https:///x".to_owned(),
        "https://".to_owned(),
        "https://:443/x".to_owned(),
        "https://?x".to_owned(),
        "https://@127.0.0.1/x".to_owned(),
        "https://user@127.0.0.1/x".to_owned(),
        "https://user:secret@127.0.0.1/x".to_owned(),
        "https://127.0.0.1@evil.example/x".to_owned(),
        format!("http://127.0.0.1:{port}/plain"),
        "HTTP://127.0.0.1/x".to_owned(),
        "ftp://example.invalid/x".to_owned(),
        "file:///etc/passwd".to_owned(),
        "//example.invalid/x".to_owned(),
        "example.invalid/x".to_owned(),
        String::new(),
    ];
    for url in urls {
        let error = fetch(&url, dir.path(), &Options::default(), &HttpTransport::new())
            .err()
            .ok_or_else(|| format!("{url:?} was accepted"))?;
        assert_eq!(error.code(), codes::URL_REFUSED, "{url:?}: {error}");
    }
    // The loopback transport accepts one shape of URL, and refuses the others the same way.
    for url in [
        format!("http://127.0.0.1:{port}/a b"),
        format!("http://localhost:{port}/x"),
        format!("http://user@127.0.0.1:{port}/x"),
        format!("http://127.0.0.2:{port}/x"),
        "http://127.0.0.1/x".to_owned(),
        "http://127.0.0.1:/x".to_owned(),
        "http://127.0.0.1:99999/x".to_owned(),
        "https://127.0.0.1:443/x".to_owned(),
    ] {
        let error = fetch(
            &url,
            dir.path(),
            &Options::default(),
            &HttpTransport::loopback_http_for_tests(),
        )
        .err()
        .ok_or_else(|| format!("{url:?} was accepted by the loopback transport"))?;
        assert_eq!(error.code(), codes::URL_REFUSED, "{url:?}: {error}");
    }
    assert_eq!(server.connections(), 0);
    assert!(dir.listing()?.is_empty());
    Ok(())
}

#[test]
fn a_redirect_to_another_https_path_is_followed() -> Test {
    let transport = Memory::new()
        .route(
            "https://downloads.acme.example/v1/acme.tar.gz",
            Mem::Redirect("https://cdn.acme.example/blob/1".to_owned()),
        )
        .route(
            "https://cdn.acme.example/blob/1",
            Mem::Redirect("/blob/2".to_owned()),
        )
        .route(
            "https://cdn.acme.example/blob/2",
            Mem::Redirect("final".to_owned()),
        )
        .route(
            "https://cdn.acme.example/blob/final",
            Mem::Ok(b"payload".to_vec()),
        );
    let dir = Temp::new("redirect")?;
    let got = fetch(
        "https://downloads.acme.example/v1/acme.tar.gz",
        dir.path(),
        &Options::default(),
        &transport,
    )
    .map_err(|e| e.render())?;
    assert_eq!(fs::read(&got.path)?, b"payload");
    assert_eq!(
        got.path.file_name().and_then(|n| n.to_str()),
        Some("acme.tar.gz"),
        "the file is named after the URL that was asked for"
    );
    assert_eq!(
        transport.requests(),
        [
            "https://downloads.acme.example/v1/acme.tar.gz",
            "https://cdn.acme.example/blob/1",
            "https://cdn.acme.example/blob/2",
            "https://cdn.acme.example/blob/final",
        ]
    );
    Ok(())
}

#[test]
fn a_redirect_that_leaves_https_is_refused() -> Test {
    for target in [
        "http://cdn.acme.example/blob",
        "ftp://cdn.acme.example/blob",
        "file:///etc/passwd",
        "https://user@cdn.acme.example/blob",
        "https://cdn.acme.example/bl ob",
        "https:///blob",
        "",
    ] {
        let transport = Memory::new()
            .route(
                "https://downloads.acme.example/a",
                Mem::Redirect(target.to_owned()),
            )
            .route(
                "http://cdn.acme.example/blob",
                Mem::Ok(b"downgraded".to_vec()),
            );
        let dir = Temp::new("downgrade")?;
        let error = fetch(
            "https://downloads.acme.example/a",
            dir.path(),
            &Options::default(),
            &transport,
        )
        .err()
        .ok_or_else(|| format!("a redirect to {target:?} was followed"))?;
        assert_eq!(error.code(), codes::REDIRECT_REFUSED, "{target:?}: {error}");
        assert_eq!(transport.requests().len(), 1, "{target:?}");
        assert!(dir.listing()?.is_empty());
    }
    Ok(())
}

#[test]
fn a_redirect_without_a_target_is_refused() -> Test {
    let transport = Memory::new().route("https://a.example/x", Mem::RedirectWithoutTarget);
    let dir = Temp::new("no-target")?;
    let error = fetch(
        "https://a.example/x",
        dir.path(),
        &Options::default(),
        &transport,
    )
    .err()
    .ok_or("accepted")?;
    assert_eq!(error.code(), codes::REDIRECT_REFUSED);
    Ok(())
}

fn chain(length: usize) -> Memory {
    let mut transport = Memory::new();
    for step in 0..length {
        transport = transport.route(
            &format!("https://a.example/{step}"),
            Mem::Redirect(format!("https://a.example/{}", step + 1)),
        );
    }
    transport.route(
        &format!("https://a.example/{length}"),
        Mem::Ok(b"end".to_vec()),
    )
}

#[test]
fn five_redirects_are_followed_and_six_are_refused() -> Test {
    let dir = Temp::new("chain")?;
    let five = chain(5);
    fetch(
        "https://a.example/0",
        dir.path(),
        &Options::default(),
        &five,
    )
    .map_err(|e| e.render())?;
    assert_eq!(five.requests().len(), 6);

    let dir = Temp::new("chain-six")?;
    let six = chain(6);
    let error = fetch("https://a.example/0", dir.path(), &Options::default(), &six)
        .err()
        .ok_or("six redirects were followed")?;
    assert_eq!(error.code(), codes::TOO_MANY_REDIRECTS, "{error}");
    assert!(dir.listing()?.is_empty());
    assert!(six.requests().len() <= 6, "{:?}", six.requests());

    // The limit is the caller's to raise.
    let dir = Temp::new("chain-raised")?;
    let options = Options {
        limits: Limits {
            max_redirects: 6,
            ..Limits::default()
        },
        offline: false,
    };
    fetch("https://a.example/0", dir.path(), &options, &chain(6)).map_err(|e| e.render())?;
    Ok(())
}

#[test]
fn a_loopback_redirect_to_http_elsewhere_is_refused_and_to_the_loopback_is_followed() -> Test {
    let server = Server::start(|path| match path {
        "/evil" => Reply::Redirect("http://evil.example/x".to_owned()),
        "/secure" => Reply::Redirect("https://evil.example/x".to_owned()),
        "/hop" => Reply::Redirect("/target".to_owned()),
        _ => Reply::Body(b"target".to_vec()),
    })?;
    let dir = Temp::new("loop-redirect")?;
    let transport = HttpTransport::loopback_http_for_tests();
    for path in ["/evil", "/secure"] {
        let error = fetch(
            &server.url(path),
            dir.path(),
            &Options::default(),
            &transport,
        )
        .err()
        .ok_or_else(|| format!("{path} was followed"))?;
        assert_eq!(error.code(), codes::REDIRECT_REFUSED, "{path}: {error}");
    }
    assert!(dir.listing()?.is_empty());
    let got = fetch(
        &server.url("/hop"),
        dir.path(),
        &Options::default(),
        &transport,
    )
    .map_err(|e| e.render())?;
    assert_eq!(fs::read(got.path)?, b"target");
    Ok(())
}

fn small_limits() -> Options {
    Options {
        limits: Limits {
            max_download_bytes: 1000,
            ..Limits::default()
        },
        offline: false,
    }
}

#[test]
fn a_download_over_the_byte_limit_is_refused_and_leaves_no_file() -> Test {
    let server = Server::start(|path| match path {
        "/declared" => Reply::Body(vec![7; 5000]),
        _ => Reply::Endless(7),
    })?;
    let transport = HttpTransport::loopback_http_for_tests();
    for path in ["/declared", "/endless"] {
        let dir = Temp::new("limit")?;
        let error = fetch(&server.url(path), dir.path(), &small_limits(), &transport)
            .err()
            .ok_or_else(|| format!("{path} was accepted"))?;
        assert_eq!(error.code(), codes::LIMIT_DOWNLOAD, "{path}: {error}");
        let text = error.to_string();
        assert!(text.contains("max_download_bytes"), "{text}");
        assert!(text.contains("1000"), "{text}");
        assert!(dir.listing()?.is_empty(), "{path}: {:?}", dir.listing()?);
    }
    // Exactly at the limit is fine.
    let exact = Server::start(|_| Reply::Body(vec![1; 1000]))?;
    let dir = Temp::new("limit-exact")?;
    fetch(&exact.url("/x"), dir.path(), &small_limits(), &transport).map_err(|e| e.render())?;
    Ok(())
}

#[test]
fn an_in_memory_body_over_the_limit_is_refused_even_when_it_lies_about_its_length() -> Test {
    // The memory transport tells the truth about the length; a transport that does not
    // is covered by the endless loopback body above. This one is over by a single byte.
    let transport = Memory::new().route("https://a.example/x", Mem::Ok(vec![0; 1001]));
    let dir = Temp::new("limit-memory")?;
    let error = fetch(
        "https://a.example/x",
        dir.path(),
        &small_limits(),
        &transport,
    )
    .err()
    .ok_or("accepted")?;
    assert_eq!(error.code(), codes::LIMIT_DOWNLOAD);
    assert!(dir.listing()?.is_empty());
    Ok(())
}

fn quick_idle() -> Options {
    Options {
        limits: Limits {
            idle_timeout: Duration::from_millis(300),
            connect_timeout: Duration::from_secs(5),
            ..Limits::default()
        },
        offline: false,
    }
}

#[test]
fn a_stalled_server_hits_the_idle_timeout() -> Test {
    let server = Server::start(|path| match path {
        "/silent" => Reply::Silent,
        _ => Reply::Stall {
            promised: 100_000,
            sent: vec![9; 10],
        },
    })?;
    let transport = HttpTransport::loopback_http_for_tests();
    for path in ["/silent", "/stall"] {
        let dir = Temp::new("idle")?;
        let started = Instant::now();
        let error = fetch(&server.url(path), dir.path(), &quick_idle(), &transport)
            .err()
            .ok_or_else(|| format!("{path} finished"))?;
        assert_eq!(error.code(), codes::TIMEOUT, "{path}: {error}");
        assert!(error.to_string().contains("idle_timeout"), "{error}");
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{path} took {:?}",
            started.elapsed()
        );
        assert!(dir.listing()?.is_empty(), "{path}: {:?}", dir.listing()?);
    }
    Ok(())
}

#[test]
fn an_error_status_and_a_refused_connection_are_errors_with_no_file() -> Test {
    let server = Server::start(|_| Reply::Status(404))?;
    let dir = Temp::new("status")?;
    let error = fetch(
        &server.url("/missing"),
        dir.path(),
        &Options::default(),
        &HttpTransport::loopback_http_for_tests(),
    )
    .err()
    .ok_or("a 404 was accepted")?;
    assert_eq!(error.code(), codes::HTTP_STATUS, "{error}");
    assert!(error.to_string().contains("404"), "{error}");

    let closed = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        listener.local_addr()?.port()
    };
    let error = fetch(
        &format!("http://127.0.0.1:{closed}/x"),
        dir.path(),
        &Options::default(),
        &HttpTransport::loopback_http_for_tests(),
    )
    .err()
    .ok_or("a closed port answered")?;
    assert_eq!(error.code(), codes::NETWORK, "{error}");
    assert!(dir.listing()?.is_empty());
    Ok(())
}

#[test]
fn an_offline_call_refuses_without_a_connection() -> Test {
    let server = Server::start(|_| Reply::Body(b"never".to_vec()))?;
    let dir = Temp::new("offline")?;
    let options = Options {
        offline: true,
        ..Options::default()
    };
    let error = fetch(
        &server.url("/x"),
        dir.path(),
        &options,
        &HttpTransport::loopback_http_for_tests(),
    )
    .err()
    .ok_or("an offline call downloaded")?;
    assert_eq!(error.code(), codes::OFFLINE, "{error}");
    assert!(error.to_string().contains("CODEBASE_OFFLINE"), "{error}");
    let memory = Memory::new().route("https://a.example/x", Mem::Ok(b"x".to_vec()));
    let error = fetch("https://a.example/x", dir.path(), &options, &memory)
        .err()
        .ok_or("an offline call downloaded")?;
    assert_eq!(error.code(), codes::OFFLINE);
    assert!(memory.requests().is_empty());
    assert_eq!(server.connections(), 0);
    assert!(dir.listing()?.is_empty());
    Ok(())
}

/// The tests below set an environment variable for one fetch. The test process cannot do that
/// (`set_var` is unsafe), so it runs this binary again on `child` with the variables set.
fn run_child(mode: &str, server: &Server, env: &[(&str, &str)]) -> Result<(), Box<dyn Error>> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["--exact", "child", "--include-ignored", "--nocapture"])
        .env("CODEBASE_FETCH_CHILD_MODE", mode)
        .env("CODEBASE_FETCH_CHILD_PORT", server.port().to_string());
    for name in [
        "CODEBASE_OFFLINE",
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "NO_PROXY",
        "no_proxy",
    ] {
        command.env_remove(name);
    }
    for (name, value) in env {
        command.env(name, value);
    }
    let output = command.output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "child `{mode}` failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .into())
}

#[test]
#[ignore = "run by the tests that need an environment variable"]
fn child() -> Test {
    let mode = std::env::var("CODEBASE_FETCH_CHILD_MODE")?;
    let port = std::env::var("CODEBASE_FETCH_CHILD_PORT")?;
    let dir = Temp::new("child")?;
    let options = Options::from_env();
    let (url, transport, want) = match mode.as_str() {
        "offline" => (
            format!("http://127.0.0.1:{port}/x"),
            HttpTransport::loopback_http_for_tests(),
            codes::OFFLINE,
        ),
        // `acme.invalid` never resolves: only a proxy can answer for it, and this one refuses.
        "proxy" => (
            "https://acme.invalid/x".to_owned(),
            HttpTransport::new(),
            codes::NETWORK,
        ),
        other => return Err(format!("unknown mode {other}").into()),
    };
    let error = fetch(&url, dir.path(), &options, &transport)
        .err()
        .ok_or("the fetch succeeded")?;
    assert_eq!(error.code(), want, "{error}");
    Ok(())
}

#[test]
fn codebase_offline_in_the_environment_refuses_without_a_connection() -> Test {
    let server = Server::start(|_| Reply::Body(b"never".to_vec()))?;
    run_child("offline", &server, &[("CODEBASE_OFFLINE", "1")])?;
    assert_eq!(server.connections(), 0);
    Ok(())
}

#[test]
fn the_proxy_variables_are_honoured() -> Test {
    for variable in ["HTTPS_PROXY", "https_proxy"] {
        let server = Server::start(|_| Reply::Status(403))?;
        let proxy = format!("http://127.0.0.1:{}", server.port());
        run_child("proxy", &server, &[(variable, &proxy)])?;
        assert_eq!(server.connections(), 1, "{variable}");
        let requests = server.requests();
        assert!(
            requests
                .iter()
                .any(|r| r.starts_with("CONNECT acme.invalid:443")),
            "{variable}: {requests:?}"
        );
    }
    // NO_PROXY keeps a host off the proxy.
    let server = Server::start(|_| Reply::Status(403))?;
    let proxy = format!("http://127.0.0.1:{}", server.port());
    run_child(
        "proxy",
        &server,
        &[("HTTPS_PROXY", &proxy), ("NO_PROXY", "acme.invalid")],
    )?;
    assert_eq!(server.connections(), 0);
    Ok(())
}
