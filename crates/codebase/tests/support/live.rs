//! A `codebase` process whose output is read while it runs (MIS-0027): a test waits for a line
//! of its standard error, such as the waiting message, before it acts. The process is killed
//! when the value is dropped, also on a panic.
//!
//! Not every test binary that includes this module uses all of it.
#![allow(dead_code)]

use std::error::Error;
use std::io::Read;
use std::process::{Child, Command, ExitStatus};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Live {
    child: Child,
    out: Arc<Mutex<Vec<u8>>>,
    err: Arc<Mutex<Vec<u8>>>,
    /// One message per output read to its end.
    closed: Receiver<()>,
}

fn reader(
    pipe: Option<impl Read + Send + 'static>,
    into: &Arc<Mutex<Vec<u8>>>,
) -> mpsc::Receiver<()> {
    let (sender, receiver) = mpsc::channel();
    let into = Arc::clone(into);
    std::thread::spawn(move || {
        if let Some(mut pipe) = pipe {
            let mut buffer = [0_u8; 4096];
            while let Ok(read) = pipe.read(&mut buffer) {
                if read == 0 {
                    break;
                }
                if let Ok(mut all) = into.lock() {
                    all.extend(buffer.iter().take(read));
                }
            }
        }
        sender.send(()).ok();
    });
    receiver
}

impl Live {
    /// Starts `command`, whose standard output and error must be piped.
    pub fn spawn(command: &mut Command) -> Result<Self, Box<dyn Error>> {
        let mut child = command.spawn()?;
        let out = Arc::new(Mutex::new(Vec::new()));
        let err = Arc::new(Mutex::new(Vec::new()));
        let out_closed = reader(child.stdout.take(), &out);
        let err_closed = reader(child.stderr.take(), &err);
        let (sender, closed) = mpsc::channel();
        std::thread::spawn(move || {
            for receiver in [out_closed, err_closed] {
                receiver.recv().ok();
                sender.send(()).ok();
            }
        });
        Ok(Self {
            child,
            out,
            err,
            closed,
        })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn stdout(&self) -> String {
        self.out
            .lock()
            .map(|b| String::from_utf8_lossy(&b).replace("\r\n", "\n"))
            .unwrap_or_default()
    }

    pub fn stderr(&self) -> String {
        self.err
            .lock()
            .map(|b| String::from_utf8_lossy(&b).replace("\r\n", "\n"))
            .unwrap_or_default()
    }

    /// Waits up to `within` for `needle` in the standard error; its text then.
    pub fn wait_stderr(
        &mut self,
        needle: &str,
        within: Duration,
    ) -> Result<String, Box<dyn Error>> {
        let start = Instant::now();
        loop {
            let text = self.stderr();
            if text.contains(needle) {
                return Ok(text);
            }
            if start.elapsed() > within {
                return Err(format!("`{needle}` never came; stderr: {text}").into());
            }
            if let Some(status) = self.child.try_wait()? {
                std::thread::sleep(Duration::from_millis(200));
                let text = self.stderr();
                if text.contains(needle) {
                    return Ok(text);
                }
                return Err(format!(
                    "exited ({status}) without `{needle}`; stderr: {text}; stdout: {}",
                    self.stdout()
                )
                .into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Waits up to `within` for the process to exit and its outputs to close; a process that
    /// does not exit is killed and is an error.
    pub fn finish(&mut self, within: Duration) -> Result<ExitStatus, Box<dyn Error>> {
        let start = Instant::now();
        let status = loop {
            if let Some(status) = self.child.try_wait()? {
                break status;
            }
            if start.elapsed() > within {
                self.child.kill().ok();
                self.child.wait().ok();
                return Err(format!(
                    "codebase did not exit within {within:?}; stderr: {}",
                    self.stderr()
                )
                .into());
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        for _ in 0..2 {
            self.closed
                .recv_timeout(Duration::from_secs(10))
                .map_err(|_| "the output of codebase stays open: a process holds it")?;
        }
        Ok(status)
    }

    /// Kills the process unconditionally (`SIGKILL` on Unix).
    pub fn kill(&mut self) -> Result<(), Box<dyn Error>> {
        self.child.kill()?;
        self.child.wait()?;
        Ok(())
    }

    /// Whether it still runs.
    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

/// The text with what changes from run to run masked: durations (`1.2s`, `2m10s`, `1h5m`,
/// `0s`) as `<d>`, process ids after `pid ` as `<pid>`.
pub fn masked(text: &str) -> Result<String, Box<dyn Error>> {
    let durations = regex::Regex::new(r"\b\d+h\d+m\b|\b\d+m\d+s\b|\b\d+(\.\d+)?s\b")?;
    let pids = regex::Regex::new(r"pid \d+")?;
    let text = pids.replace_all(text, "pid <pid>");
    Ok(durations.replace_all(&text, "<d>").into_owned())
}
