//! MIS-0101: oxfmt installs and runs from the real downloads of the release `oxfmt_v0.82.0` of
//! oxc-project/oxc, through `registry/tools/oxfmt.toml` copied into a temporary repository, and
//! the engine `oxfmt` of the layer `ts` formats the fixture project `tests/fixtures/ts-format`.
//! It reaches the network, so it runs only with `CODEBASE_NETWORK_TESTS=1` (the CI job of
//! `.github/workflows/tools-real.yml`) and is skipped, with a message, otherwise.
//!
//! One platform (the machine's) is locked: `tool add` downloads its archive (about 3 MB), and
//! `setup` the same one again.

mod support;

use support::Test;
use support::ts_format::{
    SETTINGS, assert_locked, host_platform, install, network, repository, the_settings_decide,
};

const VERSION: &str = "0.82.0";

/// The asset of the release for a platform, as the table written by hand says.
fn asset(platform: &str) -> Result<&'static str, String> {
    match platform {
        "linux-x64-gnu" => Ok("oxfmt-x86_64-unknown-linux-gnu.tar.gz"),
        "linux-arm64-gnu" => Ok("oxfmt-aarch64-unknown-linux-gnu.tar.gz"),
        "darwin-x64" => Ok("oxfmt-x86_64-apple-darwin.tar.gz"),
        "darwin-arm64" => Ok("oxfmt-aarch64-apple-darwin.tar.gz"),
        other => Err(format!("no asset of oxfmt for {other}")),
    }
}

#[test]
fn oxfmt_installs_from_its_release_and_formats_the_fixture() -> Test {
    if !network("oxfmt from its GitHub release") {
        return Ok(());
    }
    let repo = repository("oxfmt", "oxfmt", SETTINGS, &["oxfmt"])?;
    install(&repo, &[("oxfmt", VERSION)])?;
    // Locked from the asset of this platform, by trust on first use: the release publishes no
    // checksum file.
    assert_locked(
        &repo,
        "oxfmt",
        VERSION,
        &format!(
            "https://github.com/oxc-project/oxc/releases/download/oxfmt_v{VERSION}/{}",
            asset(host_platform()?)?
        ),
        "oxfmt-0.82.0.txt",
    )?;
    the_settings_decide(&repo, "oxfmt", VERSION)
}
