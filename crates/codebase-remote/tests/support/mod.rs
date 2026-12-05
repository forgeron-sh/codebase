//! A fake REAPI server, in process, on a loopback port: an in-memory CAS and action cache, and
//! the faults the client must survive. Written on `tonic::server::Grpc` by hand, as the client
//! is written on `tonic::client::Grpc`.
#![expect(clippy::expect_used, reason = "a fake server of the tests")]
#![expect(dead_code, reason = "each test file uses some of it")]

use std::collections::HashMap;
use std::convert::Infallible;
use std::future::{Future, Ready, ready};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use codebase_cache::record::{ActionResult, Digest};
use codebase_remote::proto::*;
use tonic::body::Body;
use tonic::codegen::http::{Request as HttpRequest, Response as HttpResponse};
use tonic::codegen::tokio_stream::{self, Stream};
use tonic::server::{ClientStreamingService, Grpc, ServerStreamingService, UnaryService};
use tonic::{Code, Request, Response, Status, Streaming};
use tonic_prost::ProstCodec;

#[derive(Default)]
pub struct State {
    pub blobs: HashMap<String, Vec<u8>>,
    pub results: HashMap<String, ActionResult>,
    /// Codes to answer, in order, for the next calls of a path (the last segment, `Get...`).
    pub faults: HashMap<String, Vec<Code>>,
    pub calls: HashMap<String, usize>,
    pub authorizations: Vec<String>,
    pub max_batch: i64,
    pub digest_functions: Vec<i32>,
    pub update_enabled: bool,
    pub api: (i32, i32),
    /// Flip one byte of every blob read.
    pub corrupt_reads: bool,
    /// Bytes per ByteStream.Read message.
    pub read_chunk: usize,
    /// Cut the next ByteStream.Read after this many bytes with UNAVAILABLE.
    pub cut_read_after: Option<usize>,
    /// Send ByteStream.Read data one byte per message, waiting this long before each.
    pub drip_read: Option<std::time::Duration>,
    pub offsets_read: Vec<i64>,
    pub write_messages: usize,
}

pub type Shared = Arc<Mutex<State>>;

pub fn state() -> Shared {
    Arc::new(Mutex::new(State {
        max_batch: 4 * 1024 * 1024,
        digest_functions: vec![SHA256],
        update_enabled: true,
        api: (2, 2),
        read_chunk: 64 * 1024,
        ..State::default()
    }))
}

#[derive(Clone)]
pub struct Fake {
    pub state: Shared,
    name: &'static str,
}

impl tonic::server::NamedService for Fake {
    const NAME: &'static str = "fake";
}

struct Named(Fake, &'static str);
impl Clone for Named {
    fn clone(&self) -> Self {
        Self(self.0.clone(), self.1)
    }
}

macro_rules! named {
    ($t:ident, $n:literal) => {
        #[derive(Clone)]
        pub struct $t(pub Fake);
        impl tonic::server::NamedService for $t {
            const NAME: &'static str = $n;
        }
        impl tonic::codegen::Service<HttpRequest<Body>> for $t {
            type Response = HttpResponse<Body>;
            type Error = Infallible;
            type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Infallible>> + Send>>;
            fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
                Poll::Ready(Ok(()))
            }
            fn call(&mut self, request: HttpRequest<Body>) -> Self::Future {
                let fake = self.0.clone();
                Box::pin(async move { Ok(fake.handle(request).await) })
            }
        }
    };
}
named!(
    CapabilitiesService,
    "build.bazel.remote.execution.v2.Capabilities"
);
named!(
    ActionCacheService,
    "build.bazel.remote.execution.v2.ActionCache"
);
named!(
    CasService,
    "build.bazel.remote.execution.v2.ContentAddressableStorage"
);
named!(ByteStreamService, "google.bytestream.ByteStream");

struct One<Q, R>(Box<dyn Fn(Q) -> Result<R, Status> + Send>);
impl<Q: Send + 'static, R: Send + 'static> UnaryService<Q> for One<Q, R> {
    type Response = R;
    type Future = Ready<Result<Response<R>, Status>>;
    fn call(&mut self, request: Request<Q>) -> Self::Future {
        ready((self.0)(request.into_inner()).map(Response::new))
    }
}

struct Read(Shared);
impl ServerStreamingService<ReadRequest> for Read {
    type Response = ReadResponse;
    type ResponseStream = Pin<Box<dyn Stream<Item = Result<ReadResponse, Status>> + Send>>;
    type Future = Ready<Result<Response<Self::ResponseStream>, Status>>;
    fn call(&mut self, request: Request<ReadRequest>) -> Self::Future {
        let request = request.into_inner();
        let mut state = self.0.lock().expect("state");
        state.offsets_read.push(request.read_offset);
        let hash = hash_of(&request.resource_name);
        let Some(bytes) = state.blobs.get(&hash).cloned() else {
            return ready(Err(Status::not_found("no such blob")));
        };
        let mut bytes = bytes;
        if let (true, Some(first)) = (state.corrupt_reads, bytes.first_mut()) {
            *first ^= 1;
        }
        let start = usize::try_from(request.read_offset)
            .unwrap_or(0)
            .min(bytes.len());
        let mut tail = bytes.split_off(start);
        let cut = state.cut_read_after.take();
        let drip = state.drip_read;
        let chunk = if drip.is_some() {
            1
        } else {
            state.read_chunk.max(1)
        };
        let mut items: Vec<Result<ReadResponse, Status>> = Vec::new();
        if let Some(limit) = cut {
            tail.truncate(limit);
        }
        for part in tail.chunks(chunk) {
            items.push(Ok(ReadResponse {
                data: part.to_vec(),
            }));
        }
        if cut.is_some() {
            items.push(Err(Status::unavailable("cut")));
        }
        if let Some(wait) = drip {
            use tokio_stream::StreamExt;
            let slow = tokio_stream::iter(items).then(move |item| async move {
                tokio::time::sleep(wait).await;
                item
            });
            return ready(Ok(Response::new(Box::pin(slow) as Self::ResponseStream)));
        }
        ready(Ok(Response::new(
            Box::pin(tokio_stream::iter(items)) as Self::ResponseStream
        )))
    }
}

struct Write(Shared);
impl ClientStreamingService<WriteRequest> for Write {
    type Response = WriteResponse;
    type Future = Pin<Box<dyn Future<Output = Result<Response<WriteResponse>, Status>> + Send>>;
    fn call(&mut self, request: Request<Streaming<WriteRequest>>) -> Self::Future {
        let state = self.0.clone();
        Box::pin(async move {
            let mut stream = request.into_inner();
            let mut data = Vec::new();
            let mut name = String::new();
            let mut finished = false;
            let mut messages = 0;
            while let Some(message) = stream.message().await? {
                if name.is_empty() {
                    name = message.resource_name.clone();
                }
                messages += 1;
                data.extend_from_slice(&message.data);
                finished = message.finish_write;
            }
            if !finished {
                return Err(Status::invalid_argument("the write was not finished"));
            }
            let mut state = state.lock().expect("state");
            state.write_messages = messages;
            let hash = hash_of(&name);
            state.blobs.insert(hash, data.clone());
            Ok(Response::new(WriteResponse {
                committed_size: data.len() as i64,
            }))
        })
    }
}

fn grpc<Q, R>() -> Grpc<ProstCodec<R, Q>>
where
    Q: prost::Message + Default + Send + Sync + 'static,
    R: prost::Message + Default + Send + Sync + 'static,
{
    Grpc::new(ProstCodec::default())
}

fn hash_of(resource: &str) -> String {
    let parts: Vec<&str> = resource.split('/').collect();
    parts
        .get(parts.len().saturating_sub(2))
        .copied()
        .unwrap_or_default()
        .to_owned()
}

impl Fake {
    async fn handle(self, request: HttpRequest<Body>) -> HttpResponse<Body> {
        let path = request.uri().path().to_owned();
        let method = path.rsplit('/').next().unwrap_or_default().to_owned();
        {
            let mut state = self.state.lock().expect("state");
            *state.calls.entry(method.clone()).or_default() += 1;
            if let Some(value) = request.headers().get("authorization") {
                state
                    .authorizations
                    .push(value.to_str().unwrap_or_default().to_owned());
            }
            let next = state
                .faults
                .get_mut(&method)
                .filter(|c| !c.is_empty())
                .map(|c| c.remove(0));
            if let Some(code) = next {
                return Status::new(code, "injected").into_http();
            }
        }
        let s = self.state.clone();
        match path.as_str() {
            "/build.bazel.remote.execution.v2.Capabilities/GetCapabilities" => {
                let one = One(Box::new(move |_: GetCapabilitiesRequest| {
                    let s = s.lock().expect("state");
                    Ok(ServerCapabilities {
                        cache_capabilities: Some(CacheCapabilities {
                            digest_functions: s.digest_functions.clone(),
                            action_cache_update_capabilities: Some(ActionCacheUpdateCapabilities {
                                update_enabled: s.update_enabled,
                            }),
                            max_batch_total_size_bytes: s.max_batch,
                        }),
                        low_api_version: Some(SemVer {
                            major: s.api.0,
                            minor: 0,
                            patch: 0,
                        }),
                        high_api_version: Some(SemVer {
                            major: s.api.1,
                            minor: 0,
                            patch: 0,
                        }),
                    })
                }));
                grpc().unary(one, request).await
            }
            "/build.bazel.remote.execution.v2.ActionCache/GetActionResult" => {
                let one = One(Box::new(move |q: GetActionResultRequest| {
                    let hash = q.action_digest.map(|d| d.hash).unwrap_or_default();
                    s.lock()
                        .expect("state")
                        .results
                        .get(&hash)
                        .cloned()
                        .ok_or_else(|| Status::not_found("no result"))
                }));
                grpc().unary(one, request).await
            }
            "/build.bazel.remote.execution.v2.ActionCache/UpdateActionResult" => {
                let one = One(Box::new(move |q: UpdateActionResultRequest| {
                    let hash = q.action_digest.map(|d| d.hash).unwrap_or_default();
                    let result = q.action_result.unwrap_or_default();
                    s.lock()
                        .expect("state")
                        .results
                        .insert(hash, result.clone());
                    Ok(result)
                }));
                grpc().unary(one, request).await
            }
            "/build.bazel.remote.execution.v2.ContentAddressableStorage/FindMissingBlobs" => {
                let one = One(Box::new(move |q: FindMissingBlobsRequest| {
                    let state = s.lock().expect("state");
                    Ok(FindMissingBlobsResponse {
                        missing_blob_digests: q
                            .blob_digests
                            .into_iter()
                            .filter(|d| !state.blobs.contains_key(&d.hash))
                            .collect(),
                    })
                }));
                grpc().unary(one, request).await
            }
            "/build.bazel.remote.execution.v2.ContentAddressableStorage/BatchUpdateBlobs" => {
                let one = One(Box::new(move |q: BatchUpdateBlobsRequest| {
                    let mut state = s.lock().expect("state");
                    let total: i64 = q.requests.iter().map(|r| r.data.len() as i64).sum();
                    let mut responses = Vec::new();
                    for r in q.requests {
                        let digest = r.digest.unwrap_or_default();
                        let ok = total <= state.max_batch && Digest::of(&r.data) == digest;
                        if ok {
                            state.blobs.insert(digest.hash.clone(), r.data);
                        }
                        responses.push(UpdateBlobAnswer {
                            digest: Some(digest),
                            status: Some(RpcStatus {
                                code: if ok { 0 } else { Code::InvalidArgument as i32 },
                                message: String::new(),
                            }),
                        });
                    }
                    Ok(BatchUpdateBlobsResponse { responses })
                }));
                grpc().unary(one, request).await
            }
            "/build.bazel.remote.execution.v2.ContentAddressableStorage/BatchReadBlobs" => {
                let one = One(Box::new(move |q: BatchReadBlobsRequest| {
                    let state = s.lock().expect("state");
                    let mut responses = Vec::new();
                    for d in q.digests {
                        let found = state.blobs.get(&d.hash).cloned();
                        let mut data = found.clone().unwrap_or_default();
                        if let (true, Some(first)) = (state.corrupt_reads, data.first_mut()) {
                            *first ^= 1;
                        }
                        responses.push(ReadBlobAnswer {
                            digest: Some(d),
                            data,
                            status: Some(RpcStatus {
                                code: if found.is_some() {
                                    0
                                } else {
                                    Code::NotFound as i32
                                },
                                message: String::new(),
                            }),
                        });
                    }
                    Ok(BatchReadBlobsResponse { responses })
                }));
                grpc().unary(one, request).await
            }
            "/google.bytestream.ByteStream/Read" => grpc().server_streaming(Read(s), request).await,
            "/google.bytestream.ByteStream/Write" => {
                grpc().client_streaming(Write(s), request).await
            }
            _ => Status::unimplemented("no such method").into_http(),
        }
    }
}

/// Starts the server on a loopback port, in a thread of its own; returns its address.
pub fn start(state: &Shared) -> SocketAddr {
    let fake = Fake {
        state: state.clone(),
        name: "fake",
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind");
            tx.send(listener.local_addr().expect("addr")).expect("send");
            let incoming = tonic::transport::server::TcpIncoming::from(listener);
            tonic::transport::Server::builder()
                .add_service(CapabilitiesService(fake.clone()))
                .add_service(ActionCacheService(fake.clone()))
                .add_service(CasService(fake.clone()))
                .add_service(ByteStreamService(fake.clone()))
                .serve_with_incoming(incoming)
                .await
                .expect("serve");
        });
    });
    rx.recv().expect("address")
}

/// The round trip of a record and its blobs, the same against the fake and bazel-remote.
pub fn round_trip(remote: &codebase_remote::Remote) {
    use codebase_cache::key::Sum;
    use codebase_cache::record::{OutputDirectory, OutputFile, action_for_key, digest_of};
    use prost::Message;
    use std::io::Cursor;
    let capabilities = remote.capabilities().expect("capabilities");
    assert!(
        capabilities.action_cache_update,
        "the server must accept writes"
    );

    // A unique key per run, so that a reused server does not make the "missing" step lie.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let parts = action_for_key(&Sum::of(format!("mis-0068-{nanos}").as_bytes()));

    let small = format!("small output {nanos}").into_bytes();
    let large: Vec<u8> = (0..(3 * 1024 * 1024 + 5))
        .map(|i| ((i * 31 + nanos as usize) % 251) as u8)
        .collect();
    let tree = Message::encode_to_vec(&codebase_cache::record::Tree::default());
    let stdout = format!("stdout {nanos}").into_bytes();

    let mut blobs: Vec<(Digest, Vec<u8>)> = vec![
        (Digest::of(&parts.key_blob), parts.key_blob.clone()),
        (
            digest_of(&parts.key_directory),
            parts.key_directory.encode_to_vec(),
        ),
        (
            digest_of(&parts.input_root),
            parts.input_root.encode_to_vec(),
        ),
        (digest_of(&parts.command), parts.command.encode_to_vec()),
        (parts.action_digest.clone(), parts.action.encode_to_vec()),
        (Digest::of(&small), small.clone()),
        (Digest::of(&tree), tree.clone()),
        (Digest::of(&stdout), stdout.clone()),
    ];
    blobs.push((Digest::of(&large), large.clone()));
    let digests: Vec<Digest> = blobs.iter().map(|(d, _)| d.clone()).collect();

    let before = remote.find_missing(&digests).expect("find missing");
    assert!(
        before.contains(&Digest::of(&small)),
        "a fresh blob is missing"
    );
    assert!(
        remote
            .get_action_result(&parts.action_digest)
            .expect("get")
            .is_none()
    );

    // Everything but the large blob in batches; the large one through ByteStream.
    let (big, rest): (Vec<_>, Vec<_>) = blobs
        .iter()
        .cloned()
        .partition(|(d, _)| d.size_bytes > 1024 * 1024);
    remote.upload_blobs(&rest).expect("batch upload");
    for (digest, bytes) in &big {
        let bytes = bytes.clone();
        remote
            .upload_stream(digest, &move || Ok(Box::new(Cursor::new(bytes.clone()))))
            .expect("stream upload");
    }
    assert!(
        remote
            .find_missing(&digests)
            .expect("find missing")
            .is_empty()
    );

    let result = ActionResult {
        exit_code: 0,
        output_files: vec![OutputFile {
            path: "out/small.txt".to_owned(),
            digest: Some(Digest::of(&small)),
            is_executable: false,
            ..OutputFile::default()
        }],
        output_directories: vec![OutputDirectory {
            path: "out/dir".to_owned(),
            tree_digest: Some(Digest::of(&tree)),
            ..OutputDirectory::default()
        }],
        stdout_digest: Some(Digest::of(&stdout)),
        ..ActionResult::default()
    };
    remote
        .update_action_result(&parts.action_digest, &result)
        .expect("update");
    let got = remote
        .get_action_result(&parts.action_digest)
        .expect("get")
        .expect("a record");
    assert_eq!(got.output_files, result.output_files);
    assert_eq!(got.output_directories, result.output_directories);
    assert_eq!(got.stdout_digest, result.stdout_digest);
    assert_eq!(got.exit_code, 0);

    let mut out = Vec::new();
    remote
        .download_blob(&Digest::of(&large), &mut out, 10 * 1024 * 1024)
        .expect("download large");
    assert_eq!(out, large);
    let mut out = Vec::new();
    remote
        .download_blob(&Digest::of(&small), &mut out, 1024)
        .expect("download small");
    assert_eq!(out, small);
    let batch = remote
        .read_blobs(&[Digest::of(&small), Digest::of(&stdout)])
        .expect("batch read");
    assert_eq!(
        batch,
        vec![
            (Digest::of(&small), Some(small)),
            (Digest::of(&stdout), Some(stdout))
        ]
    );
}
