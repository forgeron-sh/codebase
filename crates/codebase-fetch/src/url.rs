//! URL hygiene (NB-0016): what is refused before any connection, and how a redirect target is
//! read.

use crate::error::{FetchError, codes};
use crate::transport::UrlPolicy;

/// Checks a URL against a policy. The checks do not depend on a URL library, so that nothing
/// a parser accepts, normalises or reads differently can get past them.
///
/// # Errors
///
/// The reason the URL is refused, as a [`codes::URL_REFUSED`] error.
pub(crate) fn check(url: &str, policy: UrlPolicy) -> Result<(), FetchError> {
    match reason(url, policy) {
        None => Ok(()),
        Some(reason) => Err(FetchError::new(
            codes::URL_REFUSED,
            format!("the URL {url:?} is refused: {reason}"),
            match policy {
                UrlPolicy::HttpsOnly => {
                    "a tool is downloaded from a well-formed `https://` URL, with a host and without credentials in it"
                }
                UrlPolicy::LoopbackHttp => {
                    "the loopback transport of the tests only fetches `http://127.0.0.1:<port>/...`"
                }
            },
            match policy {
                UrlPolicy::HttpsOnly => {
                    "write the URL as `https://host/path`, with no user name, password, space or control character"
                }
                UrlPolicy::LoopbackHttp => "use `http://127.0.0.1:<port>/path`",
            },
            format!("{url:?}"),
            "url",
        )),
    }
}

fn reason(url: &str, policy: UrlPolicy) -> Option<&'static str> {
    if url.chars().any(char::is_control) {
        return Some("it has a control character");
    }
    if url.chars().any(char::is_whitespace) {
        return Some("it has a space");
    }
    if url.contains('\\') {
        return Some("it has a backslash");
    }
    match policy {
        UrlPolicy::HttpsOnly => https_reason(url),
        UrlPolicy::LoopbackHttp => loopback_reason(url),
    }
}

fn https_reason(url: &str) -> Option<&'static str> {
    let Some(rest) = url.strip_prefix("https://") else {
        return Some("it is not an `https://` URL");
    };
    let authority = authority(rest);
    if authority.is_empty() {
        return Some("it has no host");
    }
    if authority.contains('@') {
        return Some("it has a user name or a password (userinfo)");
    }
    let (host, port) = split_port(authority);
    if host.is_empty() || host == "[]" {
        return Some("it has no host");
    }
    if let Some(port) = port
        && !valid_port(port)
    {
        return Some("its port is not a number from 1 to 65535");
    }
    None
}

fn loopback_reason(url: &str) -> Option<&'static str> {
    let Some(rest) = url.strip_prefix("http://") else {
        return Some("it is not an `http://127.0.0.1:<port>` URL");
    };
    let authority = authority(rest);
    let Some(port) = authority.strip_prefix("127.0.0.1:") else {
        return Some("it is not an `http://127.0.0.1:<port>` URL");
    };
    if valid_port(port) {
        None
    } else {
        Some("its port is not a number from 1 to 65535")
    }
}

/// The part of `rest` (a URL without its scheme) before the path, the query or the fragment.
fn authority(rest: &str) -> &str {
    rest.find(['/', '?', '#'])
        .map_or(rest, |end| rest.get(..end).unwrap_or_default())
}

fn split_port(authority: &str) -> (&str, Option<&str>) {
    if authority.starts_with('[') {
        // An IPv6 literal: the port, if any, follows the closing bracket.
        return match authority.find(']') {
            Some(close) => {
                let host = authority.get(..=close).unwrap_or_default();
                let rest = authority.get(close + 1..).unwrap_or_default();
                (host, rest.strip_prefix(':'))
            }
            None => (authority, None),
        };
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    }
}

fn valid_port(port: &str) -> bool {
    !port.is_empty()
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|port| port != 0)
}

/// The URL a `Location` header points at, read against the URL it came with. Absolute URLs
/// (of any scheme: the policy decides), `//host/path`, `/path` and `path` are understood. An
/// empty `Location` has no target.
pub(crate) fn resolve(base: &str, location: &str) -> Option<String> {
    if location.is_empty() {
        return None;
    }
    let (scheme, rest) = base.split_once("://")?;
    let origin_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let origin = format!("{scheme}://{}", rest.get(..origin_end).unwrap_or_default());
    if has_scheme(location) {
        return Some(location.to_owned());
    }
    if let Some(network_path) = location.strip_prefix("//") {
        return Some(format!("{scheme}://{network_path}"));
    }
    if location.starts_with('/') {
        return Some(format!("{origin}{location}"));
    }
    let path = rest.get(origin_end..).unwrap_or_default();
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let directory = path
        .rfind('/')
        .map_or("/", |last| path.get(..=last).unwrap_or("/"));
    Some(format!("{origin}{directory}{location}"))
}

/// A reference that starts with `scheme:` before any `/`, `?` or `#`.
fn has_scheme(location: &str) -> bool {
    let end = location.find(['/', '?', '#']).unwrap_or(location.len());
    location.get(..end).is_some_and(|head| head.contains(':'))
}

/// The last segment of the path of a URL, as written (no decoding).
pub(crate) fn last_segment(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let after_authority = rest
        .find(['/', '?', '#'])
        .map_or("", |at| rest.get(at..).unwrap_or_default());
    let path = after_authority.split(['?', '#']).next().unwrap_or_default();
    path.rsplit('/').next().unwrap_or_default()
}

/// A file name for a download of this URL: its last segment with every character that is not a
/// letter, a digit, `.`, `_`, `-` or `+` replaced, never empty, never only dots.
pub(crate) fn file_name(url: &str) -> String {
    let name: String = last_segment(url)
        .chars()
        .take(120)
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if name.chars().all(|c| c == '.') {
        "download".to_owned()
    } else {
        name
    }
}
