//! MIS-0040, milestone J3: the Checks API client against a local server on `127.0.0.1`. No test
//! reaches the network: the production constructor is only checked for what it refuses, and
//! every request goes through the loopback route of the tests.
//!
//! The token is an obviously fake canary; it must never appear in a `Debug` output, an error or
//! a message, also when the server echoes it back.

#[path = "common/server.rs"]
mod server;

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use codebase_github::{
    API_VERSION, Bodies, Client, DEFAULT_API_URL, Fallback, MESSAGE_MAX_CHARS, Posting, Sleeper,
    Token, codes,
};
use serde_json::{Value, json};
use server::{Reply, Request, Server};

type Test = Result<(), Box<dyn Error>>;

const CANARY: &str = "codebase-canary-token-not-a-secret-7f3a";
const BASE: &str = "https://github.example/api/v3";
const REPO: &str = "octo/demo";
const CREATED: &str = r#"{"id": 4242, "status": "in_progress"}"#;

/// A sleeper that records what it was asked and does not sleep.
#[derive(Clone, Default)]
struct Recorder(Rc<RefCell<Vec<Duration>>>);

impl Sleeper for Recorder {
    fn sleep(&self, duration: Duration) {
        self.0.borrow_mut().push(duration);
    }
}

impl Recorder {
    fn asked(&self) -> Vec<Duration> {
        self.0.borrow().clone()
    }
}

fn token() -> Result<Token, Box<dyn Error>> {
    Ok(Token::new(CANARY).ok_or("a token")?)
}

fn client(server: &Server, sleeper: &Recorder) -> Result<Client, Box<dyn Error>> {
    Ok(Client::loopback_for_tests(
        BASE,
        token()?,
        Box::new(sleeper.clone()),
        server.port(),
    )?)
}

/// `count` annotations in batches of 50, as the binary builds them: the last body completes.
fn bodies(count: usize) -> (String, Vec<String>, String) {
    let create =
        json!({"name": "codebase check", "head_sha": "a".repeat(40), "status": "in_progress"})
            .to_string();
    let annotations: Vec<Value> = (0..count)
        .map(|n| json!({"path": format!("f{n}"), "start_line": 1, "end_line": 1, "annotation_level": "failure", "message": "m"}))
        .collect();
    let chunks: Vec<&[Value]> = annotations.chunks(50).collect();
    let mut updates: Vec<String> = chunks
        .iter()
        .enumerate()
        .map(|(position, chunk)| {
            let mut body = json!({"output": {"title": "t", "summary": "s", "annotations": chunk}});
            if position + 1 == chunks.len()
                && let Some(object) = body.as_object_mut()
            {
                object.insert("status".to_owned(), json!("completed"));
                object.insert("conclusion".to_owned(), json!("failure"));
            }
            body.to_string()
        })
        .collect();
    let complete =
        json!({"status": "completed", "conclusion": "failure", "output": {"title": "t", "summary": "s"}})
            .to_string();
    if updates.is_empty() {
        updates.push(complete.clone());
    }
    (create, updates, complete)
}

fn post(client: &Client, count: usize) -> Posting {
    let (create, updates, complete) = bodies(count);
    client.post_check_run(
        REPO,
        &Bodies {
            create: &create,
            updates: &updates,
            complete: &complete,
        },
    )
}

fn fallback(posting: Posting) -> Result<Fallback, Box<dyn Error>> {
    match posting {
        Posting::Fallback(fallback) => Ok(fallback),
        Posting::Posted { id } => Err(format!("posted as {id}, a fallback was expected").into()),
    }
}

/// Neither the requests' text seen from outside nor any `Debug` or message carries the canary.
fn assert_no_canary(text: &str) {
    assert!(!text.contains(CANARY), "the token leaked: {text}");
}

fn methods(server: &Server) -> Vec<String> {
    server
        .requests()
        .iter()
        .map(|r| format!("{} {}", r.method, r.path))
        .collect()
}

const CREATE_PATH: &str = "POST /github.example/api/v3/repos/octo/demo/check-runs";
const UPDATE_PATH: &str = "PATCH /github.example/api/v3/repos/octo/demo/check-runs/4242";

#[test]
fn a_check_run_is_created_then_updated_in_batches() -> Test {
    let server = Server::start(|index, _| {
        if index == 0 {
            Reply::new(201, CREATED)
        } else {
            Reply::new(200, "{}")
        }
    })?;
    let sleeper = Recorder::default();
    let client = client(&server, &sleeper)?;
    let (create, updates, complete) = bodies(120);
    let posting = client.post_check_run(
        REPO,
        &Bodies {
            create: &create,
            updates: &updates,
            complete: &complete,
        },
    );
    assert_eq!(posting, Posting::Posted { id: 4242 });
    assert_eq!(
        methods(&server),
        vec![CREATE_PATH, UPDATE_PATH, UPDATE_PATH, UPDATE_PATH]
    );
    let requests = server.requests();
    let sent: Vec<&str> = requests.iter().map(|r| r.body.as_str()).collect();
    let mut expected = vec![create.as_str()];
    expected.extend(updates.iter().map(String::as_str));
    assert_eq!(sent, expected, "the bodies, unchanged and in order");
    for (position, request) in requests.iter().enumerate().skip(1) {
        let body: Value = serde_json::from_str(&request.body)?;
        let count = body
            .pointer("/output/annotations")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        assert!(count <= 50);
        let last = position + 1 == requests.len();
        assert_eq!(
            body.get("status").and_then(Value::as_str),
            last.then_some("completed")
        );
        assert_eq!(
            body.get("conclusion").and_then(Value::as_str),
            last.then_some("failure")
        );
    }
    for request in &requests {
        assert_headers(request);
    }
    assert!(sleeper.asked().is_empty());
    Ok(())
}

/// The headers of F9, the token as a bearer and nothing that names the machine.
fn assert_headers(request: &Request) {
    assert_eq!(
        request.header("accept"),
        Some("application/vnd.github+json")
    );
    assert_eq!(request.header("x-github-api-version"), Some(API_VERSION));
    assert_eq!(API_VERSION, "2026-03-10");
    assert_eq!(
        request.header("user-agent"),
        Some(concat!("codebase/", env!("CARGO_PKG_VERSION")))
    );
    assert_eq!(
        request.header("authorization"),
        Some(format!("Bearer {CANARY}").as_str())
    );
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert_eq!(request.header("cookie"), None);
}

#[test]
fn with_no_annotation_one_patch_completes_the_run() -> Test {
    let server = Server::start(|index, _| {
        if index == 0 {
            Reply::new(201, CREATED)
        } else {
            Reply::new(200, "{}")
        }
    })?;
    let sleeper = Recorder::default();
    assert_eq!(
        post(&client(&server, &sleeper)?, 0),
        Posting::Posted { id: 4242 }
    );
    assert_eq!(methods(&server), vec![CREATE_PATH, UPDATE_PATH]);
    Ok(())
}

#[test]
fn a_token_that_cannot_write_gives_the_fallback_and_no_patch() -> Test {
    for status in [403, 404] {
        let server = Server::start(move |_, _| {
            Reply::new(
                status,
                r#"{"message": "Resource not accessible by integration", "documentation_url": "https://docs.github.example"}"#,
            )
        })?;
        let sleeper = Recorder::default();
        let fallback = fallback(post(&client(&server, &sleeper)?, 3))?;
        assert_eq!(fallback.code, codes::NOT_PERMITTED, "{status}");
        assert!(!fallback.created);
        assert_eq!(fallback.sent_updates, 0);
        assert!(
            fallback
                .reason
                .contains("Resource not accessible by integration"),
            "{}",
            fallback.reason
        );
        assert!(fallback.reason.contains(&status.to_string()));
        assert_eq!(methods(&server), vec![CREATE_PATH], "no PATCH, no retry");
        assert!(sleeper.asked().is_empty());
    }
    Ok(())
}

#[test]
fn a_429_is_retried_once_after_its_retry_after() -> Test {
    let server = Server::start(|index, _| match index {
        0 => Reply::new(429, r#"{"message": "slow down"}"#).header("retry-after", "1"),
        1 => Reply::new(201, CREATED),
        _ => Reply::new(200, "{}"),
    })?;
    let sleeper = Recorder::default();
    assert_eq!(
        post(&client(&server, &sleeper)?, 1),
        Posting::Posted { id: 4242 }
    );
    assert_eq!(sleeper.asked(), vec![Duration::from_secs(1)]);
    assert_eq!(
        methods(&server),
        vec![CREATE_PATH, CREATE_PATH, UPDATE_PATH]
    );
    Ok(())
}

#[test]
fn a_second_429_gives_the_fallback() -> Test {
    let server = Server::start(|_, _| {
        Reply::new(429, r#"{"message": "slow down"}"#).header("retry-after", "1")
    })?;
    let sleeper = Recorder::default();
    let fallback = fallback(post(&client(&server, &sleeper)?, 1))?;
    assert_eq!(fallback.code, codes::API_FAILED);
    assert!(fallback.reason.contains("429"), "{}", fallback.reason);
    assert_eq!(sleeper.asked(), vec![Duration::from_secs(1)]);
    assert_eq!(methods(&server), vec![CREATE_PATH, CREATE_PATH]);
    Ok(())
}

#[test]
fn a_403_rate_limit_is_retried_and_is_not_a_refusal() -> Test {
    let server = Server::start(|index, _| match index {
        0 => Reply::new(403, r#"{"message": "API rate limit exceeded"}"#)
            .header("x-ratelimit-remaining", "0")
            .header("retry-after", "2"),
        1 => Reply::new(201, CREATED),
        _ => Reply::new(200, "{}"),
    })?;
    let sleeper = Recorder::default();
    assert_eq!(
        post(&client(&server, &sleeper)?, 1),
        Posting::Posted { id: 4242 }
    );
    assert_eq!(sleeper.asked(), vec![Duration::from_secs(2)]);
    Ok(())
}

#[test]
fn a_rate_limit_reset_is_waited_for_when_it_is_near() -> Test {
    let reset = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() + 5;
    let server = Server::start(move |index, _| match index {
        0 => Reply::new(429, "{}")
            .header("x-ratelimit-remaining", "0")
            .header("x-ratelimit-reset", &reset.to_string()),
        1 => Reply::new(201, CREATED),
        _ => Reply::new(200, "{}"),
    })?;
    let sleeper = Recorder::default();
    assert_eq!(
        post(&client(&server, &sleeper)?, 1),
        Posting::Posted { id: 4242 }
    );
    let asked = sleeper.asked();
    assert_eq!(asked.len(), 1);
    assert!(
        asked
            .iter()
            .all(|d| *d >= Duration::from_secs(1) && *d <= Duration::from_secs(6)),
        "{asked:?}"
    );
    Ok(())
}

#[test]
fn a_wait_of_more_than_60_seconds_is_not_waited_for() -> Test {
    let far = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() + 3_600;
    for reply in [
        Reply::new(429, "{}").header("retry-after", "61"),
        Reply::new(403, "{}")
            .header("x-ratelimit-remaining", "0")
            .header("x-ratelimit-reset", &far.to_string()),
        // A 429 that says nothing of when to come back.
        Reply::new(429, "{}"),
    ] {
        let reply = std::sync::Mutex::new(Some(reply));
        let server = Server::start(move |_, _| {
            reply
                .lock()
                .ok()
                .and_then(|mut reply| reply.take())
                .unwrap_or_else(|| Reply::new(201, CREATED))
        })?;
        let sleeper = Recorder::default();
        let fallback = fallback(post(&client(&server, &sleeper)?, 1))?;
        assert_eq!(fallback.code, codes::API_FAILED);
        assert!(sleeper.asked().is_empty());
        assert_eq!(methods(&server), vec![CREATE_PATH]);
    }
    Ok(())
}

#[test]
fn a_500_is_retried_once_after_a_second() -> Test {
    let server = Server::start(|index, _| match index {
        0 => Reply::new(500, "{}"),
        1 => Reply::new(201, CREATED),
        _ => Reply::new(200, "{}"),
    })?;
    let sleeper = Recorder::default();
    assert_eq!(
        post(&client(&server, &sleeper)?, 1),
        Posting::Posted { id: 4242 }
    );
    assert_eq!(sleeper.asked(), vec![Duration::from_secs(1)]);

    let server = Server::start(|_, _| Reply::new(502, "{}"))?;
    let sleeper = Recorder::default();
    let fallback = fallback(post(&client(&server, &sleeper)?, 1))?;
    assert_eq!(fallback.code, codes::API_FAILED);
    assert_eq!(methods(&server), vec![CREATE_PATH, CREATE_PATH]);
    assert_eq!(sleeper.asked(), vec![Duration::from_secs(1)]);
    Ok(())
}

#[test]
fn a_redirect_is_not_followed() -> Test {
    let elsewhere = Server::start(|_, _| Reply::new(201, CREATED))?;
    let location = format!(
        "http://127.0.0.1:{}/github.example/api/v3/repos/octo/demo/check-runs",
        elsewhere.port()
    );
    let server = Server::start(move |_, _| Reply::new(301, "").header("location", &location))?;
    let sleeper = Recorder::default();
    let fallback = fallback(post(&client(&server, &sleeper)?, 1))?;
    assert_eq!(fallback.code, codes::API_FAILED);
    assert!(fallback.reason.contains("301"), "{}", fallback.reason);
    assert_eq!(methods(&server), vec![CREATE_PATH], "not retried");
    assert_eq!(elsewhere.connections(), 0, "the Location received nothing");
    Ok(())
}

#[test]
fn a_refused_connection_falls_back() -> Test {
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        listener.local_addr()?.port()
    };
    let sleeper = Recorder::default();
    let client = Client::loopback_for_tests(BASE, token()?, Box::new(sleeper.clone()), port)?;
    let fallback = fallback(post(&client, 1))?;
    assert_eq!(fallback.code, codes::API_FAILED);
    assert!(!fallback.created);
    assert_eq!(sleeper.asked(), vec![Duration::from_secs(1)], "one retry");
    assert_no_canary(&format!("{fallback:?} {}", fallback.reason));
    Ok(())
}

#[test]
fn a_batch_that_fails_leaves_the_rest_and_completes_the_run() -> Test {
    let server = Server::start(|index, _| match index {
        0 => Reply::new(201, CREATED),
        2 => Reply::new(422, r#"{"message": "Validation Failed"}"#),
        _ => Reply::new(200, "{}"),
    })?;
    let sleeper = Recorder::default();
    let (create, updates, complete) = bodies(120);
    let fallback = fallback(client(&server, &sleeper)?.post_check_run(
        REPO,
        &Bodies {
            create: &create,
            updates: &updates,
            complete: &complete,
        },
    ))?;
    assert_eq!(fallback.code, codes::PARTIAL);
    assert!(fallback.created);
    assert_eq!(fallback.sent_updates, 1);
    assert!(fallback.completed);
    assert!(
        fallback.reason.contains("Validation Failed"),
        "{}",
        fallback.reason
    );
    let requests = server.requests();
    assert_eq!(
        methods(&server),
        vec![CREATE_PATH, UPDATE_PATH, UPDATE_PATH, UPDATE_PATH]
    );
    assert_eq!(
        requests.last().map(|r| r.body.as_str()),
        Some(complete.as_str()),
        "the run is completed with no annotation"
    );
    Ok(())
}

#[test]
fn an_answer_without_an_id_falls_back() -> Test {
    let server = Server::start(|_, _| Reply::new(201, r#"{"status": "in_progress"}"#))?;
    let sleeper = Recorder::default();
    let fallback = fallback(post(&client(&server, &sleeper)?, 1))?;
    assert_eq!(fallback.code, codes::API_FAILED);
    assert_eq!(methods(&server), vec![CREATE_PATH]);
    Ok(())
}

#[test]
fn a_repository_that_is_not_owner_slash_name_sends_nothing() -> Test {
    let server = Server::start(|_, _| Reply::new(201, CREATED))?;
    let sleeper = Recorder::default();
    let client = client(&server, &sleeper)?;
    let (create, updates, complete) = bodies(1);
    for repository in [
        "",
        "octo",
        "octo/demo/x",
        "../x",
        "octo/..",
        "o?x/y",
        "o/y#z",
        "a b/c",
    ] {
        let fallback = fallback(client.post_check_run(
            repository,
            &Bodies {
                create: &create,
                updates: &updates,
                complete: &complete,
            },
        ))?;
        assert_eq!(fallback.code, codes::MISSING_INPUT, "{repository}");
    }
    assert_eq!(server.connections(), 0);
    Ok(())
}

/// Fix round 1 (B1): a refused base URL that carries the token (or any secret) is not quoted
/// back. Each URL below is refused; neither its error, nor its `Debug`, holds the canary.
#[test]
fn a_refused_base_url_does_not_show_the_secret_it_carries() -> Test {
    for bad in [
        format!("https://x-access-token:{CANARY}@ghe.example/api/v3"),
        format!("https://{CANARY}@ghe.example/api/v3"),
        format!("https://ghe.example/api/v3?access_token={CANARY}"),
        format!("https://ghe.example/api/v3#{CANARY}"),
        format!("http://{CANARY}@ghe.example"),
        format!("http://ghe.example/api?token={CANARY}"),
        format!("ftp://ghe.example/{CANARY}"),
        CANARY.to_owned(),
        format!("https://ghe.example/{CANARY}/../x"),
    ] {
        for error in [
            Client::new(&bad, token()?, Box::new(Recorder::default())).err(),
            Client::loopback_for_tests(&bad, token()?, Box::new(Recorder::default()), 1).err(),
        ] {
            let error = error.ok_or(format!("a URL with the canary is refused: {bad}"))?;
            assert_eq!(error.code, codes::BASE_URL);
            assert_no_canary(&format!("{error:?} {error} {}", error.message));
            // Not even a piece of it.
            assert!(!error.message.contains("canary"), "{}", error.message);
        }
    }
    Ok(())
}

#[test]
fn the_production_constructor_takes_https_urls_only() -> Test {
    assert_eq!(DEFAULT_API_URL, "https://api.github.com");
    for good in [
        DEFAULT_API_URL,
        "https://github.example/api/v3/",
        "https://ghe.example:8443",
    ] {
        let client = Client::new(good, token()?, Box::new(Recorder::default()));
        assert!(client.is_ok(), "{good}: {client:?}");
    }
    for bad in [
        "http://github.example",
        "https://user:pass@github.example",
        "https://user@github.example",
        "https://github.example/api?x=1",
        "https://github.example/api#x",
        "not a url",
        "https://",
        "https:///api",
        "ftp://github.example",
        "",
    ] {
        let error = Client::new(bad, token()?, Box::new(Recorder::default())).err();
        let error = error.ok_or(format!("`{bad}` is refused"))?;
        assert_eq!(error.code, codes::BASE_URL, "{bad}");
        assert_no_canary(&format!("{error:?} {error}"));
        // The loopback route of the tests checks the URL the same way.
        let loopback =
            Client::loopback_for_tests(bad, token()?, Box::new(Recorder::default()), 1).err();
        assert!(
            loopback.is_some(),
            "`{bad}` is refused by the loopback route too"
        );
    }
    Ok(())
}

#[test]
fn the_token_never_shows() -> Test {
    let token = token()?;
    assert_eq!(format!("{token:?}"), "Token(<redacted>)");
    assert_eq!(Token::new(""), None, "an empty token is no token");
    let sleeper = Recorder::default();
    let server = Server::start(|_, _| Reply::new(201, CREATED))?;
    let client = client(&server, &sleeper)?;
    assert_no_canary(&format!("{client:?}"));
    Ok(())
}

#[test]
fn a_server_that_echoes_the_token_does_not_make_it_shown() -> Test {
    let echo =
        format!(r#"{{"message": "Bad credentials: Bearer {CANARY} is not accepted ({CANARY})"}}"#);
    for status in [401, 403, 404, 422, 500] {
        let body = echo.clone();
        let server = Server::start(move |_, _| Reply::new(status, &body).header("x-echo", CANARY))?;
        let sleeper = Recorder::default();
        let fallback = fallback(post(&client(&server, &sleeper)?, 1))?;
        assert!(
            server.requests().iter().all(|r| r.raw.contains(CANARY)),
            "the token is sent to the API"
        );
        assert_no_canary(&format!("{fallback:?}"));
        assert_no_canary(&fallback.reason);
        assert!(fallback.reason.contains("***"), "{}", fallback.reason);
    }
    // And when it is in a batch that fails after the creation.
    let body = echo.clone();
    let server = Server::start(move |index, _| {
        if index == 0 {
            Reply::new(201, CREATED)
        } else {
            Reply::new(500, &body)
        }
    })?;
    let sleeper = Recorder::default();
    let fallback = fallback(post(&client(&server, &sleeper)?, 1))?;
    assert_eq!(fallback.code, codes::PARTIAL);
    assert_no_canary(&format!("{fallback:?} {}", fallback.reason));
    Ok(())
}

#[test]
fn a_message_of_the_api_is_cut_to_200_characters() -> Test {
    assert_eq!(MESSAGE_MAX_CHARS, 200);
    let long = format!(r#"{{"message": "{}\u001b[31m"}}"#, "x".repeat(1_000));
    let server = Server::start(move |_, _| Reply::new(422, &long))?;
    let sleeper = Recorder::default();
    let fallback = fallback(post(&client(&server, &sleeper)?, 1))?;
    let quoted = fallback
        .reason
        .split('`')
        .nth(1)
        .ok_or("the API's message is quoted")?;
    assert!(quoted.chars().count() <= 200, "{quoted}");
    assert!(!fallback.reason.contains('\u{1b}'), "no control character");
    Ok(())
}
