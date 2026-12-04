//! MIS-0052, milestone J4 (client side): one completed check run per `POST`, against a local
//! server on `127.0.0.1`. The retry and rate-limit rules, the headers, the refusal of a
//! redirect and the token rules are those of `client.rs`, and hold for this request too.

#[path = "common/server.rs"]
mod server;

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

use codebase_github::{API_VERSION, Client, Fallback, Posting, Sleeper, Token, codes};
use server::{Reply, Server};

type Test = Result<(), Box<dyn Error>>;

const CANARY: &str = "codebase-canary-token-not-a-secret-7f3a";
const BASE: &str = "https://github.example/api/v3";
const REPO: &str = "octo/demo";
const CREATED: &str = r#"{"id": 777, "status": "completed"}"#;
const PATH: &str = "POST /github.example/api/v3/repos/octo/demo/check-runs";

#[derive(Clone, Default)]
struct Recorder(Rc<RefCell<Vec<Duration>>>);

impl Sleeper for Recorder {
    fn sleep(&self, duration: Duration) {
        self.0.borrow_mut().push(duration);
    }
}

fn client(server: &Server, sleeper: &Recorder) -> Result<Client, Box<dyn Error>> {
    Ok(Client::loopback_for_tests(
        BASE,
        Token::new(CANARY).ok_or("a token")?,
        Box::new(sleeper.clone()),
        server.port(),
    )?)
}

fn body() -> String {
    serde_json::json!({
        "name": "check / fmt", "head_sha": "a".repeat(40), "status": "completed",
        "conclusion": "success", "output": {"title": "successful in 1.2s", "summary": "- a#fmt: ok"}
    })
    .to_string()
}

fn fallback(posting: Posting) -> Result<Fallback, Box<dyn Error>> {
    match posting {
        Posting::Fallback(fallback) => Ok(fallback),
        Posting::Posted { id } => Err(format!("posted as {id}").into()),
    }
}

fn paths(server: &Server) -> Vec<String> {
    server
        .requests()
        .iter()
        .map(|r| format!("{} {}", r.method, r.path))
        .collect()
}

#[test]
fn one_post_sends_the_body_as_it_is_with_the_headers_of_the_client() -> Test {
    let server = Server::start(|_, _| Reply::new(201, CREATED))?;
    let sleeper = Recorder::default();
    let sent = body();
    assert_eq!(
        client(&server, &sleeper)?.post_completed_check_run(REPO, &sent),
        Posting::Posted { id: 777 }
    );
    let requests = server.requests();
    assert_eq!(paths(&server), vec![PATH]);
    let request = requests.first().ok_or("no request")?;
    assert_eq!(request.body, sent);
    assert!(request.raw.contains(CANARY), "the token is sent to the API");
    assert!(server.connections() >= 1);
    assert_eq!(
        request.header("accept"),
        Some("application/vnd.github+json")
    );
    assert_eq!(request.header("x-github-api-version"), Some(API_VERSION));
    assert_eq!(
        request.header("authorization"),
        Some(format!("Bearer {CANARY}").as_str())
    );
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert!(sleeper.0.borrow().is_empty());
    Ok(())
}

#[test]
fn a_refusal_is_not_retried_and_names_the_check_run_codes() -> Test {
    for status in [403, 404] {
        let server = Server::start(move |_, _| {
            Reply::new(
                status,
                r#"{"message": "Resource not accessible by integration"}"#,
            )
        })?;
        let sleeper = Recorder::default();
        let fallback =
            fallback(client(&server, &sleeper)?.post_completed_check_run(REPO, &body()))?;
        assert_eq!(fallback.code, codes::CHECKS_NOT_PERMITTED, "{status}");
        assert!(fallback.reason.contains(&status.to_string()));
        assert_eq!(paths(&server), vec![PATH], "no retry");
        assert!(sleeper.0.borrow().is_empty());
    }
    Ok(())
}

#[test]
fn a_server_error_is_retried_once_then_gives_the_api_code() -> Test {
    let server = Server::start(|index, _| match index {
        0 => Reply::new(500, "{}"),
        _ => Reply::new(201, CREATED),
    })?;
    let sleeper = Recorder::default();
    assert_eq!(
        client(&server, &sleeper)?.post_completed_check_run(REPO, &body()),
        Posting::Posted { id: 777 }
    );
    assert_eq!(*sleeper.0.borrow(), vec![Duration::from_secs(1)]);
    assert_eq!(paths(&server), vec![PATH, PATH]);

    let server = Server::start(|_, _| Reply::new(502, r#"{"message": "bad gateway"}"#))?;
    let sleeper = Recorder::default();
    let fallback = fallback(client(&server, &sleeper)?.post_completed_check_run(REPO, &body()))?;
    assert_eq!(fallback.code, codes::CHECKS_API_FAILED);
    assert_eq!(paths(&server), vec![PATH, PATH]);
    Ok(())
}

#[test]
fn a_rate_limit_is_waited_for_once() -> Test {
    let server = Server::start(|index, _| match index {
        0 => Reply::new(429, r#"{"message": "slow down"}"#).header("retry-after", "2"),
        _ => Reply::new(201, CREATED),
    })?;
    let sleeper = Recorder::default();
    assert_eq!(
        client(&server, &sleeper)?.post_completed_check_run(REPO, &body()),
        Posting::Posted { id: 777 }
    );
    assert_eq!(*sleeper.0.borrow(), vec![Duration::from_secs(2)]);
    Ok(())
}

#[test]
fn a_redirect_is_not_followed_and_the_token_goes_nowhere_else() -> Test {
    let target = Server::start(|_, _| Reply::new(201, CREATED))?;
    let port = target.port();
    let server = Server::start(move |_, _| {
        Reply::new(307, "").header("location", &format!("http://127.0.0.1:{port}/elsewhere"))
    })?;
    let sleeper = Recorder::default();
    let fallback = fallback(client(&server, &sleeper)?.post_completed_check_run(REPO, &body()))?;
    assert_eq!(fallback.code, codes::CHECKS_API_FAILED);
    assert_eq!(paths(&server), vec![PATH]);
    assert!(target.requests().is_empty(), "the redirect was followed");
    Ok(())
}

#[test]
fn an_answer_without_an_id_and_a_bad_repository_fall_back_without_the_token() -> Test {
    let server = Server::start(|_, _| Reply::new(201, "{}"))?;
    let sleeper = Recorder::default();
    let first = fallback(client(&server, &sleeper)?.post_completed_check_run(REPO, &body()))?;
    assert_eq!(first.code, codes::CHECKS_API_FAILED);
    let second =
        fallback(client(&server, &sleeper)?.post_completed_check_run("not a repository", &body()))?;
    assert_eq!(second.code, codes::CHECKS_MISSING_INPUT);
    assert_eq!(
        server.requests().len(),
        1,
        "nothing sent for a bad repository"
    );
    assert!(!format!("{first:?}{second:?}").contains(CANARY));
    Ok(())
}

#[test]
fn a_server_that_echoes_the_token_does_not_make_it_shown() -> Test {
    let echo = format!(r#"{{"message": "Bad credentials: Bearer {CANARY} ({CANARY})"}}"#);
    for status in [401, 403, 404, 422, 500] {
        let text = echo.clone();
        let server = Server::start(move |_, _| Reply::new(status, &text).header("x-echo", CANARY))?;
        let sleeper = Recorder::default();
        let fallback =
            fallback(client(&server, &sleeper)?.post_completed_check_run(REPO, &body()))?;
        assert!(!format!("{fallback:?}").contains(CANARY), "{status}");
        assert!(fallback.reason.contains("***"), "{}", fallback.reason);
    }
    Ok(())
}
