//! The executor of `codebase run`: the only place of the product, with `exec`, that starts the
//! programs a user names. Each process is started in its own process group (Unix), with the
//! environment built for its task and nothing else; its output is read a line at a time by two
//! threads and printed with the task's prefix by the thread of the scheduler, so that the lines
//! of two tasks never mix inside a line.
//!
//! Stopping a task: on Unix, `SIGTERM` (or `SIGINT` for a Ctrl-C) then `SIGKILL` go to its
//! whole process group, through the safe API of `rustix`; when the first process of a group
//! exits, what is left of its group is killed before it is reaped, so that no child outlives
//! its task. On Windows, a termination ends the process tree with `taskkill /T /F` at once:
//! `std` has no job object, and `unsafe` is forbidden (`docs/run.md`).

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use codebase_run::{
    AttemptEnd, Event, Executor, Exit, Millis, Stop, Wake, codes, duration_text, escape_output,
};
use codebase_store::escape_control;
use codebase_tools::Diagnostic;

use super::prepare::{Prepared, Step};
use crate::tool_common::rendered;

/// What the threads send to the scheduler's thread.
pub(super) enum Message {
    /// A line of a process, without its end of line.
    Line {
        serial: u64,
        stderr: bool,
        text: Vec<u8>,
    },
    /// An output of a process is closed.
    Eof { serial: u64 },
    /// Ctrl-C.
    Interrupt,
}

/// A line longer than this is printed in parts: a task cannot fill the memory with one line.
const LINE_LIMIT: usize = 64 * 1024;

/// How long the output of a process that exited may stay open (a process that left its group
/// holds it): after that the task ends without waiting for it.
const DRAIN: Duration = Duration::from_secs(2);

/// How often the processes are looked at while nothing is printed.
const TICK: Duration = Duration::from_millis(25);

/// A running attempt: the process of its current step.
pub(super) struct Handle {
    task: usize,
    next_step: usize,
    current: Option<Proc>,
    /// Asked to stop: no further step of a `&&` chain starts.
    stopped: bool,
}

struct Proc {
    child: Child,
    serial: u64,
    /// The exit and when it was seen; the process is reaped then.
    exited: Option<(ExitStatus, Instant)>,
}

pub(super) struct Processes<'a> {
    tasks: &'a [Prepared],
    forced: &'a [(OsString, OsString)],
    origin: Instant,
    sender: Sender<Message>,
    receiver: Receiver<Message>,
    /// The closed outputs of each process.
    eofs: HashMap<u64, u8>,
    /// The task of each process, for the prefix of its lines.
    owners: HashMap<u64, usize>,
    next_serial: u64,
    kill_grace: Millis,
    last_stop: Vec<Option<Stop>>,
    last_end: Vec<Option<AttemptEnd>>,
}

impl<'a> Processes<'a> {
    pub(super) fn new(
        tasks: &'a [Prepared],
        forced: &'a [(OsString, OsString)],
        channel: (Sender<Message>, Receiver<Message>),
        kill_grace: Millis,
    ) -> Self {
        Self {
            tasks,
            forced,
            origin: Instant::now(),
            sender: channel.0,
            receiver: channel.1,
            eofs: HashMap::new(),
            owners: HashMap::new(),
            next_serial: 0,
            kill_grace,
            last_stop: vec![None; tasks.len()],
            last_end: vec![None; tasks.len()],
        }
    }

    fn id(&self, task: usize) -> &str {
        self.tasks.get(task).map_or("?", |t| t.id.as_str())
    }

    /// Prints a message of a thread, and counts a Ctrl-C.
    fn take(&mut self, message: Message, interrupts: &mut u32) {
        match message {
            Message::Line {
                serial,
                stderr,
                text,
            } => {
                let id = self.owners.get(&serial).map_or("?", |task| self.id(*task));
                let text = String::from_utf8_lossy(&text);
                let text = text.strip_suffix('\r').unwrap_or(&text);
                // An empty line has no space after the bar: no line ends with a blank.
                let line = if text.is_empty() {
                    format!("{id} |\n")
                } else {
                    format!("{id} | {}\n", escape_output(text))
                };
                // One write per line: the lines of two tasks never mix.
                if stderr {
                    std::io::stderr().lock().write_all(line.as_bytes()).ok();
                } else {
                    std::io::stdout().lock().write_all(line.as_bytes()).ok();
                }
            }
            Message::Eof { serial } => {
                *self.eofs.entry(serial).or_insert(0) += 1;
            }
            Message::Interrupt => *interrupts += 1,
        }
    }

    /// Prints every line still in the channel.
    pub(super) fn drain(&mut self) {
        let mut ignored = 0;
        while let Ok(message) = self.receiver.try_recv() {
            self.take(message, &mut ignored);
        }
        std::io::stdout().flush().ok();
    }

    /// Starts the next step of `handle`'s task.
    fn spawn_next(&mut self, handle: &mut Handle) -> Result<(), String> {
        let task = self.tasks.get(handle.task).ok_or("no such task")?;
        let step = task.steps.get(handle.next_step).ok_or("no step left")?;
        handle.next_step += 1;
        let mut command = Command::new(&step.program);
        command
            .args(&step.args)
            .current_dir(&task.cwd)
            .env_clear()
            .envs(task.env.iter().map(|(k, v)| (k, v)))
            .envs(step.env.iter().map(|(k, v)| (k, v)))
            .envs(self.forced.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        raw_argument(&mut command, step);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // Its own group: a signal reaches the task and its children, not Codebase.
            command.process_group(0);
        }
        let mut child = command.spawn().map_err(|error| {
            format!(
                "`{}` could not be started: {error}",
                escape_control(&step.program.to_string_lossy())
            )
        })?;
        self.next_serial += 1;
        let serial = self.next_serial;
        self.owners.insert(serial, handle.task);
        let readers = [
            child
                .stdout
                .take()
                .map(|p| Box::new(p) as Box<dyn Read + Send>),
            child
                .stderr
                .take()
                .map(|p| Box::new(p) as Box<dyn Read + Send>),
        ];
        for (stderr, pipe) in [false, true].into_iter().zip(readers) {
            let Some(pipe) = pipe else {
                self.sender.send(Message::Eof { serial }).ok();
                continue;
            };
            let sender = self.sender.clone();
            let started = std::thread::Builder::new()
                .name(format!("output-{serial}"))
                .spawn(move || read_lines(pipe, serial, stderr, &sender));
            if started.is_err() {
                self.sender.send(Message::Eof { serial }).ok();
            }
        }
        handle.current = Some(Proc {
            child,
            serial,
            exited: None,
        });
        Ok(())
    }

    fn not_started(&self, task: usize, why: &str) {
        let diagnostic = Diagnostic::new(
            codes::COMMAND_NOT_STARTED,
            format!("`{}`: {why}", self.id(task)),
            "the program of the task was found, and the system refused to start it",
            "check that the file is a program of this system and that it may be run",
            "codebase.toml",
            "",
            None,
        );
        eprint!("{}", rendered(&diagnostic));
    }
}

/// Windows: the command line of `cmd` as it is written; elsewhere nothing.
#[cfg(windows)]
fn raw_argument(command: &mut Command, step: &Step) {
    use std::os::windows::process::CommandExt;
    if let Some(raw) = &step.raw {
        command.raw_arg(raw);
    }
}

#[cfg(not(windows))]
fn raw_argument(_command: &mut Command, _step: &Step) {}

/// Reads `pipe` and sends its lines, then its end. A last line without an end of line is sent
/// as a line.
fn read_lines(mut pipe: Box<dyn Read + Send>, serial: u64, stderr: bool, sender: &Sender<Message>) {
    let mut pending: Vec<u8> = Vec::new();
    let mut buffer = [0_u8; 8192];
    loop {
        let read = match pipe.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => read,
        };
        pending.extend(buffer.iter().take(read));
        while let Some(end) = pending.iter().position(|b| *b == b'\n') {
            let rest = pending.split_off(end + 1);
            pending.pop();
            let text = std::mem::replace(&mut pending, rest);
            sender
                .send(Message::Line {
                    serial,
                    stderr,
                    text,
                })
                .ok();
        }
        if pending.len() > LINE_LIMIT {
            let text = std::mem::take(&mut pending);
            sender
                .send(Message::Line {
                    serial,
                    stderr,
                    text,
                })
                .ok();
        }
    }
    if !pending.is_empty() {
        sender
            .send(Message::Line {
                serial,
                stderr,
                text: pending,
            })
            .ok();
    }
    sender.send(Message::Eof { serial }).ok();
}

/// The exit of a process that has exited, reaped; `None` while it runs. On Unix, the rest of its
/// group is killed first, while its id still holds the group.
#[cfg(unix)]
fn exited(child: &mut Child) -> Option<ExitStatus> {
    use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
    let pid = Pid::from_child(child);
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    match waitid(WaitId::Pid(pid), options) {
        Ok(Some(_)) => {
            // A child that outlives its task would hold its output and run on unseen.
            kill_process_group(pid, Signal::KILL).ok();
            child.wait().ok()
        }
        Ok(None) => None,
        Err(_) => child.try_wait().ok().flatten(),
    }
}

#[cfg(not(unix))]
fn exited(child: &mut Child) -> Option<ExitStatus> {
    child.try_wait().ok().flatten()
}

/// How the scheduler sees an exit status.
fn exit_of(status: ExitStatus) -> Exit {
    if status.success() {
        return Exit::Success;
    }
    match status.code() {
        Some(code) => Exit::Failure(format!("exit {code}")),
        None => Exit::Failure(signal_text(status)),
    }
}

#[cfg(unix)]
fn signal_text(status: ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    status
        .signal()
        .map_or_else(|| "stopped".to_owned(), |signal| format!("signal {signal}"))
}

#[cfg(not(unix))]
fn signal_text(_status: ExitStatus) -> String {
    "stopped".to_owned()
}

/// Sends `signal` to the group of a process that is not reaped yet: its id is still its own.
#[cfg(unix)]
fn signal_group(proc: &Proc, stop: Option<Stop>) {
    use rustix::process::{Pid, Signal, kill_process_group};
    if proc.exited.is_some() {
        return;
    }
    let signal = match stop {
        Some(Stop::Interrupt) => Signal::INT,
        Some(Stop::Timeout | Stop::FailFast) => Signal::TERM,
        None => Signal::KILL,
    };
    kill_process_group(Pid::from_child(&proc.child), signal).ok();
}

/// Windows: a termination request and a kill both end the tree at once; a Ctrl-C has already
/// reached the processes of the console.
#[cfg(windows)]
fn signal_group(proc: &Proc, stop: Option<Stop>) {
    if proc.exited.is_some() || stop == Some(Stop::Interrupt) {
        return;
    }
    let taskkill = std::env::var_os("SystemRoot").map_or_else(
        || std::path::PathBuf::from("taskkill"),
        |root| {
            std::path::PathBuf::from(root)
                .join("System32")
                .join("taskkill.exe")
        },
    );
    Command::new(taskkill)
        .args(["/PID", &proc.child.id().to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok();
}

#[cfg(not(any(unix, windows)))]
fn signal_group(_proc: &Proc, _stop: Option<Stop>) {}

fn millis(duration: Duration) -> Millis {
    Millis::try_from(duration.as_millis()).unwrap_or(Millis::MAX)
}

impl Executor for Processes<'_> {
    type Handle = Handle;

    fn now(&mut self) -> Millis {
        millis(self.origin.elapsed())
    }

    fn start(&mut self, task: usize, _attempt: u32) -> Result<Handle, String> {
        let mut handle = Handle {
            task,
            next_step: 0,
            current: None,
            stopped: false,
        };
        self.spawn_next(&mut handle)?;
        Ok(handle)
    }

    fn poll(&mut self, handle: &mut Handle) -> Option<Exit> {
        loop {
            let proc = handle.current.as_mut()?;
            if proc.exited.is_none() {
                let status = exited(&mut proc.child)?;
                proc.exited = Some((status, Instant::now()));
            }
            let (status, at) = proc.exited?;
            let closed = self.eofs.get(&proc.serial).copied().unwrap_or(0) >= 2;
            if !closed && at.elapsed() < DRAIN {
                return None;
            }
            self.eofs.remove(&proc.serial);
            handle.current = None;
            let steps = self.tasks.get(handle.task).map_or(0, |t| t.steps.len());
            if status.success() && !handle.stopped && handle.next_step < steps {
                if let Err(why) = self.spawn_next(handle) {
                    self.not_started(handle.task, &why);
                    return Some(Exit::Failure("could not be started".to_owned()));
                }
                continue;
            }
            return Some(exit_of(status));
        }
    }

    fn terminate(&mut self, handle: &mut Handle, why: Stop) {
        handle.stopped = true;
        if let Some(proc) = &handle.current {
            signal_group(proc, Some(why));
        }
    }

    fn kill(&mut self, handle: &mut Handle) {
        handle.stopped = true;
        if let Some(proc) = &handle.current {
            signal_group(proc, None);
        }
    }

    fn wait(&mut self, until: Option<Millis>) -> Wake {
        let now = self.origin.elapsed();
        let mut limit = now + TICK;
        if let Some(until) = until {
            limit = limit.min(Duration::from_millis(until));
        }
        let mut interrupts = 0;
        if let Ok(message) = self.receiver.recv_timeout(limit.saturating_sub(now)) {
            self.take(message, &mut interrupts);
            // Bounded: a task that prints without end does not stop the scheduler.
            for _ in 0..1024 {
                let Ok(message) = self.receiver.try_recv() else {
                    break;
                };
                self.take(message, &mut interrupts);
            }
        }
        Wake {
            now: millis(self.origin.elapsed()),
            interrupts,
        }
    }

    fn event(&mut self, event: &Event) {
        let line = match event {
            Event::Started { .. } | Event::Finished { .. } => None,
            Event::Ended { task, end, .. } => {
                if let Some(last) = self.last_end.get_mut(*task) {
                    *last = Some(end.clone());
                }
                match end {
                    AttemptEnd::Failed(text) => Some(format!("{}: failed: {text}", self.id(*task))),
                    AttemptEnd::NotStarted(why) => {
                        self.not_started(*task, why);
                        None
                    }
                    AttemptEnd::Succeeded | AttemptEnd::TimedOut | AttemptEnd::Stopped => None,
                }
            }
            Event::Retry { task, next, of, .. } => {
                let cause = match self.last_end.get(*task).cloned().flatten() {
                    Some(AttemptEnd::Failed(text)) => text,
                    Some(AttemptEnd::TimedOut) => "timed out".to_owned(),
                    Some(AttemptEnd::NotStarted(_)) => "could not be started".to_owned(),
                    Some(AttemptEnd::Succeeded | AttemptEnd::Stopped) | None => String::new(),
                };
                Some(format!(
                    "{}: attempt {next} of {of} (attempt {}: {cause})",
                    self.id(*task),
                    next.saturating_sub(1)
                ))
            }
            Event::Terminate { task, why, .. } => {
                if let Some(last) = self.last_stop.get_mut(*task) {
                    *last = Some(*why);
                }
                let id = self.id(*task);
                match why {
                    Stop::Timeout => Some(format!(
                        "{id}: timed out after {}: terminating",
                        self.tasks
                            .get(*task)
                            .and_then(|t| t.timeout.as_deref())
                            .unwrap_or("its timeout")
                    )),
                    Stop::FailFast => Some(format!(
                        "{id}: terminating: another task failed (--fail-fast)"
                    )),
                    Stop::Interrupt => None,
                }
            }
            Event::Kill { task, .. } => {
                let id = self.id(*task);
                match self.last_stop.get(*task).copied().flatten() {
                    Some(Stop::Interrupt) | None => Some(format!("{id}: killing")),
                    Some(Stop::Timeout | Stop::FailFast) => Some(format!(
                        "{id}: still running {} after the termination request: killing",
                        grace_text(self.kill_grace)
                    )),
                }
            }
            Event::Interrupt { count, .. } => Some(if *count == 1 {
                "interrupted: stopping the running tasks; Ctrl-C again kills them".to_owned()
            } else {
                "interrupted again: killing the running tasks".to_owned()
            }),
        };
        if let Some(line) = line {
            std::io::stderr()
                .lock()
                .write_all(format!("codebase: {line}\n").as_bytes())
                .ok();
        }
    }
}

/// The grace as the command line writes it: `700ms`, `10s`.
fn grace_text(grace: Millis) -> String {
    if grace.is_multiple_of(1000) {
        format!("{}s", grace / 1000)
    } else if grace < 1000 {
        format!("{grace}ms")
    } else {
        duration_text(grace)
    }
}
