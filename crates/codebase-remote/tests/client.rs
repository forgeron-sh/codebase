mod support;

use codebase_cache::record::{ActionResult, Digest, OutputFile};
use codebase_remote::{Config, Error, Remote, Secret};
use std::io::Cursor;
use std::time::Duration;
use tonic::Code;

#[expect(clippy::expect_used, reason = "a helper of the tests")]
fn remote(addr: std::net::SocketAddr) -> Remote {
    let mut config = Config::new(format!("grpc://{addr}"));
    config.backoff = Duration::ZERO;
    config.timeout = Duration::from_secs(10);
    Remote::connect(&config).expect("connect")
}

fn blob(text: &str) -> (Digest, Vec<u8>) {
    let bytes = text.as_bytes().to_vec();
    (Digest::of(&bytes), bytes)
}

#[test]
fn an_unknown_action_is_none_and_a_written_one_comes_back() {
    let state = support::state();
    let client = remote(support::start(&state));
    let action = Digest::of(b"action");
    assert_eq!(client.get_action_result(&action).expect("get"), None);
    let result = ActionResult {
        exit_code: 3,
        output_files: vec![OutputFile {
            path: "a.txt".to_owned(),
            digest: Some(Digest::of(b"x")),
            ..OutputFile::default()
        }],
        ..ActionResult::default()
    };
    client
        .update_action_result(&action, &result)
        .expect("update");
    assert_eq!(
        client.get_action_result(&action).expect("get"),
        Some(result)
    );
}

#[test]
fn find_missing_names_only_what_the_server_lacks() {
    let state = support::state();
    let client = remote(support::start(&state));
    let (one, bytes) = blob("one");
    let (two, _) = blob("two");
    client
        .upload_blobs(&[(one.clone(), bytes)])
        .expect("upload");
    assert_eq!(
        client.find_missing(&[one, two.clone()]).expect("missing"),
        vec![two]
    );
}

#[test]
fn blobs_over_the_batch_limit_are_split_and_the_largest_go_through_a_stream() {
    let state = support::state();
    state.lock().expect("state").max_batch = 100;
    let client = remote(support::start(&state));
    let small: Vec<(Digest, Vec<u8>)> = (0..5)
        .map(|i| blob(&format!("{i}{}", "x".repeat(59))))
        .collect();
    let big = vec![7_u8; 3000];
    let big_digest = Digest::of(&big);
    let mut all = small.clone();
    all.push((big_digest.clone(), big.clone()));
    client.upload_blobs(&all).expect("upload");
    let state = state.lock().expect("state");
    assert!(
        state.calls.get("BatchUpdateBlobs").copied().unwrap_or(0) >= 3,
        "split in batches"
    );
    assert_eq!(state.calls.get("Write").copied(), Some(1));
    assert_eq!(state.blobs.get(&big_digest.hash), Some(&big));
    for (d, b) in &small {
        assert_eq!(state.blobs.get(&d.hash), Some(b));
    }
}

#[test]
fn a_stream_of_several_chunks_is_written_and_read_back() {
    let state = support::state();
    let client = remote(support::start(&state));
    let big: Vec<u8> = (0..(2 * codebase_remote::CHUNK + 17))
        .map(|i| (i % 251) as u8)
        .collect();
    let digest = Digest::of(&big);
    let copy = big.clone();
    client
        .upload_stream(&digest, &move || Ok(Box::new(Cursor::new(copy.clone()))))
        .expect("write");
    assert_eq!(state.lock().expect("state").write_messages, 3);
    let mut out = Vec::new();
    client
        .download_blob(&digest, &mut out, 10_000_000)
        .expect("read");
    assert_eq!(out, big);
}

#[test]
fn a_blob_whose_bytes_are_not_its_digest_is_refused_before_any_call() {
    let state = support::state();
    let client = remote(support::start(&state));
    let (digest, _) = blob("right");
    let err = client
        .upload_blobs(&[(digest, b"wrong".to_vec())])
        .expect_err("corrupt");
    assert!(matches!(err, Error::Corrupt(_)), "{err}");
    assert!(
        !state
            .lock()
            .expect("state")
            .calls
            .contains_key("BatchUpdateBlobs")
    );
}

#[test]
fn bytes_that_do_not_match_the_digest_are_corrupt_on_a_stream_and_in_a_batch() {
    let state = support::state();
    let client = remote(support::start(&state));
    let (digest, bytes) = blob("honest bytes");
    client
        .upload_blobs(&[(digest.clone(), bytes)])
        .expect("upload");
    state.lock().expect("state").corrupt_reads = true;
    let mut out = Vec::new();
    let err = client
        .download_blob(&digest, &mut out, 1000)
        .expect_err("corrupt");
    assert!(matches!(err, Error::Corrupt(_)), "{err}");
    let err = client.read_blobs(&[digest]).expect_err("corrupt");
    assert!(matches!(err, Error::Corrupt(_)), "{err}");
}

#[test]
fn a_blob_larger_than_allowed_or_than_its_digest_is_refused() {
    let state = support::state();
    let client = remote(support::start(&state));
    let (digest, bytes) = blob("0123456789");
    client
        .upload_blobs(&[(digest.clone(), bytes.clone())])
        .expect("upload");
    let mut out = Vec::new();
    assert!(matches!(
        client.download_blob(&digest, &mut out, 5),
        Err(Error::Corrupt(_))
    ));
    // the server keeps longer bytes under that digest
    state
        .lock()
        .expect("state")
        .blobs
        .insert(digest.hash.clone(), [bytes, b"more".to_vec()].concat());
    let mut out = Vec::new();
    assert!(matches!(
        client.download_blob(&digest, &mut out, 100),
        Err(Error::Corrupt(_))
    ));
}

#[test]
fn batch_read_gives_none_for_what_is_missing() {
    let state = support::state();
    let client = remote(support::start(&state));
    let (have, bytes) = blob("have");
    let (lack, _) = blob("lack");
    client
        .upload_blobs(&[(have.clone(), bytes.clone())])
        .expect("upload");
    let got = client
        .read_blobs(&[have.clone(), lack.clone()])
        .expect("read");
    assert_eq!(got, vec![(have, Some(bytes)), (lack, None)]);
}

#[test]
fn a_read_cut_in_the_middle_is_resumed_from_the_bytes_already_written() {
    let state = support::state();
    {
        let mut s = state.lock().expect("state");
        s.read_chunk = 10;
    }
    let client = remote(support::start(&state));
    let big: Vec<u8> = (0..100_u8).collect();
    let digest = Digest::of(&big);
    client
        .upload_blobs(&[(digest.clone(), big.clone())])
        .expect("upload");
    state.lock().expect("state").cut_read_after = Some(40);
    let mut out = Vec::new();
    client.download_blob(&digest, &mut out, 1000).expect("read");
    assert_eq!(out, big);
    assert_eq!(state.lock().expect("state").offsets_read, vec![0, 40]);
}

#[test]
fn unavailable_twice_then_success_is_retried() {
    let state = support::state();
    state.lock().expect("state").faults.insert(
        "FindMissingBlobs".to_owned(),
        vec![Code::Unavailable, Code::ResourceExhausted],
    );
    let client = remote(support::start(&state));
    let (d, _) = blob("x");
    assert_eq!(
        client
            .find_missing(std::slice::from_ref(&d))
            .expect("retried"),
        vec![d]
    );
    assert_eq!(
        state.lock().expect("state").calls.get("FindMissingBlobs"),
        Some(&3)
    );
}

#[test]
fn unavailable_forever_is_unavailable_after_the_retries() {
    let state = support::state();
    state
        .lock()
        .expect("state")
        .faults
        .insert("FindMissingBlobs".to_owned(), vec![Code::Unavailable; 10]);
    let client = remote(support::start(&state));
    let (d, _) = blob("x");
    let err = client.find_missing(&[d]).expect_err("down");
    assert!(matches!(err, Error::Unavailable(_)), "{err}");
    assert!(err.soft());
    assert_eq!(
        state.lock().expect("state").calls.get("FindMissingBlobs"),
        Some(&4)
    );
}

#[test]
fn a_refusal_is_not_retried() {
    let state = support::state();
    state.lock().expect("state").faults.insert(
        "FindMissingBlobs".to_owned(),
        vec![Code::PermissionDenied; 10],
    );
    let client = remote(support::start(&state));
    let (d, _) = blob("x");
    let err = client.find_missing(&[d]).expect_err("denied");
    assert!(matches!(err, Error::Denied(_)), "{err}");
    assert_eq!(
        state.lock().expect("state").calls.get("FindMissingBlobs"),
        Some(&1)
    );
}

#[test]
fn a_server_without_sha256_or_without_api_2_is_unsupported() {
    let state = support::state();
    state.lock().expect("state").digest_functions = vec![9];
    let client = remote(support::start(&state));
    assert!(matches!(client.capabilities(), Err(Error::Unsupported(_))));
    let state = support::state();
    state.lock().expect("state").api = (3, 3);
    let client = remote(support::start(&state));
    assert!(matches!(client.capabilities(), Err(Error::Unsupported(_))));
}

#[test]
fn a_read_only_action_cache_is_not_written() {
    let state = support::state();
    state.lock().expect("state").update_enabled = false;
    let client = remote(support::start(&state));
    let err = client
        .update_action_result(&Digest::of(b"a"), &ActionResult::default())
        .expect_err("read only");
    assert!(matches!(err, Error::Unsupported(_)));
    assert!(
        !state
            .lock()
            .expect("state")
            .calls
            .contains_key("UpdateActionResult")
    );
}

#[test]
fn the_secret_is_sent_and_never_printed() {
    let state = support::state();
    let addr = support::start(&state);
    let mut config = Config::new(format!("grpc://{addr}"));
    config.authorization = Some(Secret::new("Bearer s3cr3t-token"));
    config.backoff = Duration::ZERO;
    let client = Remote::connect(&config).expect("connect");
    client.find_missing(&[Digest::of(b"x")]).expect("call");
    assert_eq!(
        state.lock().expect("state").authorizations,
        vec!["Bearer s3cr3t-token".to_owned()]
    );
    assert!(
        !format!(
            "{config:?} {client:?} {}",
            config.authorization.as_ref().expect("s")
        )
        .contains("s3cr3t")
    );
    // an unreachable server: the error text carries no secret either
    let mut dead = Config::new("grpc://127.0.0.1:1");
    dead.authorization = Some(Secret::new("Bearer s3cr3t-token"));
    dead.backoff = Duration::ZERO;
    dead.retries = 1;
    let err = Remote::connect(&dead)
        .expect("connect")
        .find_missing(&[Digest::of(b"x")])
        .expect_err("down");
    assert!(matches!(err, Error::Unavailable(_)));
    assert!(!format!("{err} {err:?}").contains("s3cr3t"));
}

#[test]
fn an_endpoint_that_is_not_grpc_is_refused() {
    for bad in [
        "http://x:1",
        "grpc://",
        "grpc://user:pw@x:1",
        "grpc://x:1/path",
        "x:1",
    ] {
        assert!(
            matches!(Remote::connect(&Config::new(bad)), Err(Error::Config(_))),
            "{bad}"
        );
    }
    let mut c = Config::new("grpc://x:1");
    c.authorization = Some(Secret::new("bad\nvalue"));
    assert!(matches!(Remote::connect(&c), Err(Error::Config(_))));
}

#[test]
fn the_round_trip_of_the_bazel_remote_test_works_against_the_fake() {
    let state = support::state();
    let client = remote(support::start(&state));
    support::round_trip(&client);
}

#[test]
fn a_stream_that_drips_is_cut_by_the_deadline_of_the_whole_read() {
    let state = support::state();
    let (digest, bytes) = blob("twelve bytes");
    {
        let mut guard = state.lock().expect("state");
        guard.blobs.insert(digest.hash.clone(), bytes);
        guard.drip_read = Some(Duration::from_secs(1));
    }
    let mut config = Config::new(format!("grpc://{}", support::start(&state)));
    config.backoff = Duration::ZERO;
    config.retries = 0;
    config.timeout = Duration::from_secs(2);
    let client = Remote::connect(&config).expect("connect");
    let started = std::time::Instant::now();
    let mut out = Vec::new();
    let error = client
        .download_blob(&digest, &mut out, 1024)
        .expect_err("deadline");
    assert!(matches!(error, Error::Unavailable(_)), "{error:?}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
}
