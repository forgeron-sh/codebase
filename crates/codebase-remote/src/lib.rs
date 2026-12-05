//! The REAPI v2 cache client (MIS-0069, DEC-0026): the action cache and the content
//! addressable storage of a remote server, with the digest function SHA-256, behind a
//! synchronous API. The remote is never trusted (every byte read is hashed and compared to the
//! digest asked for) and never required (every [`Error`] is soft: the caller goes on locally).
//!
//! The messages are written as `prost` derives ([`proto`]) and the clients by hand on
//! `tonic::client::Grpc`: no `protoc`, no build script. A tokio runtime is owned by the
//! [`Remote`] and private; no async type is public.

pub mod proto;

use std::fmt;
use std::io::{Read, Write};
use std::str::FromStr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use codebase_cache::key::{Hasher, Sum};
use codebase_cache::record::{ActionResult, Digest};
use prost::Message;
use tonic::client::Grpc;
use tonic::codegen::http::uri::PathAndQuery;
use tonic::metadata::MetadataValue;
use tonic::transport::{Channel, ClientTlsConfig, Endpoint};
use tonic::{Code, Request, Status};
use tonic_prost::ProstCodec;

use proto::{
    BatchReadBlobsRequest, BatchReadBlobsResponse, BatchUpdateBlobsRequest,
    BatchUpdateBlobsResponse, FindMissingBlobsRequest, FindMissingBlobsResponse,
    GetActionResultRequest, GetCapabilitiesRequest, ReadRequest, ReadResponse, SHA256,
    ServerCapabilities, UpdateActionResultRequest, UpdateBlob, WriteRequest, WriteResponse,
};

const CAPABILITIES: &str = "/build.bazel.remote.execution.v2.Capabilities/GetCapabilities";
const GET_ACTION_RESULT: &str = "/build.bazel.remote.execution.v2.ActionCache/GetActionResult";
const UPDATE_ACTION_RESULT: &str =
    "/build.bazel.remote.execution.v2.ActionCache/UpdateActionResult";
const FIND_MISSING: &str =
    "/build.bazel.remote.execution.v2.ContentAddressableStorage/FindMissingBlobs";
const BATCH_UPDATE: &str =
    "/build.bazel.remote.execution.v2.ContentAddressableStorage/BatchUpdateBlobs";
const BATCH_READ: &str =
    "/build.bazel.remote.execution.v2.ContentAddressableStorage/BatchReadBlobs";
const BYTESTREAM_READ: &str = "/google.bytestream.ByteStream/Read";
const BYTESTREAM_WRITE: &str = "/google.bytestream.ByteStream/Write";

/// The size of a chunk written through ByteStream.
pub const CHUNK: usize = 1024 * 1024;

/// The slowest rate, in bytes per second, a transfer may go at before its deadline passes.
const MIN_RATE: u64 = 64 * 1024;
/// The largest answer or request a gRPC message may hold without a server setting: 4 MiB, less
/// room for the framing, is what a batch is cut to when the server says nothing.
const DEFAULT_BATCH: u64 = 3 * 1024 * 1024;
/// The cap of the exponential backoff.
const BACKOFF_CAP: Duration = Duration::from_secs(2);

/// A secret value (an `authorization` header). It never prints.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

/// How to reach a server.
#[derive(Clone, Debug)]
pub struct Config {
    /// `grpc://host:port` (plain, for a loopback or a private network) or
    /// `grpcs://host:port` (TLS, the webpki roots).
    pub endpoint: String,
    /// The REAPI `instance_name`, empty for none.
    pub instance_name: String,
    /// The value of the `authorization` header, sent as a sensitive value.
    pub authorization: Option<Secret>,
    /// The deadline of one call.
    pub timeout: Duration,
    /// How many times a call is made again after a retryable failure.
    pub retries: u32,
    /// The first pause between two attempts; it doubles up to 2 s. Zero means no pause.
    pub backoff: Duration,
}

impl Config {
    #[must_use]
    pub fn new(endpoint: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
            instance_name: String::new(),
            authorization: None,
            timeout: Duration::from_secs(30),
            retries: 3,
            backoff: Duration::from_millis(100),
        }
    }
}

/// Why a remote call did not give its result. Every variant is soft: a remote failure never
/// fails a build (`design/08` section 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The server could not be reached or did not answer in time, after the retries.
    Unavailable(String),
    /// The server refused the credentials or the operation.
    Denied(String),
    /// The server does not speak what this client needs.
    Unsupported(String),
    /// The server answered something that is not what was asked: bytes that do not match their
    /// digest, a blob larger than its digest, a record that does not decode.
    Corrupt(String),
    /// Any other failure: the gRPC code and the message.
    Failed(i32, String),
    /// The endpoint or the configuration is not usable.
    Config(String),
    /// The local reader or writer failed.
    Io(String),
}

impl Error {
    /// Whether the caller should go on locally. Always true: a remote failure is never an error
    /// of the build.
    #[must_use]
    pub fn soft(&self) -> bool {
        true
    }

    fn from_status(status: &Status) -> Self {
        let message = status.message().to_owned();
        let code = status.code();
        if matches!(
            code,
            Code::Unavailable | Code::DeadlineExceeded | Code::ResourceExhausted
        ) {
            Self::Unavailable(message)
        } else if matches!(code, Code::Unauthenticated | Code::PermissionDenied) {
            Self::Denied(message)
        } else {
            Self::Failed(i32::from(code), message)
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(m) => write!(f, "the remote cache is unavailable: {m}"),
            Self::Denied(m) => write!(f, "the remote cache refused the request: {m}"),
            Self::Unsupported(m) => write!(f, "the remote cache is not supported: {m}"),
            Self::Corrupt(m) => write!(f, "the remote cache answered wrongly: {m}"),
            Self::Failed(code, m) => write!(f, "the remote cache failed (gRPC code {code}): {m}"),
            Self::Config(m) => write!(f, "the remote cache is not configured right: {m}"),
            Self::Io(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Error {}

/// What the server said it can do, read once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capabilities {
    /// The largest total size of a batch, bytes (the client's default when the server says 0).
    pub max_batch_total_size_bytes: u64,
    /// Whether the action cache may be written (`update_enabled`).
    pub action_cache_update: bool,
}

/// A connection to a REAPI cache server.
pub struct Remote {
    runtime: tokio::runtime::Runtime,
    channel: Channel,
    config: Config,
    capabilities: OnceLock<Capabilities>,
}

impl fmt::Debug for Remote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Remote")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

type Reply<T> = Result<T, Error>;

impl Remote {
    /// Prepares the connection. No network is used until the first call.
    ///
    /// # Errors
    /// [`Error::Config`] when the endpoint is not `grpc://` or `grpcs://` followed by a host and
    /// a port, or the runtime cannot be made.
    pub fn connect(config: &Config) -> Reply<Self> {
        let (scheme, rest) = if let Some(rest) = config.endpoint.strip_prefix("grpc://") {
            ("http", rest)
        } else if let Some(rest) = config.endpoint.strip_prefix("grpcs://") {
            ("https", rest)
        } else {
            return Err(Error::Config(
                "the endpoint must start with grpc:// or grpcs://".to_owned(),
            ));
        };
        if rest.is_empty() || rest.contains('/') || rest.contains('@') {
            return Err(Error::Config(
                "the endpoint must be grpc(s)://host:port, with no path and no credentials"
                    .to_owned(),
            ));
        }
        let mut endpoint = Endpoint::from_shared(format!("{scheme}://{rest}"))
            .map_err(|e| Error::Config(e.to_string()))?
            .timeout(config.timeout)
            .connect_timeout(config.timeout);
        if scheme == "https" {
            endpoint = endpoint
                .tls_config(ClientTlsConfig::new().with_webpki_roots())
                .map_err(|e| Error::Config(e.to_string()))?;
        }
        let bad_header = config
            .authorization
            .as_ref()
            .is_some_and(|s| MetadataValue::from_str(&s.0).is_err());
        if bad_header {
            return Err(Error::Config(
                "the authorization value is not a valid header".to_owned(),
            ));
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| Error::Config(format!("no runtime: {e}")))?;
        let channel = {
            let _inside = runtime.enter();
            endpoint.connect_lazy()
        };
        Ok(Self {
            runtime,
            channel,
            config: config.clone(),
            capabilities: OnceLock::new(),
        })
    }

    /// What the server can do. Asked once.
    ///
    /// # Errors
    /// [`Error::Unsupported`] when the server does not list SHA-256 for its cache or does not
    /// speak API 2.x; the other errors when it cannot be asked.
    pub fn capabilities(&self) -> Reply<Capabilities> {
        if let Some(known) = self.capabilities.get() {
            return Ok(known.clone());
        }
        let answer: ServerCapabilities = self.unary(
            CAPABILITIES,
            &GetCapabilitiesRequest {
                instance_name: self.config.instance_name.clone(),
            },
        )?;
        let known = Self::judge(&answer)?;
        Ok(self.capabilities.get_or_init(|| known).clone())
    }

    fn judge(answer: &ServerCapabilities) -> Reply<Capabilities> {
        let Some(cache) = &answer.cache_capabilities else {
            return Err(Error::Unsupported(
                "the server has no cache capabilities".to_owned(),
            ));
        };
        if !cache.digest_functions.contains(&SHA256) {
            return Err(Error::Unsupported(format!(
                "the server's digest functions are {:?}, SHA-256 (1) is not among them",
                cache.digest_functions
            )));
        }
        let low = answer.low_api_version.as_ref().map_or(2, |v| v.major);
        let high = answer.high_api_version.as_ref().map_or(2, |v| v.major);
        if low > 2 || high < 2 {
            return Err(Error::Unsupported(format!(
                "the server speaks API {low}.x to {high}.x, this client speaks 2.x"
            )));
        }
        let max = u64::try_from(cache.max_batch_total_size_bytes).unwrap_or(0);
        Ok(Capabilities {
            max_batch_total_size_bytes: if max == 0 {
                DEFAULT_BATCH
            } else {
                max.min(DEFAULT_BATCH)
            },
            action_cache_update: cache
                .action_cache_update_capabilities
                .as_ref()
                .is_some_and(|u| u.update_enabled),
        })
    }

    /// The result recorded for an action, or `None` when the server has none.
    ///
    /// # Errors
    /// Any [`Error`]; a record that does not decode is [`Error::Corrupt`].
    pub fn get_action_result(&self, action: &Digest) -> Reply<Option<ActionResult>> {
        let request = GetActionResultRequest {
            instance_name: self.config.instance_name.clone(),
            action_digest: Some(action.clone()),
        };
        match self.unary::<_, ActionResult>(GET_ACTION_RESULT, &request) {
            Ok(result) => Ok(Some(result)),
            Err(Error::Failed(code, _)) if code == i32::from(Code::NotFound) => Ok(None),
            Err(other) => Err(other),
        }
    }

    /// Records a result for an action. The action, its command and the blobs the result names
    /// must be on the server first.
    ///
    /// # Errors
    /// Any [`Error`], and [`Error::Unsupported`] when the server says the cache is read only.
    pub fn update_action_result(&self, action: &Digest, result: &ActionResult) -> Reply<()> {
        if !self.capabilities()?.action_cache_update {
            return Err(Error::Unsupported(
                "the server's action cache is read only".to_owned(),
            ));
        }
        let request = UpdateActionResultRequest {
            instance_name: self.config.instance_name.clone(),
            action_digest: Some(action.clone()),
            action_result: Some(result.clone()),
        };
        self.unary::<_, ActionResult>(UPDATE_ACTION_RESULT, &request)
            .map(|_| ())
    }

    /// The digests among `digests` that the server does not hold.
    ///
    /// # Errors
    /// Any [`Error`].
    pub fn find_missing(&self, digests: &[Digest]) -> Reply<Vec<Digest>> {
        let mut missing = Vec::new();
        // About 80 bytes a digest on the wire: a thousand per request stays far under 4 MiB.
        for part in digests.chunks(1000) {
            let request = FindMissingBlobsRequest {
                instance_name: self.config.instance_name.clone(),
                blob_digests: part.to_vec(),
            };
            let answer: FindMissingBlobsResponse = self.unary(FIND_MISSING, &request)?;
            missing.extend(answer.missing_blob_digests);
        }
        Ok(missing)
    }

    /// Uploads blobs held in memory: in batches under the server's limit, a blob over it
    /// through ByteStream. A blob whose bytes do not match its digest is refused before any
    /// call ([`Error::Corrupt`]).
    ///
    /// # Errors
    /// Any [`Error`]; a blob the server refused in a batch is [`Error::Failed`].
    pub fn upload_blobs(&self, blobs: &[(Digest, Vec<u8>)]) -> Reply<()> {
        let limit = self.capabilities()?.max_batch_total_size_bytes;
        let mut batch: Vec<UpdateBlob> = Vec::new();
        let mut size = 0_u64;
        for (digest, bytes) in blobs {
            if Digest::of(bytes) != *digest {
                return Err(Error::Corrupt(format!(
                    "the bytes given for {} are not that blob",
                    digest.hash
                )));
            }
            let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
            if length > limit {
                self.flush(&mut batch, &mut size)?;
                let owned = bytes.clone();
                self.upload_stream(digest, &|| {
                    Ok(Box::new(std::io::Cursor::new(owned.clone())))
                })?;
                continue;
            }
            if size.saturating_add(length) > limit {
                self.flush(&mut batch, &mut size)?;
            }
            size += length;
            batch.push(UpdateBlob {
                digest: Some(digest.clone()),
                data: bytes.clone(),
            });
        }
        self.flush(&mut batch, &mut size)
    }

    fn flush(&self, batch: &mut Vec<UpdateBlob>, size: &mut u64) -> Reply<()> {
        if batch.is_empty() {
            return Ok(());
        }
        let request = BatchUpdateBlobsRequest {
            instance_name: self.config.instance_name.clone(),
            requests: std::mem::take(batch),
        };
        *size = 0;
        let answer: BatchUpdateBlobsResponse = self.unary(BATCH_UPDATE, &request)?;
        for response in answer.responses {
            if let Some(status) = response.status.filter(|s| s.code != 0) {
                return Err(Error::Failed(status.code, status.message));
            }
        }
        Ok(())
    }

    /// Uploads one blob through ByteStream, in chunks of [`CHUNK`]. `open` gives the reader
    /// again for each attempt. The length read must equal the digest's size and the bytes its
    /// hash.
    ///
    /// # Errors
    /// Any [`Error`]; [`Error::Corrupt`] when what `open` gives is not the blob.
    pub fn upload_stream(
        &self,
        digest: &Digest,
        open: &dyn Fn() -> std::io::Result<Box<dyn Read + Send>>,
    ) -> Reply<()> {
        let name = format!(
            "{}uploads/{}/blobs/{}/{}",
            self.instance_prefix(),
            unique(),
            digest.hash,
            digest.size_bytes
        );
        let mut attempt = 0;
        let mut pause = self.config.backoff;
        loop {
            let reader = open().map_err(|e| Error::Io(format!("cannot read the blob: {e}")))?;
            match self.write_once(&name, digest, reader) {
                Err(Error::Unavailable(_)) if attempt < self.config.retries => {
                    attempt += 1;
                    self.pause(&mut pause);
                }
                other => return other,
            }
        }
    }

    fn write_once(&self, name: &str, digest: &Digest, reader: Box<dyn Read + Send>) -> Reply<()> {
        let (hasher, failure) = (
            std::sync::Arc::new(std::sync::Mutex::new(Hasher::new())),
            std::sync::Arc::new(std::sync::Mutex::new(None::<String>)),
        );
        let (h, fail) = (hasher.clone(), failure.clone());
        let name = name.to_owned();
        let mut reader = reader;
        let mut offset = 0_i64;
        let mut done = false;
        let stream = tonic::codegen::tokio_stream::iter(std::iter::from_fn(move || {
            if done {
                return None;
            }
            let mut buffer = vec![0_u8; CHUNK];
            let mut filled = 0;
            while filled < CHUNK {
                let Some(room) = buffer.get_mut(filled..) else {
                    break;
                };
                match reader.read(room) {
                    Ok(0) => break,
                    Ok(n) => filled += n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(e) => {
                        set(&fail, format!("cannot read the blob: {e}"));
                        done = true;
                        return None;
                    }
                }
            }
            buffer.truncate(filled);
            let last = filled < CHUNK;
            if let Ok(mut h) = h.lock() {
                h.update(&buffer);
            }
            let message = WriteRequest {
                resource_name: if offset == 0 {
                    name.clone()
                } else {
                    String::new()
                },
                write_offset: offset,
                finish_write: last,
                data: buffer,
            };
            offset = offset.saturating_add(i64::try_from(filled).unwrap_or(0));
            done = last;
            Some(message)
        }));
        let deadline = self.transfer_deadline(u64::try_from(digest.size_bytes).unwrap_or(0));
        let result = self.run(async {
            tokio::time::timeout(deadline, async {
                let mut grpc = Grpc::new(self.channel.clone());
                grpc.ready()
                    .await
                    .map_err(|e| Status::unavailable(e.to_string()))?;
                grpc.client_streaming::<_, WriteRequest, WriteResponse, _>(
                    self.request(stream),
                    PathAndQuery::from_static(BYTESTREAM_WRITE),
                    ProstCodec::default(),
                )
                .await
            })
            .await
            .map_err(|_| Status::unavailable("the transfer took longer than its deadline"))?
        });
        if let Some(message) = failure.lock().ok().and_then(|f| f.clone()) {
            return Err(Error::Io(message));
        }
        let committed = result
            .map_err(|s| Error::from_status(&s))?
            .into_inner()
            .committed_size;
        let sum = match hasher.lock() {
            Ok(h) => h.clone().finish(),
            Err(_) => return Err(Error::Io("the hasher is poisoned".to_owned())),
        };
        if sum.hex() != digest.hash || committed != digest.size_bytes {
            return Err(Error::Corrupt(format!(
                "the data of {} is not that blob (the server committed {committed} bytes)",
                digest.hash
            )));
        }
        Ok(())
    }

    /// Downloads a blob and writes it to `out` as it arrives; the bytes are hashed and
    /// compared to `digest` at the end. **`out` has been written to even when the answer is an
    /// error**: write to a temporary and keep it only on `Ok`. A failure in the middle is
    /// resumed from the bytes already written, within the retries.
    ///
    /// # Errors
    /// [`Error::Corrupt`] when the bytes are not the blob, or the blob is larger than `max`;
    /// any other [`Error`].
    pub fn download_blob(&self, digest: &Digest, out: &mut dyn Write, max: u64) -> Reply<()> {
        let expected = u64::try_from(digest.size_bytes)
            .map_err(|_| Error::Corrupt("a negative size".to_owned()))?;
        if expected > max {
            return Err(Error::Corrupt(format!(
                "{} is {expected} bytes, more than the {max} allowed",
                digest.hash
            )));
        }
        let name = format!(
            "{}blobs/{}/{}",
            self.instance_prefix(),
            digest.hash,
            digest.size_bytes
        );
        let mut hasher = Hasher::new();
        let mut written = 0_u64;
        let mut attempt = 0;
        let mut pause = self.config.backoff;
        loop {
            let step = self.read_from(&name, expected, &mut written, &mut hasher, out);
            match step {
                Err(Error::Unavailable(_)) if attempt < self.config.retries => {
                    attempt += 1;
                    self.pause(&mut pause);
                }
                Err(other) => return Err(other),
                Ok(()) => break,
            }
        }
        if written != expected || hasher.finish().hex() != digest.hash {
            return Err(Error::Corrupt(format!(
                "the bytes of {} are not that blob",
                digest.hash
            )));
        }
        Ok(())
    }

    fn read_from(
        &self,
        name: &str,
        expected: u64,
        written: &mut u64,
        hasher: &mut Hasher,
        out: &mut dyn Write,
    ) -> Reply<()> {
        let request = ReadRequest {
            resource_name: name.to_owned(),
            read_offset: i64::try_from(*written).unwrap_or(i64::MAX),
            read_limit: 0,
        };
        let deadline = self.transfer_deadline(expected);
        self.runtime.block_on(async {
            tokio::time::timeout(deadline, async {
                let mut grpc = Grpc::new(self.channel.clone());
                grpc.ready()
                    .await
                    .map_err(|e| Error::Unavailable(e.to_string()))?;
                let response = grpc
                    .server_streaming(
                        self.request(request),
                        PathAndQuery::from_static(BYTESTREAM_READ),
                        ProstCodec::<ReadRequest, ReadResponse>::default(),
                    )
                    .await
                    .map_err(|s| Error::from_status(&s))?;
                let mut stream = response.into_inner();
                loop {
                    let message = stream.message().await.map_err(|s| Error::from_status(&s))?;
                    let Some(message) = message else {
                        return Ok(());
                    };
                    let length = u64::try_from(message.data.len()).unwrap_or(u64::MAX);
                    if written.saturating_add(length) > expected {
                        return Err(Error::Corrupt(
                            "the blob is larger than its digest".to_owned(),
                        ));
                    }
                    hasher.update(&message.data);
                    out.write_all(&message.data)
                        .map_err(|e| Error::Io(e.to_string()))?;
                    *written += length;
                }
            })
            .await
            .map_err(|_| {
                Error::Unavailable("the transfer took longer than its deadline".to_owned())
            })?
        })
    }

    /// Downloads small blobs in batches, each verified against its digest. A blob the server
    /// does not hold is absent from the answer's map (`None`).
    ///
    /// # Errors
    /// [`Error::Corrupt`] for bytes that are not the blob, any other [`Error`].
    pub fn read_blobs(&self, digests: &[Digest]) -> Reply<Vec<(Digest, Option<Vec<u8>>)>> {
        let limit = self.capabilities()?.max_batch_total_size_bytes;
        let mut found = Vec::new();
        let mut group: Vec<Digest> = Vec::new();
        let mut size = 0_u64;
        for digest in digests {
            let length = u64::try_from(digest.size_bytes).unwrap_or(u64::MAX);
            if length > limit {
                return Err(Error::Unsupported(format!(
                    "{} is {length} bytes, over the batch limit: use download_blob",
                    digest.hash
                )));
            }
            if size.saturating_add(length) > limit {
                self.read_group(&mut group, &mut found)?;
                size = 0;
            }
            size += length;
            group.push(digest.clone());
        }
        self.read_group(&mut group, &mut found)?;
        Ok(found)
    }

    fn read_group(
        &self,
        group: &mut Vec<Digest>,
        found: &mut Vec<(Digest, Option<Vec<u8>>)>,
    ) -> Reply<()> {
        if group.is_empty() {
            return Ok(());
        }
        let asked = std::mem::take(group);
        let request = BatchReadBlobsRequest {
            instance_name: self.config.instance_name.clone(),
            digests: asked.clone(),
        };
        let answer: BatchReadBlobsResponse = self.unary(BATCH_READ, &request)?;
        for digest in asked {
            let response = answer
                .responses
                .iter()
                .find(|r| r.digest.as_ref() == Some(&digest));
            let Some(response) = response else {
                found.push((digest, None));
                continue;
            };
            let code = response.status.as_ref().map_or(0, |s| s.code);
            if code == i32::from(Code::NotFound) {
                found.push((digest, None));
            } else if code != 0 {
                let message = response.status.as_ref().map(|s| s.message.clone());
                return Err(Error::Failed(code, message.unwrap_or_default()));
            } else if Digest::of(&response.data) != digest {
                return Err(Error::Corrupt(format!(
                    "the bytes of {} are not that blob",
                    digest.hash
                )));
            } else {
                found.push((digest, Some(response.data.clone())));
            }
        }
        Ok(())
    }

    // -----------------------------------------------------------------------------------------

    fn instance_prefix(&self) -> String {
        if self.config.instance_name.is_empty() {
            String::new()
        } else {
            format!("{}/", self.config.instance_name.trim_matches('/'))
        }
    }

    fn request<T>(&self, message: T) -> Request<T> {
        let mut request = Request::new(message);
        request.set_timeout(self.config.timeout);
        let value = self
            .config
            .authorization
            .as_ref()
            .and_then(|s| MetadataValue::from_str(&s.0).ok());
        if let Some(mut value) = value {
            value.set_sensitive(true);
            request.metadata_mut().insert("authorization", value);
        }
        request
    }

    fn run<F, T>(&self, future: F) -> Result<T, Status>
    where
        F: std::future::Future<Output = Result<T, Status>>,
    {
        self.runtime.block_on(future)
    }

    /// The time one attempt at a transfer of `bytes` may take as a whole: the call's timeout, plus
    /// the time the bytes need at a minimum rate of 64 KiB per second (NB-0121 N1: a server that
    /// answers the headers and then sends a byte a second must not hold a thread).
    fn transfer_deadline(&self, bytes: u64) -> Duration {
        self.config
            .timeout
            .saturating_add(Duration::from_secs(bytes / MIN_RATE))
    }

    fn pause(&self, pause: &mut Duration) {
        if !pause.is_zero() {
            std::thread::sleep(*pause);
        }
        *pause = (*pause * 2).min(BACKOFF_CAP);
    }

    /// One unary call with the retries of the configuration: UNAVAILABLE, RESOURCE_EXHAUSTED
    /// and DEADLINE_EXCEEDED are made again, nothing else.
    fn unary<Req, Resp>(&self, path: &'static str, message: &Req) -> Reply<Resp>
    where
        Req: Message + Default + Clone + Send + Sync + 'static,
        Resp: Message + Default + Send + Sync + 'static,
    {
        let mut attempt = 0;
        let mut pause = self.config.backoff;
        loop {
            let result = self.run(async {
                let mut grpc = Grpc::new(self.channel.clone());
                grpc.ready()
                    .await
                    .map_err(|e| Status::unavailable(e.to_string()))?;
                grpc.unary::<Req, Resp, _>(
                    self.request(message.clone()),
                    PathAndQuery::from_static(path),
                    ProstCodec::default(),
                )
                .await
            });
            match result {
                Ok(response) => return Ok(response.into_inner()),
                Err(status) if retryable(&status) && attempt < self.config.retries => {
                    attempt += 1;
                    self.pause(&mut pause);
                }
                Err(status) => return Err(Error::from_status(&status)),
            }
        }
    }
}

fn retryable(status: &Status) -> bool {
    matches!(
        status.code(),
        Code::Unavailable | Code::ResourceExhausted | Code::DeadlineExceeded
    )
}

fn set(slot: &std::sync::Mutex<Option<String>>, message: String) {
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(message);
    }
}

/// A name for an upload that no other upload of this process, nor of another, shares.
fn unique() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seed = format!(
        "{}-{nanos}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    Sum::of(seed.as_bytes()).hex().chars().take(32).collect()
}
