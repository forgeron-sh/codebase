//! Download a file over HTTPS to disk, hashing it as it is written.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{FetchError, codes, io_error};
use crate::limits::{Limits, Options, offline_in_env};
use crate::transport::{Response, Transport, TransportError};
use crate::url;

/// A file written by [`fetch`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Downloaded {
    /// Where the bytes are, in the directory given to [`fetch`]: a file named after the last
    /// segment of the URL.
    pub path: PathBuf,
    /// 64 lowercase hex digits.
    pub sha256: String,
    pub size: u64,
}

/// Downloads `url` into `dir`, streaming to a file and hashing as it writes. At most
/// `max_redirects` redirects are followed, each checked like the first URL. Nothing is left in
/// `dir` when the download fails.
///
/// # Errors
///
/// The URL is refused ([`codes::URL_REFUSED`]), the network is off ([`codes::OFFLINE`]), a
/// redirect is refused or too many, the connection fails or times out, the server answers with
/// an error status, a limit is hit, or the file cannot be written.
pub fn fetch(
    url: &str,
    dir: &Path,
    options: &Options,
    transport: &dyn Transport,
) -> Result<Downloaded, FetchError> {
    let cap = Cap {
        bytes: options.limits.max_download_bytes,
        name: "max_download_bytes",
    };
    fetch_capped(url, dir, options, transport, cap)
}

/// [`fetch`] with a smaller cap than `max_download_bytes`, named `limit` in the error: for a
/// small document such as an answer of an API, which is read whole once downloaded.
///
/// # Errors
///
/// Those of [`fetch`]; over `max_bytes`, [`codes::LIMIT_DOWNLOAD`] naming `limit`.
pub fn fetch_limited(
    url: &str,
    dir: &Path,
    options: &Options,
    transport: &dyn Transport,
    max_bytes: u64,
    limit: &'static str,
) -> Result<Downloaded, FetchError> {
    let cap = Cap {
        bytes: max_bytes.min(options.limits.max_download_bytes),
        name: limit,
    };
    fetch_capped(url, dir, options, transport, cap)
}

/// The size a download may have, and the name of the limit it comes from.
#[derive(Clone, Copy)]
pub(crate) struct Cap {
    pub bytes: u64,
    pub name: &'static str,
}

pub(crate) fn fetch_capped(
    url: &str,
    dir: &Path,
    options: &Options,
    transport: &dyn Transport,
    cap: Cap,
) -> Result<Downloaded, FetchError> {
    let policy = transport.policy();
    url::check(url, policy)?;
    if options.offline || offline_in_env() {
        return Err(offline(url));
    }
    let limits = &options.limits;
    let mut current = url.to_owned();
    let mut redirects = 0_u32;
    let response = loop {
        let response = transport
            .get(&current, limits)
            .map_err(|error| transport_error(&error, &current, limits))?;
        match response.status {
            200 => break response,
            301 | 302 | 303 | 307 | 308 => {
                redirects += 1;
                if redirects > limits.max_redirects {
                    return Err(too_many_redirects(url, limits));
                }
                let target = response
                    .location
                    .as_deref()
                    .and_then(|location| url::resolve(&current, location))
                    .ok_or_else(|| redirect_without_target(&current))?;
                url::check(&target, policy)
                    .map_err(|error| redirect_refused(&current, &target, &error))?;
                current = target;
            }
            status => return Err(http_status(&current, status)),
        }
    };
    write_body(url, dir, limits, cap, response)
}

fn write_body(
    url: &str,
    dir: &Path,
    limits: &Limits,
    cap: Cap,
    response: Response,
) -> Result<Downloaded, FetchError> {
    if let Some(length) = response.content_length
        && length > cap.bytes
    {
        return Err(too_big(url, cap));
    }
    fs::create_dir_all(dir).map_err(|e| io_error("create", &dir.display().to_string(), &e))?;
    let name = url::file_name(url);
    let part = dir.join(format!("{name}.part"));
    let path = dir.join(&name);
    let outcome = stream(url, &part, limits, cap, response);
    match outcome {
        Ok((sha256, size)) => match fs::rename(&part, &path) {
            Ok(()) => Ok(Downloaded { path, sha256, size }),
            Err(error) => {
                remove(&part);
                Err(io_error("rename", &part.display().to_string(), &error))
            }
        },
        Err(error) => {
            remove(&part);
            Err(error)
        }
    }
}

/// Copies the body to `part`, counting and hashing the bytes that arrive, never trusting the
/// length the server announced.
fn stream(
    url: &str,
    part: &Path,
    limits: &Limits,
    cap: Cap,
    response: Response,
) -> Result<(String, u64), FetchError> {
    let shown = part.display().to_string();
    let mut file = File::create(part).map_err(|e| io_error("create", &shown, &e))?;
    let mut body = response.body;
    let mut hasher = Sha256::new();
    let mut total = 0_u64;
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = match body.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) if matches!(error.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
                return Err(idle_timeout(url, limits));
            }
            Err(error) => return Err(connection_lost(url, &error.to_string())),
        };
        let chunk = buffer.get(..read).unwrap_or_default();
        total += u64::try_from(read).unwrap_or(u64::MAX);
        if total > cap.bytes {
            return Err(too_big(url, cap));
        }
        hasher.update(chunk);
        file.write_all(chunk)
            .map_err(|e| io_error("write", &shown, &e))?;
    }
    if let Some(length) = response.content_length
        && length != total
    {
        return Err(connection_lost(
            url,
            &format!("the body has {total} bytes, the server announced {length}"),
        ));
    }
    file.flush().map_err(|e| io_error("write", &shown, &e))?;
    let mut sha256 = String::with_capacity(64);
    for byte in hasher.finalize().iter() {
        sha256.push_str(&format!("{byte:02x}"));
    }
    Ok((sha256, total))
}

fn remove(path: &Path) {
    // A partial file that cannot be removed is overwritten by the next download of this name.
    drop(fs::remove_file(path));
}

fn offline(url: &str) -> FetchError {
    FetchError::new(
        codes::OFFLINE,
        format!("not downloading {url}: the network is off"),
        "`CODEBASE_OFFLINE=1`, or an offline call, forbids any network access",
        "unset `CODEBASE_OFFLINE`, or install from the files already downloaded",
        url,
        "CODEBASE_OFFLINE",
    )
}

fn too_many_redirects(url: &str, limits: &Limits) -> FetchError {
    FetchError::new(
        codes::TOO_MANY_REDIRECTS,
        format!(
            "{url} redirected more than {} times (limit `max_redirects`)",
            limits.max_redirects
        ),
        "a download follows a few redirects, each checked like the first URL, and no more",
        "use the final URL in the tool manifest, or raise `Limits::max_redirects`",
        url,
        "max_redirects",
    )
}

fn redirect_without_target(url: &str) -> FetchError {
    FetchError::new(
        codes::REDIRECT_REFUSED,
        format!("{url} redirected without saying where to"),
        "a redirect needs a `Location` that is a URL",
        "report it to the host of the download, or use the final URL in the tool manifest",
        url,
        "location",
    )
}

fn redirect_refused(from: &str, to: &str, error: &FetchError) -> FetchError {
    FetchError::new(
        codes::REDIRECT_REFUSED,
        format!(
            "{from} redirected to {to:?}, which is refused: {}",
            error.diagnostic().what
        ),
        "a redirect stays on `https://` and is checked like the first URL: no downgrade, no credentials in the URL",
        "use the final URL in the tool manifest, or ask the host of the download to serve it over `https://`",
        from,
        "location",
    )
}

fn http_status(url: &str, status: u16) -> FetchError {
    FetchError::new(
        codes::HTTP_STATUS,
        format!("{url} answered with the status {status}"),
        "a download needs a `200` answer",
        "check the URL and the version in the tool manifest, then try again",
        url,
        "status",
    )
    .with_status(status)
}

fn too_big(url: &str, cap: Cap) -> FetchError {
    FetchError::new(
        codes::LIMIT_DOWNLOAD,
        format!(
            "{url} is over the download limit of {} bytes (limit `{}`)",
            cap.bytes, cap.name
        ),
        "a download has a size limit so that a hostile or broken server cannot fill the disk",
        format!(
            "raise `Limits::{}` if the file really is that large",
            cap.name
        ),
        url,
        cap.name,
    )
}

fn idle_timeout(url: &str, limits: &Limits) -> FetchError {
    timeout("idle_timeout", url, limits)
}

fn timeout(limit: &'static str, url: &str, limits: &Limits) -> FetchError {
    let (value, what) = if limit == "connect_timeout" {
        (limits.connect_timeout, "no connection")
    } else {
        (limits.idle_timeout, "no byte")
    };
    FetchError::new(
        codes::TIMEOUT,
        format!("{url}: {what} within {:?} (limit `{limit}`)", value),
        "a download gives up on a server that does not answer, so that an install cannot hang",
        format!("try again, or raise `Limits::{limit}` for a slow network"),
        url,
        limit,
    )
}

fn connection_lost(url: &str, detail: &str) -> FetchError {
    FetchError::new(
        codes::NETWORK,
        format!("the connection to {url} was lost: {detail}"),
        "a download is complete only when the whole body arrived",
        "check the network, then try again",
        url,
        "",
    )
}

fn transport_error(error: &TransportError, url: &str, limits: &Limits) -> FetchError {
    match error {
        TransportError::Timeout(limit) => timeout(limit, url, limits),
        TransportError::Connect(detail) | TransportError::Other(detail) => FetchError::new(
            codes::NETWORK,
            format!("cannot download {url}: {detail}"),
            "a download needs a connection to the host, through the proxy of the environment if there is one",
            "check the network, `HTTPS_PROXY` and `NO_PROXY`, then try again",
            url,
            "",
        ),
    }
}
