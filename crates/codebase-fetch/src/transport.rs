//! The way bytes come from the network: a trait, and the `ureq` implementation of it.

use std::fmt;
use std::io::{self, Read};

use crate::limits::Limits;

/// Which URLs a transport can fetch. [`crate::fetch`] checks every URL, the first and each
/// redirect, against it before any connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlPolicy {
    /// `https://` only. A redirect never leaves it.
    HttpsOnly,
    /// `http://127.0.0.1:<port>` only: the transport of the tests.
    LoopbackHttp,
}

/// A response whose body has not been read. The transport does not follow redirects.
pub struct Response {
    pub status: u16,
    /// The `Location` header, for a redirect.
    pub location: Option<String>,
    /// The `Content-Length` header, when the server sent one and it is a number.
    pub content_length: Option<u64>,
    pub body: Box<dyn Read + Send>,
}

/// Why a request produced no response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    /// DNS, proxy, TLS or socket failure.
    Connect(String),
    /// A timeout expired: the name of the limit, `connect_timeout` or `idle_timeout`.
    Timeout(&'static str),
    /// Any other failure.
    Other(String),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(text) | Self::Other(text) => f.write_str(text),
            Self::Timeout(limit) => write!(f, "`{limit}` expired"),
        }
    }
}

/// One `GET`, no redirect followed, no header sent but the ones HTTP needs: this crate sends no
/// credential, so there is no way to give a transport one.
pub trait Transport {
    /// Which URLs this transport accepts.
    fn policy(&self) -> UrlPolicy;

    /// Sends the request. The URL has already passed the checks of its [`UrlPolicy`].
    ///
    /// # Errors
    ///
    /// The request could not be sent or no response came.
    fn get(&self, url: &str, limits: &Limits) -> Result<Response, TransportError>;
}

/// The production transport: `ureq` with rustls. `HTTPS_PROXY`, `https_proxy` and `NO_PROXY`
/// are honoured.
#[derive(Debug)]
pub struct HttpTransport {
    loopback: bool,
}

impl HttpTransport {
    /// HTTPS only, through the proxy of the environment.
    #[must_use]
    pub fn new() -> Self {
        Self { loopback: false }
    }

    /// Accepts `http://127.0.0.1:<port>` and nothing else, so that a test can serve archives
    /// from a local server. Not for production use.
    #[must_use]
    pub fn loopback_http_for_tests() -> Self {
        Self { loopback: true }
    }
}

impl Default for HttpTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for HttpTransport {
    fn policy(&self) -> UrlPolicy {
        if self.loopback {
            UrlPolicy::LoopbackHttp
        } else {
            UrlPolicy::HttpsOnly
        }
    }

    fn get(&self, url: &str, limits: &Limits) -> Result<Response, TransportError> {
        let mut builder = ureq::Agent::config_builder()
            .https_only(!self.loopback)
            // Redirects are followed by `fetch`, which checks every one of them.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .timeout_connect(Some(limits.connect_timeout))
            .timeout_recv_response(Some(limits.idle_timeout))
            .timeout_per_read(Some(limits.idle_timeout));
        if self.loopback {
            builder = builder.proxy(None);
        }
        let agent: ureq::Agent = builder.build().into();
        let response = agent.get(url).call().map_err(map_error)?;
        let (parts, body) = response.into_parts();
        let header = |name: &str| {
            parts
                .headers
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        };
        Ok(Response {
            status: parts.status.as_u16(),
            location: header("location"),
            content_length: header("content-length").and_then(|text| text.trim().parse().ok()),
            body: Box::new(TimedBody(body.into_reader())),
        })
    }
}

fn map_error(error: ureq::Error) -> TransportError {
    if let ureq::Error::Timeout(timeout) = &error {
        let connecting = matches!(
            timeout,
            ureq::Timeout::Connect | ureq::Timeout::Resolve | ureq::Timeout::Global
        );
        return TransportError::Timeout(if connecting {
            "connect_timeout"
        } else {
            "idle_timeout"
        });
    }
    if matches!(error, ureq::Error::Http(_) | ureq::Error::BadUri(_)) {
        TransportError::Other(error.to_string())
    } else {
        TransportError::Connect(error.to_string())
    }
}

/// The body of a response, with the timeouts of `ureq` reported as [`io::ErrorKind::TimedOut`],
/// which is how [`crate::fetch`] knows that a server stopped sending.
struct TimedBody(ureq::BodyReader<'static>);

impl Read for TimedBody {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf).map_err(|error| {
            let timed_out = error
                .get_ref()
                .and_then(|inner| inner.downcast_ref::<ureq::Error>())
                .is_some_and(|inner| matches!(inner, ureq::Error::Timeout(_)));
            if timed_out {
                io::Error::new(io::ErrorKind::TimedOut, error)
            } else {
                error
            }
        })
    }
}
