//! Installs in child processes: the test binary re-run on its own `child` test, which reads
//! what to do from the environment. A hook can stop the child at a stage, to hold the per-tool
//! lock for a while or to exit as a crash would, without running any cleanup.

use std::error::Error;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use codebase_fetch::HttpTransport;
use codebase_store::{Options, Stage, install};
use codebase_tools::Archive;

use crate::tool::{PLATFORM, Tool, VERSION};

/// The exit status of a child stopped by its hook, as a crash.
pub const CRASH_STATUS: i32 = 70;

/// What a child does: install the fixture `acme-hello.tar.gz` served at `url` into `home`.
pub struct Job<'a> {
    pub home: &'a Path,
    pub url: &'a str,
    /// The stage at which the hook acts, and how: `hold:<ms>` or `exit`.
    pub hook: Option<(Stage, &'a str)>,
    /// A file the hook creates when it is reached, before it acts.
    pub signal: Option<&'a Path>,
    pub lock_wait: Duration,
}

impl Job<'_> {
    pub fn spawn(&self) -> Result<Child, Box<dyn Error>> {
        let mut command = Command::new(std::env::current_exe()?);
        command
            .args(["child", "--exact", "--nocapture", "--test-threads", "1"])
            .env("STORE_CHILD", "1")
            .env("STORE_HOME", self.home)
            .env("STORE_URL", self.url)
            .env("STORE_LOCK_WAIT_MS", self.lock_wait.as_millis().to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some((stage, action)) = self.hook {
            command.env("STORE_HOOK", format!("{stage:?}"));
            command.env("STORE_HOOK_ACTION", action);
        }
        if let Some(signal) = self.signal {
            command.env("STORE_SIGNAL", signal);
        }
        Ok(command.spawn()?)
    }
}

/// Waits for a child and returns its exit code and what it printed.
pub fn finish(child: Child) -> Result<(Option<i32>, String), Box<dyn Error>> {
    let output = child.wait_with_output()?;
    Ok((
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

/// Waits until `path` exists, for at most a minute.
pub fn wait_for(path: &Path) -> Result<(), Box<dyn Error>> {
    let start = Instant::now();
    while !path.exists() {
        if start.elapsed() > Duration::from_secs(60) {
            return Err(format!("{} never appeared", path.display()).into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// The line a child printed after `key=`.
pub fn printed<'a>(output: &'a str, key: &str) -> Option<&'a str> {
    output
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{key}=")))
}

fn hook(stage: Stage) {
    if std::env::var("STORE_HOOK").ok() != Some(format!("{stage:?}")) {
        return;
    }
    if let Ok(signal) = std::env::var("STORE_SIGNAL") {
        drop(std::fs::write(signal, "reached"));
    }
    let action = std::env::var("STORE_HOOK_ACTION").unwrap_or_default();
    if action == "exit" {
        std::process::exit(CRASH_STATUS);
    }
    if let Some(ms) = action.strip_prefix("hold:").and_then(|ms| ms.parse().ok()) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

/// The body of the `child` test: nothing unless the test binary was started by [`Job::spawn`].
pub fn run() -> Result<(), Box<dyn Error>> {
    if std::env::var("STORE_CHILD").is_err() {
        return Ok(());
    }
    let home = std::path::PathBuf::from(std::env::var("STORE_HOME")?);
    let url = std::env::var("STORE_URL")?;
    let lock_wait = Duration::from_millis(std::env::var("STORE_LOCK_WAIT_MS")?.parse()?);
    let tool = Tool::new(
        "acme-hello",
        "acme-hello.tar.gz",
        Archive::TarGz,
        "acme-hello/bin/acme-hello",
        &url,
    )?;
    let options = Options {
        lock_wait,
        test_hook: Some(hook),
        ..Options::default()
    };
    let outcome = install(
        &home,
        &tool.entry,
        &tool.manifest,
        VERSION,
        PLATFORM,
        &HttpTransport::loopback_http_for_tests(),
        &options,
    );
    match outcome {
        Ok(installed) => {
            // libtest has written `test child ... ` without a line end.
            println!("\nOUTCOME={:?}", installed.outcome);
            Ok(())
        }
        Err(error) => {
            println!("\nCODE={}", error.code());
            println!("{}", error.render());
            Err(error.into())
        }
    }
}
