//! The GitHub Checks API client of `codebase check --annotate github` (MIS-0040, `docs/ci.md`).
//! The facts it relies on are those of `research/github-reporting-limits.md` (F1, F2, F8, F9).
//!
//! It creates a check run (`POST /repos/{owner}/{repo}/check-runs`), then sends the batches of
//! annotations by `PATCH /repos/{owner}/{repo}/check-runs/{id}`, the last one completing the
//! run. The bodies are built by `codebase-report` and sent as they are. When the API cannot be
//! used, it says why ([`Fallback`]) and the binary prints workflow commands instead.
//!
//! The token:
//!
//! - is held in [`Token`], which has no `Display` and whose `Debug` is `Token(<redacted>)`, and
//!   is turned into a header value in one function only (`authorization`);
//! - is read from `GITHUB_TOKEN` only, never from a file, an argument or the repository;
//! - is sent to the base URL and nowhere else: `https://` only, no credential or query in it,
//!   no redirect followed;
//! - never reaches a message: every text that comes from a response has each occurrence of the
//!   token replaced by `***`, its control characters escaped, and is cut to
//!   [`MESSAGE_MAX_CHARS`] characters.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

/// The base URL of the API when `GITHUB_API_URL` is not set.
pub const DEFAULT_API_URL: &str = "https://api.github.com";

/// The value of `X-GitHub-Api-Version` (F9: the newest supported version on 2026-12-03).
pub const API_VERSION: &str = "2026-03-10";

/// The longest text of a response that a message quotes.
pub const MESSAGE_MAX_CHARS: usize = 200;

/// The longest time one request may take, connection included.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// How long a wait before a retry sleeps between two looks at the stop flag.
const STOP_POLL: Duration = Duration::from_millis(100);

/// The longest wait before the one retry of a rate-limited request.
const MAX_WAIT: Duration = Duration::from_secs(60);

/// The wait before the one retry of a server error or a connection failure.
const ERROR_WAIT: Duration = Duration::from_secs(1);

/// The largest response body read.
const BODY_LIMIT: u64 = 1024 * 1024;

/// The error codes of the client, `CBK-0542` onwards (`CBK-0540` and `CBK-0541` are those of
/// the SARIF output, in `codebase-report`). Each is described once in `docs/ci.md`.
pub mod codes {
    /// The token, the repository or the commit is missing or unusable: nothing was sent.
    pub const MISSING_INPUT: &str = "CBK-0542";
    /// The API refused to create the check run: the token cannot write checks (403) or does
    /// not see the repository (404), as for a pull request from a fork (F8).
    pub const NOT_PERMITTED: &str = "CBK-0543";
    /// The API could not be used: a connection failure, a server error, a rate limit, a
    /// redirect or another answer, after the one retry the case allows.
    pub const API_FAILED: &str = "CBK-0544";
    /// A batch of annotations failed after the check run was created: the findings not yet
    /// sent are printed as workflow commands.
    pub const PARTIAL: &str = "CBK-0545";
    /// `GITHUB_API_URL` is not an `https://` URL without credentials, query or fragment.
    pub const BASE_URL: &str = "CBK-0546";
    /// `--annotate github` with `--format json`, `sarif` or `github`: a usage error.
    pub const USAGE: &str = "CBK-0547";

    /// `codebase run --checks github` lacks an input (MIS-0052): the token, the repository,
    /// the commit or the base URL; nothing was sent.
    pub const CHECKS_MISSING_INPUT: &str = "CBK-0548";
    /// The creation of a completed check run was refused with `403` or `404`.
    pub const CHECKS_NOT_PERMITTED: &str = "CBK-0549";
    /// The API could not be used for a completed check run, after the one retry the case
    /// allows.
    pub const CHECKS_API_FAILED: &str = "CBK-0550";
    /// Some of the check runs of a run were posted and the rest were not.
    pub const CHECKS_PARTIAL: &str = "CBK-0551";

    /// Every code of this crate, in order.
    pub const ALL: [&str; 10] = [
        MISSING_INPUT,
        NOT_PERMITTED,
        API_FAILED,
        PARTIAL,
        BASE_URL,
        USAGE,
        CHECKS_MISSING_INPUT,
        CHECKS_NOT_PERMITTED,
        CHECKS_API_FAILED,
        CHECKS_PARTIAL,
    ];
}

/// A GitHub token. No `Display`; its `Debug` hides it.
#[derive(PartialEq, Eq)]
pub struct Token(String);

impl Token {
    /// The token `value`, `None` when it is empty.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        (!value.is_empty()).then_some(Self(value))
    }

    /// The token of `GITHUB_TOKEN`, the one place it is read from.
    #[must_use]
    pub fn from_env() -> Option<Self> {
        std::env::var("GITHUB_TOKEN").ok().and_then(Self::new)
    }

    /// The value of the `Authorization` header: the one place the token leaves this type.
    fn authorization(&self) -> String {
        format!("Bearer {}", self.0)
    }

    /// `text` with every occurrence of the token replaced by `***`.
    fn scrub(&self, text: &str) -> String {
        text.replace(self.0.as_str(), "***")
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(<redacted>)")
    }
}

/// How the client waits before a retry: the tests give one that records instead of sleeping.
pub trait Sleeper {
    fn sleep(&self, duration: Duration);
}

/// The sleeper of production: the thread sleeps.
#[derive(Clone, Copy, Debug, Default)]
pub struct ThreadSleeper;

impl Sleeper for ThreadSleeper {
    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

/// What stops the requests of a client (MIS-0060): a deadline, past which no request starts
/// and none runs, and a flag (the run's interrupt), looked at before each request and while it
/// waits before a retry. A request that is stopped fails with a transport error.
#[derive(Clone, Debug, Default)]
pub struct Limits {
    pub until: Option<Instant>,
    pub stop: Option<Arc<AtomicBool>>,
}

impl Limits {
    /// Why the requests must stop now, if they must.
    #[must_use]
    pub fn stopped(&self) -> Option<&'static str> {
        if self
            .stop
            .as_ref()
            .is_some_and(|stop| stop.load(Ordering::Relaxed))
        {
            return Some("the run was interrupted");
        }
        if self.until.is_some_and(|until| Instant::now() >= until) {
            return Some("the deadline of the posting has passed");
        }
        None
    }

    /// How long the next request may take.
    fn timeout(&self) -> Duration {
        self.until.map_or(REQUEST_TIMEOUT, |until| {
            until
                .saturating_duration_since(Instant::now())
                .min(REQUEST_TIMEOUT)
        })
    }
}

/// A client that cannot be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientError {
    pub code: &'static str,
    pub message: String,
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for ClientError {}

/// A checked base URL: `https://<host>[:port][/path]`, without the final `/`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct BaseUrl {
    /// `host[:port]`.
    authority: String,
    /// Empty or `/a/b`.
    path: String,
}

/// The base URL `text`, checked. A refusal never quotes `text`: a refused URL may carry the
/// token or another secret (credentials, a query, a fragment), so only the reason is said.
fn parse_base_url(text: &str) -> Result<BaseUrl, ClientError> {
    let refuse = |why: &str| ClientError {
        code: codes::BASE_URL,
        message: format!(
            "`GITHUB_API_URL` cannot be the base URL of the GitHub API: {why} (the URL is not shown: it may carry a secret); set it to an `https://` URL such as {DEFAULT_API_URL}, or unset it (docs/ci.md)"
        ),
    };
    let rest = text
        .strip_prefix("https://")
        .ok_or_else(|| refuse("only an `https://` URL is used"))?;
    if rest.contains(['?', '#']) {
        return Err(refuse("it has a query or a fragment"));
    }
    if rest.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(refuse("it is not a URL"));
    }
    let (authority, path) = rest.split_once('/').map_or((rest, ""), |(a, p)| (a, p));
    if authority.contains('@') {
        return Err(refuse("it carries a credential"));
    }
    let (host, port) = authority
        .rsplit_once(':')
        .map_or((authority, None), |(h, p)| (h, Some(p)));
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    let port_ok = port.is_none_or(|p| p.parse::<u16>().is_ok_and(|n| n > 0));
    if !host_ok || !port_ok {
        return Err(refuse("it is not a URL"));
    }
    let path = path.trim_end_matches('/');
    let path_ok = path.split('/').all(|segment| {
        segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '~'))
            && segment != ".."
    });
    if !path_ok {
        return Err(refuse("its path is not plain"));
    }
    Ok(BaseUrl {
        authority: authority.to_owned(),
        path: if path.is_empty() {
            String::new()
        } else {
            format!("/{path}")
        },
    })
}

/// Whether `repository` is `owner/name`: letters, digits, `-`, `_` and `.`, no `..`.
#[must_use]
pub fn valid_repository(repository: &str) -> bool {
    let part_ok = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    repository
        .split_once('/')
        .is_some_and(|(owner, name)| part_ok(owner) && part_ok(name))
}

/// The bodies of one check run, as `codebase-report` builds them.
#[derive(Clone, Copy, Debug)]
pub struct Bodies<'a> {
    /// The creation.
    pub create: &'a str,
    /// The updates, in order, at least one; the last completes the run.
    pub updates: &'a [String],
    /// The completion with no annotation, sent when an update failed.
    pub complete: &'a str,
}

/// Why the annotations were not all posted: the binary prints workflow commands instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fallback {
    /// One of [`codes`].
    pub code: &'static str,
    /// What happened, with no token in it.
    pub reason: String,
    /// The updates that were accepted, from the first.
    pub sent_updates: usize,
    /// Whether the check run was created.
    pub created: bool,
    /// Whether the check run was completed.
    pub completed: bool,
}

/// What became of a check run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Posting {
    /// Created, every update accepted, completed.
    Posted { id: u64 },
    /// Not all of it: see the reason.
    Fallback(Fallback),
}

/// Where the requests go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    /// The base URL, over HTTPS.
    Https,
    /// `http://127.0.0.1:<port>/<host><path>`: the tests.
    Loopback(u16),
}

/// The client: a base URL, a token, a sleeper.
pub struct Client {
    base: BaseUrl,
    token: Token,
    sleeper: Box<dyn Sleeper>,
    route: Route,
    agent: ureq::Agent,
    limits: Limits,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("base", &self.base)
            .field("token", &self.token)
            .field("route", &self.route)
            .finish_non_exhaustive()
    }
}

/// The answer to one request.
struct Answer {
    status: u16,
    retry_after: Option<String>,
    remaining: Option<String>,
    reset: Option<String>,
    body: String,
}

/// Why one request, its retry included, did not succeed.
enum Failure {
    /// An answer whose status is not a success; `limited` when it was a rate limit.
    Status {
        status: u16,
        message: String,
        limited: bool,
    },
    /// No answer.
    Transport(String),
}

impl Client {
    /// The client of production: `base_url` must be `https://`, without credentials, query or
    /// fragment. HTTPS through the proxy of the environment.
    ///
    /// # Errors
    ///
    /// The base URL is refused ([`codes::BASE_URL`]).
    pub fn new(
        base_url: &str,
        token: Token,
        sleeper: Box<dyn Sleeper>,
    ) -> Result<Self, ClientError> {
        Self::make(base_url, token, sleeper, Route::Https)
    }

    /// A client whose requests, once their URL was checked as an `https://` one, go to
    /// `http://127.0.0.1:<port>/<host><path>`: for tests only. The binary uses it in debug
    /// builds only, with `CODEBASE_TEST_LOOPBACK`.
    ///
    /// # Errors
    ///
    /// As [`Client::new`].
    pub fn loopback_for_tests(
        base_url: &str,
        token: Token,
        sleeper: Box<dyn Sleeper>,
        port: u16,
    ) -> Result<Self, ClientError> {
        Self::make(base_url, token, sleeper, Route::Loopback(port))
    }

    fn make(
        base_url: &str,
        token: Token,
        sleeper: Box<dyn Sleeper>,
        route: Route,
    ) -> Result<Self, ClientError> {
        // The token is scrubbed from the refusal too, whatever its text becomes.
        let base = parse_base_url(base_url).map_err(|error| ClientError {
            code: error.code,
            message: token.scrub(&error.message),
        })?;
        let loopback = matches!(route, Route::Loopback(_));
        let mut config = ureq::Agent::config_builder()
            .https_only(!loopback)
            // A redirect is a failure: the token never goes to another URL.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(REQUEST_TIMEOUT))
            .user_agent(concat!("codebase/", env!("CARGO_PKG_VERSION")));
        if loopback {
            config = config.proxy(None);
        }
        Ok(Self {
            base,
            token,
            sleeper,
            route,
            agent: config.build().into(),
            limits: Limits::default(),
        })
    }

    /// The client, its requests stopped by `limits` (MIS-0060).
    #[must_use]
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Waits `wait` before a retry; with a stop flag, in slices, so that the flag is seen.
    /// False when the requests must stop instead.
    fn pause(&self, wait: Duration) -> bool {
        if self.limits.until.is_some_and(|until| {
            Instant::now()
                .checked_add(wait)
                .is_none_or(|end| end >= until)
        }) {
            return false;
        }
        if self.limits.stop.is_none() {
            self.sleeper.sleep(wait);
            return true;
        }
        let mut left = wait;
        while !left.is_zero() {
            if self.limits.stopped().is_some() {
                return false;
            }
            let slice = left.min(STOP_POLL);
            self.sleeper.sleep(slice);
            left = left.saturating_sub(slice);
        }
        self.limits.stopped().is_none()
    }

    /// The URL of `path` (`/repos/...`).
    fn url(&self, path: &str) -> String {
        match self.route {
            Route::Https => format!("https://{}{}{path}", self.base.authority, self.base.path),
            Route::Loopback(port) => format!(
                "http://127.0.0.1:{port}/{}{}{path}",
                self.base.authority, self.base.path
            ),
        }
    }

    /// One attempt of `method` on `path` with `body`.
    fn attempt(&self, method: &str, path: &str, body: &str) -> Result<Answer, String> {
        if let Some(reason) = self.limits.stopped() {
            return Err(reason.to_owned());
        }
        let url = self.url(path);
        let request = if method == "POST" {
            self.agent.post(&url)
        } else {
            self.agent.patch(&url)
        };
        let response = request
            .config()
            .timeout_global(Some(self.limits.timeout()))
            .build()
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", API_VERSION)
            .header("Authorization", &self.token.authorization())
            .header("Content-Type", "application/json")
            .send(body)
            .map_err(|error| error.to_string())?;
        let (parts, mut body) = response.into_parts();
        let header = |name: &str| {
            parts
                .headers
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        };
        let text = body
            .with_config()
            .limit(BODY_LIMIT)
            .read_to_string()
            .unwrap_or_default();
        Ok(Answer {
            status: parts.status.as_u16(),
            retry_after: header("retry-after"),
            remaining: header("x-ratelimit-remaining"),
            reset: header("x-ratelimit-reset"),
            body: text,
        })
    }

    /// `method` on `path`, retried once when the case allows (module documentation).
    fn send(&self, method: &str, path: &str, body: &str) -> Result<Answer, Failure> {
        let first = self.attempt(method, path, body);
        let wait = match &first {
            Err(_) => Some(ERROR_WAIT),
            Ok(answer) if (200..300).contains(&answer.status) => None,
            Ok(answer) if answer.status >= 500 => Some(ERROR_WAIT),
            Ok(answer) if rate_limited(answer) => rate_limit_wait(answer),
            Ok(_) => None,
        };
        let result = match wait {
            Some(wait) if self.limits.stopped().is_none() && self.pause(wait) => {
                self.attempt(method, path, body)
            }
            Some(_) | None => first,
        };
        match result {
            Ok(answer) if (200..300).contains(&answer.status) => Ok(answer),
            Ok(answer) => Err(Failure::Status {
                status: answer.status,
                message: self.quote(&api_message(&answer.body)),
                limited: rate_limited(&answer),
            }),
            Err(error) => Err(Failure::Transport(self.quote(&error))),
        }
    }

    /// A text from a response or the network, as a message may show it.
    fn quote(&self, text: &str) -> String {
        let scrubbed = self.token.scrub(text);
        let escaped: String = scrubbed
            .chars()
            .flat_map(|c| {
                if c.is_control() {
                    c.escape_unicode().collect::<Vec<_>>()
                } else {
                    vec![c]
                }
            })
            .collect();
        // The escape may not put the token back together: scrub once more, then cut.
        self.token
            .scrub(&escaped)
            .chars()
            .take(MESSAGE_MAX_CHARS)
            .collect()
    }

    fn describe(&self, method: &str, path: &str, failure: &Failure) -> String {
        match failure {
            Failure::Status {
                status, message, ..
            } if message.is_empty() => {
                format!("the GitHub API answered {status} to {method} {path}")
            }
            Failure::Status {
                status, message, ..
            } => {
                format!("the GitHub API answered {status} to {method} {path}: `{message}`")
            }
            Failure::Transport(error) => {
                format!("the GitHub API could not be reached for {method} {path}: `{error}`")
            }
        }
    }

    /// Creates a check run that is complete as it is sent (MIS-0052): one `POST` with `body`,
    /// which names its commit and its conclusion.
    #[must_use]
    pub fn post_completed_check_run(&self, repository: &str, body: &str) -> Posting {
        let fallback = |code, reason| {
            Posting::Fallback(Fallback {
                code,
                reason,
                sent_updates: 0,
                created: false,
                completed: false,
            })
        };
        if !valid_repository(repository) {
            return fallback(
                codes::CHECKS_MISSING_INPUT,
                format!(
                    "`GITHUB_REPOSITORY` is `{}`, not `owner/name`",
                    self.quote(repository)
                ),
            );
        }
        let path = format!("/repos/{repository}/check-runs");
        match self.send("POST", &path, body) {
            Ok(answer) => match serde_json::from_str::<Value>(&answer.body)
                .ok()
                .and_then(|value| value.get("id").and_then(Value::as_u64))
            {
                Some(id) => Posting::Posted { id },
                None => fallback(
                    codes::CHECKS_API_FAILED,
                    format!(
                        "the GitHub API answered {} to POST {path} without the id of the check run",
                        answer.status
                    ),
                ),
            },
            Err(failure) => {
                let refused = matches!(
                    failure,
                    Failure::Status {
                        status: 403 | 404,
                        limited: false,
                        ..
                    }
                );
                let code = if refused {
                    codes::CHECKS_NOT_PERMITTED
                } else {
                    codes::CHECKS_API_FAILED
                };
                fallback(code, self.describe("POST", &path, &failure))
            }
        }
    }

    /// Creates the check run of `bodies` in `repository` (`owner/name`) and sends its updates.
    #[must_use]
    pub fn post_check_run(&self, repository: &str, bodies: &Bodies<'_>) -> Posting {
        let fallback = |code, reason, sent_updates, created, completed| {
            Posting::Fallback(Fallback {
                code,
                reason,
                sent_updates,
                created,
                completed,
            })
        };
        if !valid_repository(repository) {
            return fallback(
                codes::MISSING_INPUT,
                format!(
                    "`GITHUB_REPOSITORY` is `{}`, not `owner/name`",
                    self.quote(repository)
                ),
                0,
                false,
                false,
            );
        }
        let create_path = format!("/repos/{repository}/check-runs");
        let id = match self.send("POST", &create_path, bodies.create) {
            Ok(answer) => match serde_json::from_str::<Value>(&answer.body)
                .ok()
                .and_then(|value| value.get("id").and_then(Value::as_u64))
            {
                Some(id) => id,
                None => {
                    return fallback(
                        codes::API_FAILED,
                        format!(
                            "the GitHub API answered {} to POST {create_path} without the id of the check run",
                            answer.status
                        ),
                        0,
                        false,
                        false,
                    );
                }
            },
            Err(failure) => {
                let refused = matches!(
                    failure,
                    Failure::Status {
                        status: 403 | 404,
                        limited: false,
                        ..
                    }
                );
                let code = if refused {
                    codes::NOT_PERMITTED
                } else {
                    codes::API_FAILED
                };
                return fallback(
                    code,
                    self.describe("POST", &create_path, &failure),
                    0,
                    false,
                    false,
                );
            }
        };
        let update_path = format!("/repos/{repository}/check-runs/{id}");
        for (sent, body) in bodies.updates.iter().enumerate() {
            if let Err(failure) = self.send("PATCH", &update_path, body) {
                let completed = self.send("PATCH", &update_path, bodies.complete).is_ok();
                return fallback(
                    codes::PARTIAL,
                    self.describe("PATCH", &update_path, &failure),
                    sent,
                    true,
                    completed,
                );
            }
        }
        Posting::Posted { id }
    }
}

/// Whether `answer` is a rate limit (F9): a 429, or a 403 with `x-ratelimit-remaining: 0`, a
/// `retry-after`, or a message that says so.
fn rate_limited(answer: &Answer) -> bool {
    answer.status == 429
        || (answer.status == 403
            && (answer.remaining.as_deref().map(str::trim) == Some("0")
                || answer.retry_after.is_some()
                || api_message(&answer.body)
                    .to_ascii_lowercase()
                    .contains("rate limit")))
}

/// The wait a rate-limited answer asks for, when it says one and it is at most [`MAX_WAIT`]:
/// `retry-after` (seconds), else `x-ratelimit-reset` (UTC epoch seconds) when
/// `x-ratelimit-remaining` is 0.
fn rate_limit_wait(answer: &Answer) -> Option<Duration> {
    let wait = if let Some(after) = &answer.retry_after {
        Duration::from_secs(after.trim().parse::<u64>().ok()?)
    } else if answer.remaining.as_deref().map(str::trim) == Some("0") {
        let reset = answer.reset.as_deref()?.trim().parse::<u64>().ok()?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
        Duration::from_secs(reset.saturating_sub(now).max(1))
    } else {
        return None;
    };
    (wait <= MAX_WAIT).then_some(wait)
}

/// The `message` of an error body of the API, empty when there is none.
fn api_message(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| {
            value
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_default()
}
