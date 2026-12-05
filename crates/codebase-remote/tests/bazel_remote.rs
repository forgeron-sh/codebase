//! The client against a real bazel-remote (MIS-0069, DEC-0026). Ignored unless
//! `CODEBASE_BAZEL_REMOTE` names the `host:port` of a server started with an empty directory;
//! the `check` job of `.github/workflows/ci.yml` starts one on the loopback. Run it by hand with
//! `CODEBASE_BAZEL_REMOTE=127.0.0.1:9092 cargo test -p codebase-remote --test bazel_remote -- --include-ignored`.

use std::time::Duration;

mod support;

use codebase_remote::{Config, Remote};

#[expect(clippy::expect_used, reason = "a helper of the tests")]
fn remote() -> Remote {
    let address = std::env::var("CODEBASE_BAZEL_REMOTE").expect("CODEBASE_BAZEL_REMOTE");
    let mut config = Config::new(format!("grpc://{address}"));
    config.timeout = Duration::from_secs(60);
    Remote::connect(&config).expect("connect")
}

#[test]
#[ignore = "needs CODEBASE_BAZEL_REMOTE (a running bazel-remote)"]
fn a_record_and_its_blobs_make_the_round_trip_through_bazel_remote() {
    let remote = remote();
    support::round_trip(&remote);
}
