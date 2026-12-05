//! The executor of `codebase run`: the only place of the product, with `exec`, that starts the
//! programs a user names. Each process is started in its own process group (Unix), with the
//! environment built for its task and nothing else; its output is read a line at a time by two
//! threads, which hand each line, with the task's prefix, to the one writer of `output` (whole
//! lines: the lines of two tasks never mix inside a line). The scheduler's thread only waits on
//! a channel of control messages (an output closed, a Ctrl-C), which never wait behind lines.
//!
//! Stopping a task: on Unix, `SIGTERM` (or `SIGINT` for a Ctrl-C) then `SIGKILL` go to its
//! whole process group, through the safe API of `rustix`; when the first process of a group
//! exits, what is left of its group is killed before it is reaped, so that no child outlives
//! its task. On Windows, a termination ends the process tree with `taskkill /T /F` at once:
//! `std` has no job object, and `unsafe` is forbidden (`docs/run.md`).
//!
//! A task of a class takes a slot of that class (`codebase-broker`, `docs/resources.md`)
//! immediately before its first process starts, without waiting: when every slot is held, the
//! scheduler is told to wait and asks again. The slot is kept across the task's retries and
//! released when the scheduler says the task finished, however it ended.
//!
//! With `--observe` (MIS-0042), the observer takes its snapshot before a task when the task is
//! admitted for the first time, and after it when the scheduler says it finished; the time the
//! snapshots take is left out of the clock the scheduler is given, so that it counts in no
//! task's timeout or duration.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Read;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use codebase_broker::{Holder, Slot, Taken, try_take};
use codebase_run::document::Tests;
use codebase_run::{
    Admission, AttemptEnd, Event, Executor, Exit, Millis, ReadyAnswer, Stop, Wake, codes,
    duration_text, escape_output,
};
use codebase_store::escape_control;
use codebase_tools::Diagnostic;

use super::cache::{Cache, Logs, Restore};
use super::observe::Observer;
use super::output::{Activity, Output, Panel, Stream};
use super::prepare::{Broker, Prepared, Step};
use super::probe::{LogWatch, Prober, Spec};
use super::reports::TaskReports;
use super::steps::Tracker;
use crate::tool_common::rendered;

/// What the threads send to the scheduler's thread: few messages, never a line.
pub(super) enum Message {
    /// An output of a process is closed.
    Eof { serial: u64 },
    /// Everything queued for printing before a flush is written.
    Flushed,
    /// Ctrl-C.
    Interrupt,
}

/// A line longer than this many bytes is printed in parts, each cut between two characters: a
/// task cannot fill the memory with one line.
pub(super) const LINE_LIMIT: usize = 64 * 1024;

/// How long the output of a process that exited may stay open with nothing read from it while
/// its readers are free to read (a process that left its group holds it), or, for a task that
/// was asked to stop, how long after its exit: after that the task ends without the rest of its
/// output, which is read and dropped. A reader waiting for room in the queue does not count:
/// a task that ended on its own is read to its end, however slow the reader of Codebase.
const DRAIN: Duration = Duration::from_secs(2);

/// How often the processes are looked at while nothing is printed.
const TICK: Duration = Duration::from_millis(25);

/// The number of instances from which the live block is handed a frame at most once a tick
/// (MIS-0065): below it, every change of a small plan is a frame, as before.
const LARGE_PLAN: usize = 100;

/// A running attempt: the process of its current step.
pub(super) struct Handle {
    task: usize,
    next_step: usize,
    current: Option<Proc>,
    /// Asked to stop: no further step of a `&&` chain starts.
    stopped: bool,
    /// With the cache on, where the two logs of the task are kept as they are read.
    logs: Option<Arc<Logs>>,
    /// For a task an engine made: the logs of this attempt, to parse (MIS-0098).
    engine_logs: Option<Arc<Logs>>,
    /// A service with a `log` probe: the text its readers look for (MIS-0122).
    watch: Option<Arc<LogWatch>>,
    /// A service with probes: the thread that asks them. Dropped with the handle.
    prober: Option<Prober>,
    /// An interactive task after a Ctrl-C: the Ctrl-C reached it from the terminal already, so
    /// the termination request waits for this time, to let it clean up (MIS-0123).
    term_at: Option<Instant>,
}

struct Proc {
    child: Child,
    serial: u64,
    /// The exit; the process is reaped then.
    exited: Option<ExitStatus>,
    activity: Arc<Activity>,
    /// An interactive task's process: the terminal's group is not its own to signal.
    interactive: bool,
    /// The ticks of `activity` last seen, and since when they have not moved.
    seen: u64,
    quiet_since: Instant,
}

pub(super) struct Processes<'a> {
    tasks: &'a [Prepared],
    forced: &'a [(OsString, OsString)],
    origin: Instant,
    sender: Sender<Message>,
    receiver: Receiver<Message>,
    output: &'a Arc<Output>,
    /// The closed outputs of each process.
    eofs: HashMap<u64, u8>,
    next_serial: u64,
    /// Whether the last kill of each task reached a process that still ran.
    killed_running: Vec<bool>,
    kill_grace: Millis,
    last_stop: Vec<Option<Stop>>,
    last_end: Vec<Option<AttemptEnd>>,
    /// How each attempt of each task ended, in order: for the run's JSON (MIS-0041).
    ends: Vec<Vec<AttemptEnd>>,
    /// The JUnit reports of each task that has `reports` (MIS-0041).
    reports: Vec<Option<TaskReports>>,
    broker: Option<&'a Broker>,
    /// The slot of its class each task holds, from its admission until it finished.
    slots: Vec<Option<Slot>>,
    /// The tasks whose last admission failed on a slot file: said already, with its own code.
    slot_failed: Vec<bool>,
    /// `--observe`: the snapshots before and after each task.
    observer: Option<Observer>,
    /// The time spent in the observer's snapshots, left out of the scheduler's clock.
    paused: Duration,
    /// The steps of the workflows as checks (MIS-0052): where each instance is.
    tracker: Option<Tracker>,
    /// When the live block was last handed a frame (MIS-0065): a frame is made at most once a
    /// tick, so that a run of thousands of steps does not rebuild every instance at every event.
    last_panel: Option<Instant>,
    /// The local task cache (MIS-0055), when the run uses it or says why it does not.
    cache: Option<Cache<'a>>,
    /// The tasks an engine made, by position (MIS-0098): which they are.
    engines: Vec<bool>,
    /// The logs of the last attempt of each such task, or those a hit restored.
    engine_logs: Vec<Option<Arc<Logs>>>,
    /// When each task started, on the scheduler's clock, and the time a service took to be
    /// ready (MIS-0122).
    started_at: Vec<Millis>,
    ready_ms: Vec<Option<Millis>>,
    /// While an interactive task has the terminal (MIS-0123): the lines Codebase would print
    /// are kept here, and printed when it ends. `None` when the terminal is Codebase's.
    terminal: Mutex<Option<Vec<String>>>,
    /// Ctrl-C messages read while the terminal was being handed over, for the next `wait`.
    pending_interrupts: u32,
}

impl<'a> Processes<'a> {
    pub(super) fn new(
        tasks: &'a [Prepared],
        forced: &'a [(OsString, OsString)],
        channel: (Sender<Message>, Receiver<Message>),
        output: &'a Arc<Output>,
        kill_grace: Millis,
        broker: Option<&'a Broker>,
        observer: Option<Observer>,
    ) -> Self {
        Self {
            tasks,
            forced,
            origin: Instant::now(),
            sender: channel.0,
            receiver: channel.1,
            output,
            eofs: HashMap::new(),
            next_serial: 0,
            killed_running: vec![false; tasks.len()],
            kill_grace,
            last_stop: vec![None; tasks.len()],
            last_end: vec![None; tasks.len()],
            ends: vec![Vec::new(); tasks.len()],
            reports: tasks.iter().map(|_| None).collect(),
            broker,
            slots: tasks.iter().map(|_| None).collect(),
            slot_failed: vec![false; tasks.len()],
            observer,
            paused: Duration::ZERO,
            tracker: None,
            last_panel: None,
            cache: None,
            engines: vec![false; tasks.len()],
            engine_logs: vec![None; tasks.len()],
            started_at: vec![0; tasks.len()],
            ready_ms: vec![None; tasks.len()],
            terminal: Mutex::new(None),
            pending_interrupts: 0,
        }
    }

    /// The time each service took from its start to be ready, one entry per task of the plan.
    pub(super) fn take_ready_ms(&mut self) -> Vec<Option<Millis>> {
        std::mem::take(&mut self.ready_ms)
    }

    /// Which tasks (by position) an engine made: their logs are kept for the parser.
    pub(super) fn set_engines(&mut self, engines: Vec<bool>) {
        self.engines = engines;
    }

    /// The logs of each task an engine made: `None` for any other task and for one that did not
    /// run, `Some(None)` when a log went over the bound.
    pub(super) fn take_engine_logs(&mut self) -> super::engine::Logs {
        std::mem::take(&mut self.engine_logs)
            .into_iter()
            .map(|logs| logs.map(|logs| logs.take()))
            .collect()
    }

    /// The run uses the local task cache (or says why it does not, for the JSON).
    pub(super) fn set_cache(&mut self, cache: Cache<'a>) {
        self.cache = Some(cache);
    }

    /// What the cache did for each task, when the run had it on or asked for it, and the lines
    /// the end of the cache has to say (the store lock is let go here).
    pub(super) fn take_cache(
        &mut self,
    ) -> Option<(
        Vec<Option<codebase_run::document::CacheResult>>,
        Vec<String>,
    )> {
        self.cache.take().map(Cache::finish)
    }

    /// Reports the steps of a workflow run: the transition lines, or the live block.
    pub(super) fn set_tracker(&mut self, tracker: Tracker) {
        self.tracker = Some(tracker);
        self.draw(true);
    }

    /// The tracker, once every task has ended.
    pub(super) fn take_tracker(&mut self) -> Option<Tracker> {
        self.tracker.take()
    }

    /// Hands the live block its latest frame, when there is one and it changed: at most once a
    /// tick, unless `force`. A change left for the next tick is drawn by `wait`, which the
    /// scheduler calls at least that often, and by `finish`.
    fn draw(&mut self, force: bool) {
        if !self.output.is_live() {
            return;
        }
        let Some(tracker) = self.tracker.as_mut() else {
            return;
        };
        // A small plan gets every change; a large one at most one a tick.
        if !force
            && tracker.len() > LARGE_PLAN
            && self.last_panel.is_some_and(|at| at.elapsed() < TICK)
        {
            return;
        }
        if tracker.take_changed() {
            self.output.set_panel(Panel {
                instances: tracker.instances(),
                now_ms: tracker.now(),
                at: Instant::now(),
            });
            self.last_panel = Some(Instant::now());
        }
    }

    /// The time of the scheduler: since the start, without the time of the snapshots.
    fn clock(&self) -> Duration {
        self.origin.elapsed().saturating_sub(self.paused)
    }

    /// Runs `step` of the observer, if there is one, out of the scheduler's clock, and says the
    /// line it returns.
    fn observe(&mut self, step: impl FnOnce(&mut Observer) -> Option<String>) {
        let Some(observer) = self.observer.as_mut() else {
            return;
        };
        let started = Instant::now();
        let line = step(observer);
        self.paused = self.paused.saturating_add(started.elapsed());
        if let Some(line) = line {
            self.say(line);
        }
    }

    /// The observer, once every task has ended.
    pub(super) fn take_observer(&mut self) -> Option<Observer> {
        self.observer.take()
    }

    /// One of Codebase's own lines, on standard error, queued after what is queued already.
    pub(super) fn say_line(&self, text: String) {
        self.say(text);
    }

    /// How each attempt of each task ended, in order, one list per task of the plan.
    pub(super) fn take_ends(&mut self) -> Vec<Vec<AttemptEnd>> {
        std::mem::take(&mut self.ends)
    }

    /// The reports to read after each attempt, one entry per task of the plan.
    pub(super) fn set_reports(&mut self, reports: Vec<Option<TaskReports>>) {
        self.reports = reports;
    }

    /// The reports and tests of each task, one entry per task of the plan.
    pub(super) fn take_tests(&mut self) -> Vec<Option<Tests>> {
        std::mem::take(&mut self.reports)
            .iter()
            .map(|reports| reports.as_ref().map(TaskReports::tests))
            .collect()
    }

    fn id(&self, task: usize) -> &str {
        self.tasks.get(task).map_or("?", |t| t.id.as_str())
    }

    /// Queues `text` to be printed last, then waits until everything is written, or until a
    /// Ctrl-C, SIGTERM or SIGHUP gives up waiting (an output nobody reads); true when written.
    pub(super) fn finish(&mut self, stream: Stream, text: String) -> bool {
        // The live block of steps, if there is one, is taken off the screen first, after its
        // last change.
        self.draw(true);
        self.output.end_panel();
        self.output.always(stream, text);
        let sender = self.sender.clone();
        self.output.flush(Box::new(move || {
            sender.send(Message::Flushed).ok();
        }));
        loop {
            match self.receiver.recv() {
                Ok(Message::Flushed) | Err(_) => return true,
                Ok(Message::Interrupt) => return false,
                Ok(Message::Eof { .. }) => {}
            }
        }
    }

    /// Counts a closed output or a Ctrl-C.
    fn take(&mut self, message: Message, interrupts: &mut u32) {
        match message {
            Message::Eof { serial } => {
                let count = self.eofs.entry(serial).or_insert(0);
                *count = count.saturating_add(1);
            }
            Message::Interrupt => *interrupts = interrupts.saturating_add(1),
            Message::Flushed => {}
        }
    }

    /// One of Codebase's own lines, on standard error; kept until the end of an interactive
    /// task that has the terminal.
    fn say(&self, text: String) {
        let mut held = self.terminal.lock().unwrap_or_else(PoisonError::into_inner);
        match held.as_mut() {
            Some(lines) => lines.push(text),
            None => self.output.own(Stream::Err, text),
        }
    }

    /// Hands the terminal to the interactive `task`: what other tasks printed is written first
    /// (the block of steps is taken off the screen for good), then the one line Codebase says
    /// before it, and the line is written before this returns.
    fn give_terminal(&mut self, task: usize) {
        self.draw(true);
        self.output.end_panel();
        self.output.own(
            Stream::Err,
            format!(
                "codebase: {}: interactive, the terminal is yours\n",
                self.id(task)
            ),
        );
        let sender = self.sender.clone();
        self.output.flush(Box::new(move || {
            sender.send(Message::Flushed).ok();
        }));
        let mut interrupts = 0;
        loop {
            match self.receiver.recv() {
                Ok(Message::Flushed) | Err(_) => break,
                Ok(message) => {
                    self.take(message, &mut interrupts);
                    // A Ctrl-C while waiting for an output nobody reads: stop waiting.
                    if interrupts > 0 {
                        break;
                    }
                }
            }
        }
        self.pending_interrupts = self.pending_interrupts.saturating_add(interrupts);
    }

    /// The interactive task is the only one that ran: Codebase's lines kept meanwhile are
    /// printed now, in order.
    fn take_back_terminal(&self) {
        let lines = self
            .terminal
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        for line in lines.into_iter().flatten() {
            self.output.own(Stream::Err, line);
        }
    }

    fn is_interactive(&self, task: usize) -> bool {
        self.tasks.get(task).is_some_and(|t| t.interactive)
    }

    /// Starts the next step of `handle`'s task.
    fn spawn_next(&mut self, handle: &mut Handle) -> Result<(), String> {
        // A copy of the reference: `task` does not keep `self` borrowed.
        let tasks = self.tasks;
        let task = tasks.get(handle.task).ok_or("no such task")?;
        let step = task.steps.get(handle.next_step).ok_or("no step left")?;
        let interactive = task.interactive;
        let first = handle.next_step == 0;
        handle.next_step = handle.next_step.saturating_add(1);
        let mut command = Command::new(&step.program);
        command
            .args(&step.args)
            .current_dir(&task.cwd)
            .env_clear()
            .envs(task.env.iter().map(|(k, v)| (k, v)))
            .envs(step.env.iter().map(|(k, v)| (k, v)))
            .envs(
                self.forced
                    .iter()
                    .filter(|_| task.strict)
                    .map(|(k, v)| (k, v)),
            );
        if interactive {
            // The terminal's own streams, and the terminal's foreground group: no process
            // group of its own, so that a Ctrl-C reaches the task directly (DEC-0080).
            command
                .stdin(Stdio::inherit())
                .stdout(Stdio::inherit())
                .stderr(Stdio::inherit());
        } else {
            command
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                // Its own group: a signal reaches the task and its children, not Codebase.
                command.process_group(0);
            }
        }
        raw_argument(&mut command, step);
        if interactive && first {
            self.give_terminal(handle.task);
        }
        let mut child = command.spawn().map_err(|error| {
            format!(
                "`{}` could not be started: {error}",
                escape_control(&step.program.to_string_lossy())
            )
        })?;
        if interactive && first {
            *self.terminal.lock().unwrap_or_else(PoisonError::into_inner) = Some(Vec::new());
        }
        self.next_serial = self.next_serial.saturating_add(1);
        let serial = self.next_serial;
        let prefix = task.id.clone();
        // An interactive task has no pipe: nothing to read, nothing to wait for.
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
        let activity = Arc::new(Activity::default());
        for (stream, pipe) in [Stream::Out, Stream::Err].into_iter().zip(readers) {
            let Some(pipe) = pipe else {
                self.sender.send(Message::Eof { serial }).ok();
                continue;
            };
            let sender = self.sender.clone();
            let prefix = prefix.clone();
            let output = Arc::clone(self.output);
            let activity = Arc::clone(&activity);
            let watch = handle.watch.clone();
            let capture: Vec<Arc<Logs>> = handle
                .logs
                .iter()
                .chain(handle.engine_logs.iter())
                .cloned()
                .collect();
            let started = std::thread::Builder::new()
                .name(format!("output-{serial}"))
                .spawn(move || {
                    read_lines(
                        pipe,
                        &prefix,
                        &Reader {
                            output: &output,
                            stream,
                            activity: &activity,
                            capture: &capture,
                            watch: watch.as_deref(),
                        },
                    );
                    sender.send(Message::Eof { serial }).ok();
                });
            if started.is_err() {
                self.sender.send(Message::Eof { serial }).ok();
            }
        }
        handle.current = Some(Proc {
            child,
            serial,
            exited: None,
            activity,
            interactive,
            seen: 0,
            quiet_since: Instant::now(),
        });
        Ok(())
    }

    fn is_service(&self, task: usize) -> bool {
        self.tasks.get(task).is_some_and(|t| t.service.is_some())
    }

    /// The time a service has to be ready, as the contract writes it.
    fn service_timeout(&self, task: usize) -> String {
        self.tasks
            .get(task)
            .and_then(|t| t.service.as_ref())
            .map_or_else(String::new, |service| service.timeout_text.clone())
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
        self.say(rendered(&diagnostic));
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

/// The length of the first part of `bytes` to print: at most [`LINE_LIMIT`], cut before a
/// UTF-8 continuation byte (a character is not split), unless the text is not UTF-8 there.
fn part_length(bytes: &[u8]) -> usize {
    if bytes.len() <= LINE_LIMIT {
        return bytes.len();
    }
    let mut cut = LINE_LIMIT;
    // A character has at most 3 continuation bytes.
    while cut > LINE_LIMIT - 3 && bytes.get(cut).is_some_and(|b| b & 0xC0 == 0x80) {
        cut -= 1;
    }
    if bytes.get(cut).is_some_and(|b| b & 0xC0 == 0x80) {
        LINE_LIMIT
    } else {
        cut
    }
}

/// The text printed for a line of a task: its prefix, the line with its control characters
/// escaped, an end of line; exactly as long as it is (a queued line holds no spare buffer).
fn printed(prefix: &str, bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut line = if text.is_empty() {
        // No line ends with a blank.
        format!("{prefix} |\n")
    } else {
        format!("{prefix} | {}\n", escape_output(&text))
    };
    line.shrink_to_fit();
    line
}

/// Where the lines of one output of a process go.
struct Reader<'a> {
    output: &'a Output,
    stream: Stream,
    activity: &'a Activity,
    /// With the cache on: where the raw bytes read are also kept (MIS-0055).
    capture: &'a [Arc<Logs>],
    /// A service's `log` probe: tested on each whole line, before the line is escaped.
    watch: Option<&'a LogWatch>,
}

impl Reader<'_> {
    fn whole(&self, line: &[u8]) {
        if let Some(watch) = self.watch {
            watch.line(line);
        }
    }

    fn line(&self, prefix: &str, bytes: &[u8]) {
        self.output
            .line(self.stream, printed(prefix, bytes), self.activity);
    }
}

/// Hands every part of `line` (no end of line) to the queue.
fn hand(prefix: &str, line: &[u8], reader: &Reader<'_>) {
    let mut rest = line;
    loop {
        let length = part_length(rest);
        let (part, tail) = rest.split_at_checked(length).unwrap_or((rest, &[]));
        reader.line(prefix, part);
        if tail.is_empty() {
            return;
        }
        rest = tail;
    }
}

/// Reads `pipe` and hands its lines to the queue, which blocks while it is full. A CR before
/// the end of a line is dropped; a last line without an end of line is handed as a line.
fn read_lines(mut pipe: Box<dyn Read + Send>, prefix: &str, reader: &Reader<'_>) {
    let mut pending: Vec<u8> = Vec::new();
    let mut buffer = [0_u8; 8192];
    loop {
        let read = match pipe.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => read,
        };
        reader.activity.ticks.fetch_add(1, Ordering::Relaxed);
        for logs in reader.capture {
            logs.push(reader.stream, buffer.get(..read).unwrap_or_default());
        }
        pending.extend(buffer.iter().take(read));
        let mut start = 0;
        while let Some(end) = pending
            .get(start..)
            .and_then(|rest| rest.iter().position(|b| *b == b'\n'))
        {
            let line = pending.get(start..start + end).unwrap_or_default();
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            reader.whole(line);
            hand(prefix, line, reader);
            start += end + 1;
        }
        // What is left has no end of line: full parts go now, the rest waits for more. A part
        // goes once a byte past it is known, to see whether a character continues there, and
        // not when all that is past it is a CR, which may end the line.
        while pending.len().saturating_sub(start) > LINE_LIMIT {
            let rest = pending.get(start..).unwrap_or_default();
            let length = part_length(rest);
            if rest.get(length..) == Some(b"\r".as_slice()) {
                break;
            }
            reader.whole(rest.get(..length).unwrap_or_default());
            reader.line(prefix, rest.get(..length).unwrap_or_default());
            start += length;
        }
        pending.drain(..start);
    }
    if !pending.is_empty() {
        reader.whole(&pending);
        hand(prefix, &pending, reader);
    }
}

/// Prints the recorded `bytes` of one log of a task that was restored, as the lines of the run
/// that stored them were printed: the same reader, the same prefix, the same escaping and cuts.
fn replay(output: &Output, stream: Stream, prefix: &str, bytes: Vec<u8>) {
    let activity = Activity::default();
    read_lines(
        Box::new(std::io::Cursor::new(bytes)),
        prefix,
        &Reader {
            output,
            stream,
            activity: &activity,
            capture: &[],
            watch: None,
        },
    );
}

/// The exit of a process that has exited, reaped; `None` while it runs. On Unix, the rest of its
/// group is killed first, while its id still holds the group, when `own_group`: an interactive
/// task is in the group of the terminal, which is not Codebase's to kill.
#[cfg(unix)]
fn exited(child: &mut Child, own_group: bool) -> Option<ExitStatus> {
    use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
    let pid = Pid::from_child(child);
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    match waitid(WaitId::Pid(pid), options) {
        Ok(Some(_)) => {
            // A child that outlives its task would hold its output and run on unseen.
            if own_group {
                kill_process_group(pid, Signal::KILL).ok();
            }
            child.wait().ok()
        }
        Ok(None) => None,
        Err(_) => child.try_wait().ok().flatten(),
    }
}

#[cfg(not(unix))]
fn exited(child: &mut Child, _own_group: bool) -> Option<ExitStatus> {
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
/// An interactive task has no group of its own: the signal goes to its process only, and never
/// to the group of the terminal, which is Codebase's too. A Ctrl-C has reached it from the
/// terminal already, so the request is a `SIGTERM`, not a second `SIGINT`.
#[cfg(unix)]
fn signal_group(proc: &Proc, stop: Option<Stop>) {
    use rustix::process::{Pid, Signal, kill_process, kill_process_group};
    if proc.exited.is_some() {
        return;
    }
    if proc.interactive {
        let signal = if stop.is_some() {
            Signal::TERM
        } else {
            Signal::KILL
        };
        kill_process(Pid::from_child(&proc.child), signal).ok();
        return;
    }
    let signal = match stop {
        Some(Stop::Interrupt) => Signal::INT,
        Some(Stop::Timeout | Stop::FailFast | Stop::Done) => Signal::TERM,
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

/// The time now in seconds since the Unix epoch, for the holder files (0 before it).
fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Processes<'_> {
    /// Looks at the process of `handle`'s task: its exit once it and its output are done.
    fn poll_task(&mut self, handle: &mut Handle) -> Option<Exit> {
        if handle.term_at.is_some_and(|at| at <= Instant::now()) {
            handle.term_at = None;
            if let Some(proc) = &handle.current {
                signal_group(proc, Some(Stop::Interrupt));
            }
        }
        loop {
            let proc = handle.current.as_mut()?;
            if proc.exited.is_none() {
                let status = exited(&mut proc.child, !proc.interactive)?;
                proc.exited = Some(status);
                proc.seen = proc.activity.ticks.load(Ordering::Relaxed);
                proc.quiet_since = Instant::now();
            }
            let status = proc.exited?;
            let closed = self.eofs.get(&proc.serial).copied().unwrap_or(0) >= 2;
            if !closed {
                // A task that ended on its own waits for its readers while they progress or
                // wait for room; one asked to stop waits DRAIN after its exit at most.
                let ticks = proc.activity.ticks.load(Ordering::Relaxed);
                let waiting = proc.activity.waiting.load(Ordering::Relaxed) > 0;
                if !handle.stopped && (waiting || ticks != proc.seen) {
                    proc.seen = ticks;
                    proc.quiet_since = Instant::now();
                    return None;
                }
                if proc.quiet_since.elapsed() < DRAIN {
                    return None;
                }
                proc.activity.abandoned.store(true, Ordering::Relaxed);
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

    /// The slot of its class a task takes before an attempt (`docs/resources.md`); every
    /// attempt of a task with no class is granted.
    fn admit_slot(&mut self, task: usize, _attempt: u32) -> Admission {
        let (Some(broker), Some(class)) = (
            self.broker,
            self.tasks.get(task).and_then(|t| t.class.as_ref()),
        ) else {
            return Admission::Granted;
        };
        // Kept from an earlier attempt: a retry does not let another process in.
        if self.slots.get(task).is_some_and(Option::is_some) {
            return Admission::Granted;
        }
        let holder = Holder {
            pid: std::process::id(),
            worktree: broker.worktree.clone(),
            task: self.id(task).to_owned(),
            started: unix_seconds(),
        };
        let max = broker.config.max_concurrent(class);
        match try_take(&broker.home, class, max, &holder) {
            Ok(Taken::Held(slot)) => {
                if let Some(held) = self.slots.get_mut(task) {
                    *held = Some(slot);
                }
                Admission::Granted
            }
            Ok(Taken::Busy(holder)) => Admission::Waiting {
                class: class.to_string(),
                holder: holder.map_or_else(
                    || "held by another process".to_owned(),
                    |h| h.describe(unix_seconds()),
                ),
            },
            Err(error) => {
                let diagnostic = Diagnostic::new(
                    error.code,
                    format!("`{}`: {}", self.id(task), error.what),
                    error.why,
                    error.fix.clone(),
                    error.file.clone(),
                    error.key.clone(),
                    None,
                );
                self.say(rendered(&diagnostic));
                if let Some(failed) = self.slot_failed.get_mut(task) {
                    *failed = true;
                }
                Admission::Refused(format!("no slot of the class `{class}` could be taken"))
            }
        }
    }
}

impl Executor for Processes<'_> {
    type Handle = Handle;

    fn now(&mut self) -> Millis {
        millis(self.clock())
    }

    fn admit(&mut self, task: usize, attempt: u32) -> Admission {
        let admission = self.admit_slot(task, attempt);
        if admission == Admission::Granted {
            // The first admission granted is immediately before the task's first process.
            self.observe(|observer| observer.before(task));
        }
        admission
    }

    fn waiting(&mut self, task: usize, class: &str, holder: &str, _waited: Millis) {
        self.say(format!(
            "codebase: {}: waiting for slot {class} ({holder})\n",
            self.id(task)
        ));
    }

    fn restore(&mut self, task: usize) -> bool {
        // Before the files are written: a report restored is newer than this.
        let before = SystemTime::now();
        let restored = match self.cache.as_mut().map(|cache| cache.restore(task)) {
            Some(Restore::Hit {
                stdout,
                stderr,
                lines,
            }) => {
                for line in lines {
                    self.say(line);
                }
                Some((stdout, stderr))
            }
            Some(Restore::No(lines)) => {
                for line in lines {
                    self.say(line);
                }
                None
            }
            None => None,
        };
        let Some((stdout, stderr)) = restored else {
            return false;
        };
        let prefix = self.id(task).to_owned();
        if self.engines.get(task).copied().unwrap_or(false)
            && let Some(slot) = self.engine_logs.get_mut(task)
        {
            *slot = Some(Arc::new(Logs::of(stdout.clone(), stderr.clone())));
        }
        replay(self.output, Stream::Out, &prefix, stdout);
        replay(self.output, Stream::Err, &prefix, stderr);
        // Its reports are read from the files that were restored, as after an attempt.
        if let Some(Some(reports)) = self.reports.get_mut(task) {
            reports.start(1, before);
            for line in reports.end(1) {
                self.output.own(Stream::Err, line);
            }
        }
        true
    }

    fn start(&mut self, task: usize, attempt: u32) -> Result<Handle, String> {
        let mut handle = Handle {
            task,
            next_step: 0,
            current: None,
            stopped: false,
            logs: self.cache.as_mut().and_then(|cache| cache.logs_for(task)),
            engine_logs: None,
            watch: None,
            prober: None,
            term_at: None,
        };
        let service = self.tasks.get(task).and_then(|t| t.service.as_ref());
        let probes = service.map(|service| service.spec.clone());
        if let Some(text) = probes.as_ref().and_then(|spec| spec.log.as_deref()) {
            handle.watch = Some(Arc::new(LogWatch::new(text)));
        }
        if self.engines.get(task).copied().unwrap_or(false) {
            let logs = Arc::new(Logs::default());
            if let Some(slot) = self.engine_logs.get_mut(task) {
                *slot = Some(Arc::clone(&logs));
            }
            handle.engine_logs = Some(logs);
        }
        // Before its first process: a report it writes at once is this attempt's.
        let now = SystemTime::now();
        self.spawn_next(&mut handle)?;
        if let Some(Some(reports)) = self.reports.get_mut(task) {
            reports.start(attempt, now);
        }
        if let Some(spec) = probes
            && spec != Spec::default()
        {
            handle.prober = Some(Prober::start(&spec, handle.watch.clone()));
        }
        Ok(handle)
    }

    fn ready(&mut self, handle: &mut Handle) -> ReadyAnswer {
        match &handle.prober {
            Some(prober) if !prober.ready() => ReadyAnswer::Pending,
            _ => ReadyAnswer::Ready,
        }
    }

    fn poll(&mut self, handle: &mut Handle) -> Option<Exit> {
        let exit = self.poll_task(handle);
        // The task has ended, with its last process: the terminal is Codebase's again.
        if exit.is_some() && self.is_interactive(handle.task) {
            self.take_back_terminal();
        }
        exit
    }

    fn terminate(&mut self, handle: &mut Handle, why: Stop) {
        handle.stopped = true;
        if why == Stop::Interrupt && self.is_interactive(handle.task) {
            // The terminal sent the task its Ctrl-C itself: a second signal now would cut its
            // cleanup short. The request comes after the grace, for an interrupt that did not
            // come from the terminal (a `kill` of Codebase alone); a second Ctrl-C kills.
            handle.term_at = Some(Instant::now() + Duration::from_millis(self.kill_grace));
            return;
        }
        if let Some(proc) = &handle.current {
            signal_group(proc, Some(why));
        }
    }

    fn kill(&mut self, handle: &mut Handle) {
        handle.stopped = true;
        let running = handle
            .current
            .as_ref()
            .is_some_and(|proc| proc.exited.is_none());
        if let Some(flag) = self.killed_running.get_mut(handle.task) {
            *flag = running;
        }
        if let Some(proc) = &handle.current {
            signal_group(proc, None);
        }
    }

    fn wait(&mut self, until: Option<Millis>) -> Wake {
        let now = self.clock();
        let mut limit = now + TICK;
        if let Some(until) = until {
            limit = limit.min(Duration::from_millis(until));
        }
        let mut interrupts = std::mem::take(&mut self.pending_interrupts);
        if let Ok(message) = self.receiver.recv_timeout(limit.saturating_sub(now)) {
            self.take(message, &mut interrupts);
            // Control messages only: the lines of the tasks go to the writers, not here.
            for _ in 0..1024 {
                let Ok(message) = self.receiver.try_recv() else {
                    break;
                };
                self.take(message, &mut interrupts);
            }
        }
        self.draw(false);
        Wake {
            now: millis(self.clock()),
            interrupts,
        }
    }

    fn event(&mut self, event: &Event) {
        if let Some(tracker) = self.tracker.as_mut() {
            let lines = tracker.event(event);
            for line in lines {
                self.say(line);
            }
            self.draw(false);
        }
        let line = match event {
            Event::Started { task, at, .. } => {
                if let Some(started) = self.started_at.get_mut(*task) {
                    *started = *at;
                }
                None
            }
            Event::StepFinished { .. } => None,
            Event::Finished { task, state, .. } => {
                // Its processes are reaped: the next task may take its slot.
                if let Some(slot) = self.slots.get_mut(*task) {
                    *slot = None;
                }
                // A miss that succeeded is stored; the time that takes is not the tasks'.
                if self.cache.is_some() {
                    let attempts = self.ends.get(*task).map_or(0, Vec::len);
                    let started = Instant::now();
                    let lines = self
                        .cache
                        .as_mut()
                        .map(|cache| cache.finished(*task, *state, attempts))
                        .unwrap_or_default();
                    self.paused = self.paused.saturating_add(started.elapsed());
                    for line in lines {
                        self.say(line);
                    }
                }
                // Its last attempt has ended: the snapshot after it.
                let task = *task;
                self.observe(|observer| observer.after(task));
                None
            }
            Event::Ended {
                task, attempt, end, ..
            } => {
                if let Some(Some(reports)) = self.reports.get_mut(*task) {
                    for line in reports.end(*attempt) {
                        self.output.own(Stream::Err, line);
                    }
                }
                if let Some(last) = self.last_end.get_mut(*task) {
                    *last = Some(end.clone());
                }
                if let Some(ends) = self.ends.get_mut(*task) {
                    ends.push(end.clone());
                }
                match end {
                    AttemptEnd::Failed(text) => {
                        if self.is_service(*task) {
                            let diagnostic = Diagnostic::new(
                                codes::SERVICE_ENDED,
                                format!("`{}` ended by itself ({text})", self.id(*task)),
                                "a persistent task is a service that runs until the run stops it, so one that ends has failed, whatever its exit code",
                                "read what the service printed above; if the task is meant to end, remove `persistent = true`",
                                "codebase.toml",
                                "persistent",
                                None,
                            );
                            self.say(rendered(&diagnostic));
                        }
                        Some(format!("{}: failed: {text}", self.id(*task)))
                    }
                    AttemptEnd::NotStarted(why) => {
                        let slot_failed =
                            self.slot_failed.get_mut(*task).is_some_and(std::mem::take);
                        if !slot_failed {
                            self.not_started(*task, why);
                        }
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
                    Stop::Timeout if self.is_service(*task) => {
                        let text = self.service_timeout(*task);
                        let diagnostic = Diagnostic::new(
                            codes::NOT_READY,
                            format!("`{id}` was not ready after {text}"),
                            "the tasks that need a service start when its `ready_when` holds, and it did not hold in time",
                            "check what the service prints above, that it listens where `ready_when` says, or give `ready_when.timeout` more time",
                            "codebase.toml",
                            "ready_when",
                            None,
                        );
                        self.say(rendered(&diagnostic));
                        Some(format!("{id}: not ready after {text}"))
                    }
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
                    Stop::Done => Some(format!("{id}: stopped (nothing needs it any more)")),
                }
            }
            // A process that already exited, whose output was still open, is not said to be
            // killed.
            Event::Kill { task, .. }
                if !self.killed_running.get(*task).copied().unwrap_or(true) =>
            {
                None
            }
            Event::Kill { task, .. } => {
                let id = self.id(*task);
                match self.last_stop.get(*task).copied().flatten() {
                    Some(Stop::Interrupt) | None => Some(format!("{id}: killing")),
                    Some(Stop::Timeout | Stop::FailFast | Stop::Done) => Some(format!(
                        "{id}: still running {} after the termination request: killing",
                        grace_text(self.kill_grace)
                    )),
                }
            }
            Event::Ready { task, at } => {
                let took = at.saturating_sub(self.started_at.get(*task).copied().unwrap_or(0));
                if let Some(slot) = self.ready_ms.get_mut(*task) {
                    *slot = Some(took);
                }
                let what = self
                    .tasks
                    .get(*task)
                    .and_then(|t| t.service.as_ref())
                    .map(|service| super::probe::describe(&service.spec))
                    .filter(|what| !what.is_empty())
                    .unwrap_or_else(|| "started".to_owned());
                Some(format!(
                    "{}: ready ({what}) after {}",
                    self.id(*task),
                    duration_text(took)
                ))
            }
            Event::Interrupt { count, .. } => Some(if *count == 1 {
                "interrupted: stopping the running tasks; Ctrl-C again kills them".to_owned()
            } else {
                "interrupted again: killing the running tasks".to_owned()
            }),
        };
        if let Some(line) = line {
            self.say(format!("codebase: {line}\n"));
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
