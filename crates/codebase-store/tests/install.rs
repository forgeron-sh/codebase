//! Milestone J1 acceptance check: a tool installs with the layout of design/05 section 7,
//! reinstalls without a request, is located, and a tool that breaks a rule leaves nothing under
//! its final name.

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
use codebase_store::{MARKER, Options, Outcome, Sha256, codes, gc_downloads, install, locate};
use codebase_tools::Archive;

use scratch::Scratch;
use server::Server;
use tool::{PLATFORM, Tool, VERSION};

type Test = Result<(), Box<dyn Error>>;

/// The names in a directory, sorted.
fn names(dir: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        out.push(entry?.file_name().to_string_lossy().into_owned());
    }
    out.sort();
    Ok(out)
}

fn serve(tool_file: &str) -> Result<Server, Box<dyn Error>> {
    Server::start(
        vec![(format!("/{tool_file}"), tool::fixture(tool_file)?)],
        Duration::ZERO,
    )
}

fn hello(
    server: &Server,
    file: &str,
    kind: Archive,
    bin_path: &str,
) -> Result<Tool, Box<dyn Error>> {
    Tool::new(
        "acme-hello",
        file,
        kind,
        bin_path,
        &server.url(&format!("/{file}")),
    )
}

fn run(
    home: &Path,
    tool: &Tool,
    options: &Options,
) -> Result<codebase_store::Installed, codebase_store::StoreError> {
    install(
        home,
        &tool.entry,
        &tool.manifest,
        VERSION,
        PLATFORM,
        &HttpTransport::loopback_http_for_tests(),
        options,
    )
}

/// The tree is complete, read-only, holds the marker, and the archive is kept.
fn assert_installed(home: &Scratch, tool: &Tool, bin_path: &str) -> Test {
    let tree = home.path().join(tool.tree());
    let marker = fs::read_to_string(tree.join(MARKER))?;
    assert_eq!(marker.trim(), tool.sha256());
    let bin = tree.join(bin_path);
    let meta = fs::symlink_metadata(&bin)?;
    assert!(meta.is_file(), "{bin_path} is not a file");
    assert!(meta.permissions().readonly(), "{bin_path} is writable");
    assert!(fs::metadata(tree.join(MARKER))?.permissions().readonly());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(meta.permissions().mode() & 0o777, 0o555, "{bin_path}");
        for dir in [
            tree.clone(),
            tree.join("acme-hello"),
            tree.join("acme-hello/bin"),
        ] {
            let mode = fs::metadata(&dir)?.permissions().mode() & 0o777;
            assert_eq!(mode & 0o222, 0, "{} is writable", dir.display());
        }
    }
    let downloads = home.listing("tools/.downloads")?;
    assert_eq!(downloads, vec![tool.sha256().to_owned()]);
    assert_eq!(
        fs::read(home.path().join("tools/.downloads").join(tool.sha256()))?,
        tool.bytes
    );
    assert_eq!(
        home.listing("tools/.locks")?,
        vec!["acme-hello.lock".to_owned()]
    );
    // Nothing else beside the tree: no temporary name is left.
    assert_eq!(
        names(&home.path().join("tools/acme-hello/1.0.0"))?,
        vec![PLATFORM.id().to_owned()]
    );
    Ok(())
}

fn install_installs_again_for_free_and_locates(file: &str, kind: Archive, bin_path: &str) -> Test {
    let home = Scratch::new("j1")?;
    let server = serve(file)?;
    let tool = hello(&server, file, kind, bin_path)?;
    let path = format!("/{file}");

    let first = run(home.path(), &tool, &Options::default())?;
    assert_eq!(first.outcome, Outcome::Downloaded);
    assert_eq!(server.count(&path), 1);
    assert_eq!(first.dir, home.path().join(tool.tree()));
    assert_installed(&home, &tool, bin_path)?;

    let second = run(home.path(), &tool, &Options::default())?;
    assert_eq!(second.outcome, Outcome::AlreadyInstalled);
    assert_eq!(server.count(&path), 1, "a second install made a request");
    assert_eq!(second.bins, first.bins);

    let bins = locate(home.path(), "acme-hello", VERSION, PLATFORM, &tool.manifest)?;
    assert_eq!(bins.len(), 1);
    let bin = bins.first().ok_or("no binary")?;
    assert_eq!(bin.bin_path, bin_path);
    assert!(bin.path.is_absolute());
    assert_eq!(
        bin.path,
        std::path::absolute(home.path().join(tool.tree()).join(bin_path))?
    );
    assert_eq!(bins, first.bins);
    Ok(())
}

#[test]
fn a_tar_gz_tool_installs_reinstalls_for_free_and_is_located() -> Test {
    install_installs_again_for_free_and_locates(
        "acme-hello.tar.gz",
        Archive::TarGz,
        "acme-hello/bin/acme-hello",
    )
}

#[test]
fn a_zip_tool_installs_reinstalls_for_free_and_is_located() -> Test {
    install_installs_again_for_free_and_locates(
        "acme-hello.zip",
        Archive::Zip,
        "acme-hello/bin/acme-hello.exe",
    )
}

/// What is left in `tools/acme-hello/1.0.0`: only temporary names, never the final one.
fn assert_nothing_final(home: &Scratch) -> Test {
    for name in home.listing("tools/acme-hello/1.0.0")? {
        assert!(
            name.starts_with(".tmp-"),
            "{name} is left under a final name"
        );
    }
    assert!(
        !home
            .path()
            .join("tools/acme-hello/1.0.0")
            .join(PLATFORM.id())
            .exists()
    );
    Ok(())
}

#[test]
fn a_tool_with_a_missing_bin_path_is_refused_and_leaves_only_temporary_names() -> Test {
    let home = Scratch::new("j1-bin")?;
    let server = serve("acme-hello.tar.gz")?;
    let tool = hello(
        &server,
        "acme-hello.tar.gz",
        Archive::TarGz,
        "acme-hello/bin/missing",
    )?;
    let error = run(home.path(), &tool, &Options::default())
        .err()
        .ok_or("installed")?;
    assert_eq!(error.code(), codebase_fetch::codes::BIN_MISSING);
    assert_nothing_final(&home)?;
    let error = locate(home.path(), "acme-hello", VERSION, PLATFORM, &tool.manifest)
        .err()
        .ok_or("located")?;
    assert_eq!(error.code(), codes::NOT_INSTALLED);
    Ok(())
}

#[test]
fn an_archive_that_holds_the_marker_is_refused() -> Test {
    let home = Scratch::new("j1-marker")?;
    let server = serve("acme-marker.tar.gz")?;
    let url = server.url("/acme-marker.tar.gz");
    let tool = Tool::new(
        "acme-hello",
        "acme-marker.tar.gz",
        Archive::TarGz,
        "bin/acme-marker",
        &url,
    )?;
    let error = run(home.path(), &tool, &Options::default())
        .err()
        .ok_or("installed")?;
    assert_eq!(error.code(), codes::RESERVED_NAME);
    assert_nothing_final(&home)?;
    Ok(())
}

#[test]
fn a_tree_without_the_marker_is_incomplete_and_replaced() -> Test {
    let home = Scratch::new("j1-incomplete")?;
    let server = serve("acme-hello.tar.gz")?;
    let tool = hello(
        &server,
        "acme-hello.tar.gz",
        Archive::TarGz,
        "acme-hello/bin/acme-hello",
    )?;
    let tree = home.path().join(tool.tree());
    fs::create_dir_all(tree.join("acme-hello"))?;
    fs::write(tree.join("left-over"), "half an install")?;
    let error = locate(home.path(), "acme-hello", VERSION, PLATFORM, &tool.manifest)
        .err()
        .ok_or("an incomplete tree was located")?;
    assert_eq!(error.code(), codes::NOT_INSTALLED);

    let installed = run(home.path(), &tool, &Options::default())?;
    assert_eq!(installed.outcome, Outcome::Downloaded);
    assert!(!tree.join("left-over").exists());
    assert_installed(&home, &tool, "acme-hello/bin/acme-hello")?;
    Ok(())
}

#[test]
fn a_tree_whose_marker_names_another_archive_is_replaced() -> Test {
    let home = Scratch::new("j1-other")?;
    let server = serve("acme-hello.tar.gz")?;
    let tool = hello(
        &server,
        "acme-hello.tar.gz",
        Archive::TarGz,
        "acme-hello/bin/acme-hello",
    )?;
    let tree = home.path().join(tool.tree());
    fs::create_dir_all(&tree)?;
    fs::write(tree.join(MARKER), "0".repeat(64))?;
    let installed = run(home.path(), &tool, &Options::default())?;
    assert_eq!(installed.outcome, Outcome::Downloaded);
    assert_installed(&home, &tool, "acme-hello/bin/acme-hello")?;
    Ok(())
}

#[test]
fn inputs_that_cannot_name_a_place_in_the_store_are_refused() -> Test {
    let home = Scratch::new("j1-input")?;
    let server = serve("acme-hello.tar.gz")?;
    let tool = hello(
        &server,
        "acme-hello.tar.gz",
        Archive::TarGz,
        "acme-hello/bin/acme-hello",
    )?;

    let mut other = Tool::new(
        "acme-hello",
        "acme-hello.tar.gz",
        Archive::TarGz,
        "acme-hello/bin/acme-hello",
        &server.url("/acme-hello.tar.gz"),
    )?;
    other.entry.id = "darwin-arm64".to_owned();
    let error = run(home.path(), &other, &Options::default())
        .err()
        .ok_or("installed")?;
    assert_eq!(error.code(), codes::INVALID_INPUT, "{}", error.render());

    other.entry = tool.entry.clone();
    other.entry.sha256 = "../../x".to_owned();
    let error = run(home.path(), &other, &Options::default())
        .err()
        .ok_or("installed")?;
    assert_eq!(error.code(), codes::INVALID_INPUT, "{}", error.render());

    for name in ["../acme", ".acme", "", "a/b", "a\\b"] {
        let mut named = Tool::new(
            "acme-hello",
            "acme-hello.tar.gz",
            Archive::TarGz,
            "acme-hello/bin/acme-hello",
            &server.url("/acme-hello.tar.gz"),
        )?;
        named.manifest.name = name.to_owned();
        let error = run(home.path(), &named, &Options::default())
            .err()
            .ok_or("installed")?;
        assert_eq!(
            error.code(),
            codes::INVALID_INPUT,
            "{name:?}: {}",
            error.render()
        );
        let error = locate(home.path(), name, VERSION, PLATFORM, &named.manifest)
            .err()
            .ok_or("located")?;
        assert_eq!(error.code(), codes::INVALID_INPUT, "{name:?}");
    }

    // A version `codebase-tools` refuses keeps its code.
    let error = install(
        home.path(),
        &tool.entry,
        &tool.manifest,
        "../1",
        PLATFORM,
        &HttpTransport::loopback_http_for_tests(),
        &Options::default(),
    )
    .err()
    .ok_or("installed")?;
    assert_eq!(error.code(), codebase_tools::codes::INVALID_VALUE);
    assert_eq!(server.count("/acme-hello.tar.gz"), 0);
    assert!(!home.path().join("tools/acme-hello").exists());
    Ok(())
}

#[test]
fn a_tool_that_is_not_installed_is_not_located() -> Test {
    let home = Scratch::new("j1-locate")?;
    let tool = Tool::new(
        "acme-hello",
        "acme-hello.tar.gz",
        Archive::TarGz,
        "acme-hello/bin/acme-hello",
        "http://127.0.0.1:9/acme-hello.tar.gz",
    )?;
    let error = locate(home.path(), "acme-hello", VERSION, PLATFORM, &tool.manifest)
        .err()
        .ok_or("located")?;
    assert_eq!(error.code(), codes::NOT_INSTALLED);
    assert!(error.render().contains("acme-hello"));
    assert!(!error.render().contains(&home.path().display().to_string()));
    // Locating reads only: nothing was created.
    assert!(home.listing("")?.is_empty());
    Ok(())
}

#[test]
fn gc_removes_the_downloads_not_kept_and_never_a_temporary_one() -> Test {
    let home = Scratch::new("j1-gc")?;
    let downloads = home.path().join("tools/.downloads");
    fs::create_dir_all(downloads.join("tmp-live"))?;
    let (a, b) = ("a".repeat(64), "b".repeat(64));
    fs::write(downloads.join(&a), "a")?;
    fs::write(downloads.join(&b), "b")?;
    fs::write(downloads.join("tmp-file"), "being written")?;
    let keep = [Sha256::parse(&a).ok_or("a")?];
    let removed = gc_downloads(home.path(), &keep)?;
    assert_eq!(removed, vec![Sha256::parse(&b).ok_or("b")?]);
    assert_eq!(
        home.listing("tools/.downloads")?,
        vec![a.clone(), "tmp-file".to_owned(), "tmp-live/".to_owned()]
    );
    assert_eq!(gc_downloads(home.path(), &keep)?, Vec::new());
    assert!(Sha256::parse(&"A".repeat(64)).is_none());
    assert!(Sha256::parse("tmp-file").is_none());
    // A store with no downloads yet has nothing to collect.
    let empty = Scratch::new("j1-gc-empty")?;
    assert_eq!(gc_downloads(empty.path(), &keep)?, Vec::new());
    Ok(())
}

#[test]
fn a_diagnostic_names_paths_relative_to_the_home() -> Test {
    let home = Scratch::new("j1-rel")?;
    let server = serve("acme-hello.tar.gz")?;
    let tool = hello(
        &server,
        "acme-hello.tar.gz",
        Archive::TarGz,
        "acme-hello/bin/missing",
    )?;
    let error = run(home.path(), &tool, &Options::default())
        .err()
        .ok_or("installed")?;
    assert_eq!(error.code(), codebase_fetch::codes::BIN_MISSING);
    let shown = home.path().display().to_string();
    assert!(!error.render().contains(&shown), "{}", error.render());
    Ok(())
}

#[test]
fn a_file_error_of_the_store_names_the_path_relative_to_the_home() -> Test {
    let home = Scratch::new("j1-io")?;
    let server = serve("acme-hello.tar.gz")?;
    let tool = hello(
        &server,
        "acme-hello.tar.gz",
        Archive::TarGz,
        "acme-hello/bin/acme-hello",
    )?;
    fs::create_dir_all(home.path().join("tools"))?;
    // The directory of the kept downloads cannot be created: a file has its name.
    fs::write(home.path().join("tools/.downloads"), "not a directory")?;
    let error = run(home.path(), &tool, &Options::default())
        .err()
        .ok_or("installed")?;
    assert_eq!(error.code(), codes::IO, "{}", error.render());
    assert_eq!(error.diagnostic().manifest, "tools/.downloads");
    let shown = home.path().display().to_string();
    assert!(!error.render().contains(&shown), "{}", error.render());
    assert!(!home.path().join(tool.tree()).exists());
    Ok(())
}
