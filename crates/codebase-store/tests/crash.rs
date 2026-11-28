//! Milestone J4 acceptance check: a crash at any stage of an install leaves only temporary
//! names, the next install succeeds, and stale temporary names are removed while a live
//! install's are kept. The crashing children are this test binary re-run on its own `child`
//! test, stopped by `std::process::exit` from the hook: no cleanup of the install runs.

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
use std::io::{self, Read};
use std::path::Path;
use std::time::Duration;

use codebase_fetch::{HttpTransport, Limits, Response, Transport, TransportError, UrlPolicy};
use codebase_store::{
    Installed, MARKER, Options, Outcome, Stage, StoreError, clean_temporary, codes, gc_downloads,
    install,
};
use codebase_tools::Archive;

use child::{CRASH_STATUS, Job, finish, printed, wait_for};
use scratch::Scratch;
use server::Server;
use tool::{PLATFORM, Tool, VERSION};

type Test = Result<(), Box<dyn Error>>;

const ARCHIVE: &str = "/acme-hello.tar.gz";
const VERSION_DIR: &str = "tools/acme-hello/1.0.0";

#[test]
fn child() -> Test {
    child::run()
}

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

fn run(
    home: &Path,
    tool: &Tool,
    transport: &dyn Transport,
    options: &Options,
) -> Result<Installed, StoreError> {
    install(
        home,
        &tool.entry,
        &tool.manifest,
        VERSION,
        PLATFORM,
        transport,
        options,
    )
}

/// The names directly in a directory of the home, sorted (none when it does not exist).
fn top(home: &Scratch, relative: &str) -> Result<Vec<String>, Box<dyn Error>> {
    Ok(home
        .listing(relative)?
        .into_iter()
        .map(|name| name.trim_end_matches('/').to_owned())
        .filter(|name| !name.contains('/'))
        .collect())
}

fn assert_complete(home: &Scratch, tool: &Tool) -> Test {
    let tree = home.path().join(tool.tree());
    assert_eq!(fs::read_to_string(tree.join(MARKER))?.trim(), tool.sha256());
    assert!(tree.join("acme-hello/bin/acme-hello").is_file());
    let kept = home.path().join("tools/.downloads").join(tool.sha256());
    assert_eq!(fs::read(kept)?, tool.bytes);
    Ok(())
}

#[test]
fn a_crash_at_each_stage_leaves_only_temporary_names_and_the_next_install_succeeds() -> Test {
    for (stage, kept, outcome) in [
        (Stage::AfterDownload, false, Outcome::Downloaded),
        (Stage::AfterExtraction, true, Outcome::FromDownloads),
        (Stage::BeforeRename, true, Outcome::FromDownloads),
    ] {
        let home = Scratch::new("j4-crash")?;
        let (server, tool) = serve()?;
        let url = server.url(ARCHIVE);
        let signal = home.path().join("reached");
        let crashed = Job {
            home: home.path(),
            url: &url,
            hook: Some((stage, "exit")),
            signal: Some(&signal),
            lock_wait: Duration::from_secs(60),
        }
        .spawn()?;
        let (status, output) = finish(crashed)?;
        wait_for(&signal)?;
        assert_eq!(status, Some(CRASH_STATUS), "{stage:?}: {output}");
        assert_eq!(printed(&output, "OUTCOME"), None, "{stage:?}: {output}");

        // Nothing under a final name: the version directory holds temporary names only, and
        // the downloads hold the archive only once it was verified.
        let trees = top(&home, VERSION_DIR)?;
        assert!(
            trees.iter().all(|name| name.starts_with(".tmp-")),
            "{stage:?}: {trees:?}"
        );
        assert_eq!(
            trees.len(),
            usize::from(stage != Stage::AfterDownload),
            "{stage:?}: {trees:?}"
        );
        let downloads = top(&home, "tools/.downloads")?;
        for name in &downloads {
            assert!(
                name.starts_with("tmp-") || (kept && name == tool.sha256()),
                "{stage:?}: {downloads:?}"
            );
        }
        assert_eq!(
            downloads.contains(&tool.sha256().to_owned()),
            kept,
            "{stage:?}"
        );

        // The next install succeeds and keeps the fresh temporary names of the crash: the
        // process that left them might still be running, for all it knows.
        let transport = HttpTransport::loopback_http_for_tests();
        let installed = run(home.path(), &tool, &transport, &Options::default())?;
        assert_eq!(installed.outcome, outcome, "{stage:?}");
        assert_complete(&home, &tool)?;
        let left = [top(&home, VERSION_DIR)?, top(&home, "tools/.downloads")?].concat();
        let temporary = left
            .iter()
            .filter(|name| name.starts_with(".tmp-") || name.starts_with("tmp-"))
            .count();
        assert_eq!(temporary, 1, "{stage:?}: {left:?}");

        // Once they are stale, the next install of the tool removes them.
        let stale = Options {
            stale_after: Duration::ZERO,
            ..Options::default()
        };
        let again = run(home.path(), &tool, &transport, &stale)?;
        assert_eq!(again.outcome, Outcome::AlreadyInstalled);
        assert_eq!(
            top(&home, VERSION_DIR)?,
            vec![PLATFORM.id().to_owned()],
            "{stage:?}"
        );
        assert_eq!(
            top(&home, "tools/.downloads")?,
            vec![tool.sha256().to_owned()],
            "{stage:?}"
        );
    }
    Ok(())
}

#[test]
fn clean_temporary_removes_stale_temporary_names_and_keeps_fresh_ones() -> Test {
    let home = Scratch::new("j4-clean")?;
    let version_dir = home.path().join(VERSION_DIR);
    let downloads = home.path().join("tools/.downloads");
    fs::create_dir_all(version_dir.join(".tmp-old/acme-hello"))?;
    fs::write(version_dir.join(".tmp-old/acme-hello/file"), "x")?;
    fs::create_dir_all(version_dir.join(PLATFORM.id()))?;
    fs::create_dir_all(downloads.join("tmp-old"))?;
    fs::write(downloads.join("a".repeat(64)), "kept")?;
    std::thread::sleep(Duration::from_secs(3));
    fs::create_dir_all(version_dir.join(".tmp-new"))?;
    fs::create_dir_all(downloads.join("tmp-new"))?;

    let options = Options {
        stale_after: Duration::from_secs(2),
        ..Options::default()
    };
    let removed = clean_temporary(home.path(), &options)?;
    assert_eq!(
        removed,
        vec![
            "tools/.downloads/tmp-old".to_owned(),
            "tools/acme-hello/1.0.0/.tmp-old".to_owned(),
        ]
    );
    assert_eq!(
        top(&home, VERSION_DIR)?,
        vec![".tmp-new".to_owned(), PLATFORM.id().to_owned()]
    );
    assert_eq!(
        top(&home, "tools/.downloads")?,
        vec!["a".repeat(64), "tmp-new".to_owned()]
    );
    // A store that was never used has nothing to clean.
    let empty = Scratch::new("j4-clean-empty")?;
    assert_eq!(
        clean_temporary(empty.path(), &options)?,
        Vec::<String>::new()
    );
    Ok(())
}

#[test]
fn clean_temporary_never_touches_the_install_of_a_process_that_holds_the_lock() -> Test {
    let home = Scratch::new("j4-live")?;
    let (server, tool) = serve()?;
    let url = server.url(ARCHIVE);
    let signal = home.path().join("holding");
    let live = Job {
        home: home.path(),
        url: &url,
        hook: Some((Stage::AfterExtraction, "hold:3000")),
        signal: Some(&signal),
        lock_wait: Duration::from_secs(60),
    }
    .spawn()?;
    wait_for(&signal)?;
    // Every temporary name is stale at once, yet the live install's tree is kept.
    let options = Options {
        stale_after: Duration::ZERO,
        ..Options::default()
    };
    let removed = clean_temporary(home.path(), &options)?;
    assert!(
        removed.iter().all(|name| !name.starts_with(VERSION_DIR)),
        "{removed:?}"
    );
    let (status, output) = finish(live)?;
    assert_eq!(status, Some(0), "{output}");
    assert_eq!(printed(&output, "OUTCOME"), Some("Downloaded"), "{output}");
    assert_complete(&home, &tool)?;
    Ok(())
}

/// A transport whose body breaks after `sent` bytes: a failure in the middle of a download.
struct Broken {
    bytes: Vec<u8>,
    sent: usize,
}

struct BrokenBody {
    rest: Vec<u8>,
}

impl Read for BrokenBody {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.rest.is_empty() {
            return Err(io::Error::new(io::ErrorKind::ConnectionReset, "reset"));
        }
        let count = self.rest.len().min(buf.len());
        let chunk: Vec<u8> = self.rest.drain(..count).collect();
        buf.get_mut(..count)
            .ok_or_else(|| io::Error::other("short buffer"))?
            .copy_from_slice(&chunk);
        Ok(count)
    }
}

impl Transport for Broken {
    fn policy(&self) -> UrlPolicy {
        UrlPolicy::LoopbackHttp
    }

    fn get(&self, _url: &str, _limits: &Limits) -> Result<Response, TransportError> {
        Ok(Response {
            status: 200,
            location: None,
            content_length: Some(u64::try_from(self.bytes.len()).unwrap_or(u64::MAX)),
            body: Box::new(BrokenBody {
                rest: self.bytes.get(..self.sent).unwrap_or_default().to_vec(),
            }),
        })
    }
}

#[test]
fn a_download_broken_midway_leaves_nothing_and_the_next_install_succeeds() -> Test {
    let home = Scratch::new("j4-broken")?;
    let (server, tool) = serve()?;
    let broken = Broken {
        bytes: tool.bytes.clone(),
        sent: tool.bytes.len() / 2,
    };
    let error = run(home.path(), &tool, &broken, &Options::default())
        .err()
        .ok_or("installed half an archive")?;
    assert_eq!(
        error.code(),
        codebase_fetch::codes::NETWORK,
        "{}",
        error.render()
    );
    assert_eq!(top(&home, "tools/.downloads")?, Vec::<String>::new());
    assert_eq!(top(&home, VERSION_DIR)?, Vec::<String>::new());

    let installed = run(
        home.path(),
        &tool,
        &HttpTransport::loopback_http_for_tests(),
        &Options::default(),
    )?;
    assert_eq!(installed.outcome, Outcome::Downloaded);
    assert_eq!(server.count(ARCHIVE), 1);
    assert_complete(&home, &tool)?;
    Ok(())
}

#[test]
fn a_download_still_written_is_not_stale_though_its_directory_is_old() -> Test {
    use std::io::Write;
    let home = Scratch::new("n1")?;
    let live = home.path().join("tools/.downloads/tmp-live");
    fs::create_dir_all(&live)?;
    let part = live.join("acme-hello.tar.gz.part");
    fs::write(&part, "first bytes")?;
    std::thread::sleep(Duration::from_secs(3));
    // Appending changes the file's time, not its directory's.
    fs::OpenOptions::new()
        .append(true)
        .open(&part)?
        .write_all(b" and more")?;
    let options = Options {
        stale_after: Duration::from_secs(2),
        ..Options::default()
    };
    assert_eq!(
        clean_temporary(home.path(), &options)?,
        Vec::<String>::new()
    );
    assert!(part.exists());
    Ok(())
}

#[test]
fn gc_never_removes_an_archive_while_an_install_runs() -> Test {
    let home = Scratch::new("n2")?;
    let (server, tool) = serve()?;
    let url = server.url(ARCHIVE);
    let signal = home.path().join("holding");
    // The install holds at the point where the kept archive is being read.
    let live = Job {
        home: home.path(),
        url: &url,
        hook: Some((Stage::AfterExtraction, "hold:3000")),
        signal: Some(&signal),
        lock_wait: Duration::from_secs(60),
    }
    .spawn()?;
    wait_for(&signal)?;
    let kept = home.path().join("tools/.downloads").join(tool.sha256());
    assert!(kept.exists());
    let error = gc_downloads(home.path(), &[])
        .err()
        .ok_or("collected while an install runs")?;
    assert_eq!(error.code(), codes::LOCK_TIMEOUT, "{}", error.render());
    assert!(
        error.render().contains("tools/.locks/.downloads.lock"),
        "{}",
        error.render()
    );
    assert!(kept.exists());
    let (status, output) = finish(live)?;
    assert_eq!(status, Some(0), "{output}");
    assert_eq!(printed(&output, "OUTCOME"), Some("Downloaded"), "{output}");
    // Once it is over, the archive can be collected.
    let removed = gc_downloads(home.path(), &[])?;
    assert_eq!(removed.len(), 1);
    assert!(!kept.exists());
    assert_complete_tree(&home, &tool)?;
    Ok(())
}

fn assert_complete_tree(home: &Scratch, tool: &Tool) -> Test {
    let tree = home.path().join(tool.tree());
    assert_eq!(fs::read_to_string(tree.join(MARKER))?.trim(), tool.sha256());
    Ok(())
}
