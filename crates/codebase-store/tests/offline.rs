//! Milestone J3 acceptance check: an offline install uses the kept downloads only, and a kept
//! download is checked against the lock every time it is used.

#[path = "support/scratch.rs"]
mod scratch;
#[path = "support/server.rs"]
mod server;
#[path = "support/tool.rs"]
mod tool;

use std::error::Error;
use std::fs;
use std::path::Path;
use std::time::Duration;

use codebase_fetch::HttpTransport;
use codebase_store::{Installed, MARKER, Options, Outcome, StoreError, codes, install};
use codebase_tools::Archive;

use scratch::{Scratch, remove_tree};
use server::Server;
use tool::{PLATFORM, Tool, VERSION};

type Test = Result<(), Box<dyn Error>>;

const ARCHIVE: &str = "/acme-hello.tar.gz";

fn serve() -> Result<(Server, Tool), Box<dyn Error>> {
    let server = Server::start(
        vec![(ARCHIVE.to_owned(), tool::fixture("acme-hello.tar.gz")?)],
        Duration::ZERO,
    )?;
    let tool = Tool::new(
        "acme-hello",
        "acme-hello.tar.gz",
        Archive::TarGz,
        "acme-hello/bin/acme-hello",
        &server.url(ARCHIVE),
    )?;
    Ok((server, tool))
}

fn run(home: &Path, tool: &Tool, offline: bool) -> Result<Installed, StoreError> {
    let options = Options {
        offline,
        ..Options::default()
    };
    install(
        home,
        &tool.entry,
        &tool.manifest,
        VERSION,
        PLATFORM,
        &HttpTransport::loopback_http_for_tests(),
        &options,
    )
}

/// Installs online, then removes the tree and keeps the download.
fn installed_then_removed(home: &Scratch, tool: &Tool) -> Test {
    assert_eq!(run(home.path(), tool, false)?.outcome, Outcome::Downloaded);
    remove_tree(&home.path().join("tools/acme-hello"))?;
    assert_eq!(
        home.listing("tools/.downloads")?,
        vec![tool.sha256().to_owned()]
    );
    Ok(())
}

fn assert_complete(home: &Scratch, tool: &Tool) -> Test {
    let tree = home.path().join(tool.tree());
    assert_eq!(fs::read_to_string(tree.join(MARKER))?.trim(), tool.sha256());
    assert!(tree.join("acme-hello/bin/acme-hello").is_file());
    Ok(())
}

#[test]
fn offline_reinstalls_from_the_kept_download_with_the_server_stopped() -> Test {
    let home = Scratch::new("j3-kept")?;
    let (server, tool) = serve()?;
    installed_then_removed(&home, &tool)?;
    assert_eq!(server.count(ARCHIVE), 1);
    drop(server);

    let installed = run(home.path(), &tool, true)?;
    assert_eq!(installed.outcome, Outcome::FromDownloads);
    assert_complete(&home, &tool)?;
    let kept = home.path().join("tools/.downloads").join(tool.sha256());
    assert_eq!(fs::read(kept)?, tool.bytes);
    Ok(())
}

#[test]
fn an_online_install_reuses_a_kept_download_without_a_request() -> Test {
    let home = Scratch::new("j3-online")?;
    let (server, tool) = serve()?;
    installed_then_removed(&home, &tool)?;
    let installed = run(home.path(), &tool, false)?;
    assert_eq!(installed.outcome, Outcome::FromDownloads);
    assert_eq!(
        server.count(ARCHIVE),
        1,
        "a kept download was fetched again"
    );
    assert_complete(&home, &tool)?;
    Ok(())
}

#[test]
fn offline_without_a_kept_download_is_an_error_naming_the_tool_platform_and_hash() -> Test {
    let home = Scratch::new("j3-none")?;
    let (server, tool) = serve()?;
    let error = run(home.path(), &tool, true)
        .err()
        .ok_or("installed offline")?;
    assert_eq!(error.code(), codes::OFFLINE_MISSING, "{}", error.render());
    let text = error.render();
    for needle in [
        "acme-hello",
        PLATFORM.id(),
        tool.sha256(),
        "codebase install",
    ] {
        assert!(text.contains(needle), "{needle} is not in:\n{text}");
    }
    assert!(!text.contains(&home.path().display().to_string()), "{text}");
    assert_eq!(server.count(ARCHIVE), 0);
    assert!(!home.path().join(tool.tree()).exists());
    Ok(())
}

#[test]
fn a_corrupted_kept_download_is_refused_by_its_hash() -> Test {
    let home = Scratch::new("j3-corrupt")?;
    let (server, tool) = serve()?;
    installed_then_removed(&home, &tool)?;
    let kept = home.path().join("tools/.downloads").join(tool.sha256());
    let mut bytes = tool.bytes.clone();
    if let Some(byte) = bytes.last_mut() {
        *byte ^= 0xff;
    }
    fs::write(&kept, &bytes)?;

    let error = run(home.path(), &tool, true)
        .err()
        .ok_or("installed a corrupted archive")?;
    assert_eq!(
        error.code(),
        codebase_fetch::codes::HASH_MISMATCH,
        "{}",
        error.render()
    );
    assert!(!home.path().join(tool.tree()).exists());
    // The file that does not match is not kept: the next online install fetches it again.
    assert!(!kept.exists());
    let installed = run(home.path(), &tool, false)?;
    assert_eq!(installed.outcome, Outcome::Downloaded);
    assert_eq!(server.count(ARCHIVE), 2);
    assert_complete(&home, &tool)?;
    Ok(())
}

#[test]
fn online_a_corrupted_kept_download_is_replaced_by_a_new_download() -> Test {
    let home = Scratch::new("j3-replace")?;
    let (server, tool) = serve()?;
    installed_then_removed(&home, &tool)?;
    let kept = home.path().join("tools/.downloads").join(tool.sha256());
    fs::write(&kept, "not the archive")?;
    let installed = run(home.path(), &tool, false)?;
    assert_eq!(installed.outcome, Outcome::Downloaded);
    assert_eq!(server.count(ARCHIVE), 2);
    assert_eq!(fs::read(&kept)?, tool.bytes);
    assert_complete(&home, &tool)?;
    Ok(())
}
