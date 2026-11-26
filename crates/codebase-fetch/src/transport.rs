//! The way bytes come from the network: a trait, and the `ureq` implementation of it.

use std::fmt;
use std::io::Read;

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
    /// The connect timeout or the idle timeout.
    Timeout(String),
    /// Any other failure.
    Other(String),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(text) | Self::Timeout(text) | Self::Other(text) => f.write_str(text),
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

    fn get(&self, _url: &str, _limits: &Limits) -> Result<Response, TransportError> {
        Err(TransportError::Other("not implemented yet".to_owned()))
    }
}
