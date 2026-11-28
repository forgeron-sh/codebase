//! Milestone J2 acceptance check: processes that install the same tool at the same time
//! coordinate through the per-tool lock. The children are this test binary re-run on its own
//! `child` test.

#[path = "support/child.rs"]
mod child;
#[path = "support/scratch.rs"]
mod scratch;
#[path = "support/server.rs"]
mod server;
#[path = "support/tool.rs"]
mod tool;

use std::error::Error;
use std::fs;
use std::time::{Duration, Instant};

use codebase_fetch::HttpTransport;
use codebase_store::{MARKER, Options, Outcome, Stage, codes, install};
use codebase_tools::Archive;

use child::{Job, finish, printed, wait_for};
use scratch::Scratch;
use server::Server;
use tool::{PLATFORM, Tool, VERSION};

type Test = Result<(), Box<dyn Error>>;

const ARCHIVE: &str = "/acme-hello.tar.gz";
const LONG: Duration = Duration::from_secs(120);

#[test]
fn child() -> Test {
    child::run()
}

fn serve(delay: Duration) -> Result<(Server, Tool), Box<dyn Error>> {
    let server = Server::start(
        vec![(ARCHIVE.to_owned(), tool::fixture("acme-hello.tar.gz")?)],
        delay,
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

fn assert_complete(home: &Scratch, tool: &Tool) -> Test {
    let tree = home.path().join(tool.tree());
    assert_eq!(fs::read_to_string(tree.join(MARKER))?.trim(), tool.sha256());
    assert!(tree.join("acme-hello/bin/acme-hello").is_file());
    // One tree, no temporary name left by the process that waited or the one that installed.
    let left: Vec<String> = home
        .listing("tools/acme-hello/1.0.0")?
        .into_iter()
        .filter(|name| !name.starts_with(&format!("{}/", PLATFORM.id())))
        .collect();
    assert_eq!(left, vec![format!("{}/", PLATFORM.id())]);
    let kept = home.path().join("tools/.downloads").join(tool.sha256());
    assert_eq!(fs::read(kept)?, tool.bytes);
    Ok(())
}

#[test]
fn two_processes_install_the_same_tool_once() -> Test {
    let home = Scratch::new("j2-two")?;
    // The answer is slow, so the second process starts while the first one downloads.
    let (server, tool) = serve(Duration::from_millis(1500))?;
    let url = server.url(ARCHIVE);
    let job = Job {
        home: home.path(),
        url: &url,
        hook: None,
        signal: None,
        lock_wait: LONG,
    };
    let (a, b) = (job.spawn()?, job.spawn()?);
    let (a, b) = (finish(a)?, finish(b)?);
    assert_eq!(a.0, Some(0), "{}", a.1);
    assert_eq!(b.0, Some(0), "{}", b.1);
    let mut outcomes = vec![
        printed(&a.1, "OUTCOME").unwrap_or_default().to_owned(),
        printed(&b.1, "OUTCOME").unwrap_or_default().to_owned(),
    ];
    outcomes.sort();
    assert_eq!(outcomes, vec!["AlreadyInstalled", "Downloaded"]);
    assert_eq!(server.count(ARCHIVE), 1, "the archive was downloaded twice");
    assert_complete(&home, &tool)?;
    Ok(())
}

#[test]
fn a_process_started_while_the_lock_is_held_waits_then_reuses() -> Test {
    let home = Scratch::new("j2-third")?;
    let (server, tool) = serve(Duration::ZERO)?;
    let url = server.url(ARCHIVE);
    let signal = home.path().join("holding");
    // The holder stops with the tree complete, before its rename, for a few seconds.
    let holder = Job {
        home: home.path(),
        url: &url,
        hook: Some((Stage::BeforeRename, "hold:5000")),
        signal: Some(&signal),
        lock_wait: LONG,
    }
    .spawn()?;
    wait_for(&signal)?;
    let started = Instant::now();
    let waiter = Job {
        home: home.path(),
        url: &url,
        hook: None,
        signal: None,
        lock_wait: LONG,
    }
    .spawn()?;
    let impatient = Job {
        home: home.path(),
        url: &url,
        hook: None,
        signal: None,
        lock_wait: Duration::from_millis(300),
    }
    .spawn()?;

    let (status, output) = finish(impatient)?;
    assert_ne!(status, Some(0), "{output}");
    assert_eq!(
        printed(&output, "CODE"),
        Some(codes::LOCK_TIMEOUT),
        "{output}"
    );
    assert!(output.contains("tools/.locks/acme-hello.lock"), "{output}");
    assert!(
        !output.contains(&home.path().display().to_string()),
        "{output}"
    );

    let (status, output) = finish(waiter)?;
    let waited = started.elapsed();
    assert_eq!(status, Some(0), "{output}");
    assert_eq!(
        printed(&output, "OUTCOME"),
        Some("AlreadyInstalled"),
        "{output}"
    );
    assert!(
        waited >= Duration::from_secs(1),
        "the waiter did not wait: {waited:?}"
    );
    let (status, output) = finish(holder)?;
    assert_eq!(status, Some(0), "{output}");
    assert_eq!(printed(&output, "OUTCOME"), Some("Downloaded"), "{output}");
    assert_eq!(server.count(ARCHIVE), 1);
    assert_complete(&home, &tool)?;
    Ok(())
}

#[test]
fn a_lock_holder_killed_mid_install_does_not_block_the_next_one() -> Test {
    let home = Scratch::new("j2-kill")?;
    let (server, tool) = serve(Duration::ZERO)?;
    let url = server.url(ARCHIVE);
    let signal = home.path().join("holding");
    let mut holder = Job {
        home: home.path(),
        url: &url,
        hook: Some((Stage::AfterDownload, "hold:600000")),
        signal: Some(&signal),
        lock_wait: LONG,
    }
    .spawn()?;
    wait_for(&signal)?;
    holder.kill()?;
    holder.wait()?;

    let started = Instant::now();
    let options = Options {
        lock_wait: Duration::from_secs(60),
        ..Options::default()
    };
    let installed = install(
        home.path(),
        &tool.entry,
        &tool.manifest,
        VERSION,
        PLATFORM,
        &HttpTransport::loopback_http_for_tests(),
        &options,
    )?;
    assert!(started.elapsed() < Duration::from_secs(60));
    // The holder was killed before it kept the archive: it is downloaded again.
    assert_eq!(installed.outcome, Outcome::Downloaded);
    assert_eq!(server.count(ARCHIVE), 2);
    assert_complete(&home, &tool)?;
    Ok(())
}
