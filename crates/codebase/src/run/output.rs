//! The output of `codebase run`: ONE writer thread and ONE ordered queue for everything that
//! is printed (the lines of the tasks, to standard output or error, Codebase's own lines, the
//! summary). Each item is a whole line, written with one `write_all`, and only this thread
//! writes: two lines never mix, also when both streams go to one pipe, and the summary, queued
//! last, is written after every line queued before it. When one stream blocks, the writer
//! blocks, and everything waits behind it; the scheduler never writes, so timeouts and Ctrl-C
//! go on.
//!
//! In live mode (MIS-0052) the same thread also draws the block of step lines under the output
//! and keeps it the last thing on the screen: before it writes a line it erases the block (the
//! ANSI sequences for cursor up and erase line, nothing else), and it draws it again once the
//! lines are written, at most 10 times a second and once after the last change. The scheduler
//! only hands it the latest frame.
//!
//! The lines of the tasks wait for room: past [`CAPACITY`] their reader threads block, and the
//! tasks block on their pipes. Codebase's own lines never wait: past [`OWN_CAPACITY`] they are
//! dropped and counted, and one line says how many once there is room again or at the end. A
//! write that fails (a closed pipe) is ignored.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use codebase_report::steps::{Instance, Status, frame_rows};

/// The bytes of task lines the queue holds at most, each line counted with [`OVERHEAD`].
pub(super) const CAPACITY: usize = 1024 * 1024;

/// The bytes of Codebase's own lines the queue holds at most.
pub(super) const OWN_CAPACITY: usize = 1024 * 1024;

/// What a queued line costs besides its text: the many short lines of a task count too.
const OVERHEAD: usize = 64;

/// How often a reader waiting for room looks whether its task was given up.
const RECHECK: Duration = Duration::from_millis(100);

/// The shortest time between two draws of the block: at most 10 a second.
const REDRAW: Duration = Duration::from_millis(100);

/// How often the block is drawn again while something is in progress, for its durations.
const REFRESH: Duration = Duration::from_secs(1);

/// Cursor up, then erase the line: how a line of the block is taken off the screen.
const ERASE: &str = "\u{1b}[1A\u{1b}[2K";

/// How the live block is drawn.
#[derive(Clone, Copy)]
pub(super) struct LiveStyle {
    /// The columns of the terminal: each line is cut to one less.
    pub(super) width: usize,
    /// The rows of the terminal: the block has at most one less (MIS-0062).
    pub(super) rows: usize,
    pub(super) colour: bool,
}

/// A frame of the block: the instances, and the time of the run it was made at.
pub(super) struct Panel {
    pub(super) instances: Vec<Instance>,
    pub(super) now_ms: u64,
    pub(super) at: Instant,
}

/// The stream a line goes to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stream {
    Out,
    Err,
}

/// Which budget a line counts in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Task,
    Own,
    /// The summary and the drop notice: never dropped, never waits.
    Always,
}

type Done = Box<dyn FnOnce() + Send>;

enum Item {
    Text {
        stream: Stream,
        kind: Kind,
        text: String,
    },
    /// Called once everything queued before it is written (or failed to be).
    Flush(Done),
    /// The block is taken off the screen for good (live mode); no frame is drawn after it.
    EndPanel,
}

#[derive(Default)]
struct State {
    items: VecDeque<Item>,
    task_bytes: usize,
    own_bytes: usize,
    dropped: u64,
    /// The latest frame of the block, not drawn yet.
    panel: Option<Panel>,
}

/// What the reader threads of one process tell the executor about their progress.
#[derive(Default)]
pub(super) struct Activity {
    /// Readers waiting for room in the queue.
    pub(super) waiting: AtomicU32,
    /// Bumped whenever bytes are read or a wait for room ends.
    pub(super) ticks: AtomicU64,
    /// The task ended without the rest of its output: what is left is read and dropped.
    pub(super) abandoned: AtomicBool,
}

/// The queue and its writer.
#[derive(Default)]
pub(super) struct Output {
    live: Option<LiveStyle>,
    state: Mutex<State>,
    ready: Condvar,
    room: Condvar,
}

fn cost(text: &str) -> usize {
    text.len().saturating_add(OVERHEAD)
}

fn notice(dropped: u64) -> String {
    format!("codebase: {dropped} lines dropped because the output was not read\n")
}

impl Output {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts the writer thread.
    ///
    /// # Errors
    ///
    /// The thread cannot be started.
    pub(super) fn start(live: Option<LiveStyle>) -> std::io::Result<Arc<Self>> {
        let output = Arc::new(Self {
            live,
            ..Self::default()
        });
        let writer = Arc::clone(&output);
        std::thread::Builder::new()
            .name("output".to_owned())
            .spawn(move || match writer.live {
                Some(style) => writer.write_live(style),
                None => writer.write(),
            })?;
        Ok(output)
    }

    /// Whether the block of steps is drawn.
    pub(super) fn is_live(&self) -> bool {
        self.live.is_some()
    }

    /// Hands the writer the latest frame of the block (live mode only; otherwise nothing).
    pub(super) fn set_panel(&self, panel: Panel) {
        if self.live.is_some() {
            self.lock().panel = Some(panel);
            self.ready.notify_one();
        }
    }

    /// Takes the block off the screen, after the lines queued so far, and draws no more.
    pub(super) fn end_panel(&self) {
        if self.live.is_some() {
            // The frame handed last stays: the writer draws it once before it ends the block.
            let mut state = self.lock();
            state.items.push_back(Item::EndPanel);
            self.ready.notify_one();
        }
    }

    fn push(state: &mut State, stream: Stream, kind: Kind, text: String) {
        let cost = cost(&text);
        match kind {
            Kind::Task => state.task_bytes = state.task_bytes.saturating_add(cost),
            Kind::Own => state.own_bytes = state.own_bytes.saturating_add(cost),
            Kind::Always => {}
        }
        state.items.push_back(Item::Text { stream, kind, text });
    }

    /// The notice of the lines dropped, if any, before what comes next.
    fn say_dropped(state: &mut State) {
        if state.dropped > 0 {
            let text = notice(state.dropped);
            state.dropped = 0;
            Self::push(state, Stream::Err, Kind::Always, text);
        }
    }

    /// A line of a task: waits while the task lines fill the queue, unless the task was given
    /// up, in which case the line is dropped.
    pub(super) fn line(&self, stream: Stream, text: String, activity: &Activity) {
        let mut state = self.lock();
        let cost = cost(&text);
        while state.task_bytes > 0 && state.task_bytes.saturating_add(cost) > CAPACITY {
            if activity.abandoned.load(Ordering::Relaxed) {
                return;
            }
            activity.waiting.fetch_add(1, Ordering::Relaxed);
            state = self
                .room
                .wait_timeout(state, RECHECK)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
            activity.waiting.fetch_sub(1, Ordering::Relaxed);
            activity.ticks.fetch_add(1, Ordering::Relaxed);
        }
        if activity.abandoned.load(Ordering::Relaxed) {
            return;
        }
        Self::push(&mut state, stream, Kind::Task, text);
        self.ready.notify_one();
    }

    /// One of Codebase's own lines: never waits; dropped and counted past [`OWN_CAPACITY`].
    pub(super) fn own(&self, stream: Stream, text: String) {
        let mut state = self.lock();
        if state.own_bytes.saturating_add(cost(&text)) > OWN_CAPACITY {
            state.dropped = state.dropped.saturating_add(1);
            return;
        }
        Self::say_dropped(&mut state);
        Self::push(&mut state, stream, Kind::Own, text);
        self.ready.notify_one();
    }

    /// Text that is always printed (the summary): never waits, never dropped.
    pub(super) fn always(&self, stream: Stream, text: String) {
        let mut state = self.lock();
        Self::say_dropped(&mut state);
        Self::push(&mut state, stream, Kind::Always, text);
        self.ready.notify_one();
    }

    /// Calls `done` once everything queued so far is written.
    pub(super) fn flush(&self, done: Done) {
        let mut state = self.lock();
        Self::say_dropped(&mut state);
        state.items.push_back(Item::Flush(done));
        self.ready.notify_one();
    }

    fn take(&self) -> Item {
        let mut state = self.lock();
        loop {
            if let Some(item) = state.items.pop_front() {
                if let Item::Text { kind, text, .. } = &item {
                    let cost = cost(text);
                    match kind {
                        Kind::Task => state.task_bytes = state.task_bytes.saturating_sub(cost),
                        Kind::Own => state.own_bytes = state.own_bytes.saturating_sub(cost),
                        Kind::Always => {}
                    }
                }
                self.room.notify_all();
                return item;
            }
            state = self
                .ready
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn write(&self) {
        loop {
            match self.take() {
                Item::Text { stream, text, .. } => match stream {
                    Stream::Out => {
                        let mut out = std::io::stdout().lock();
                        out.write_all(text.as_bytes()).ok();
                        out.flush().ok();
                    }
                    Stream::Err => {
                        std::io::stderr().lock().write_all(text.as_bytes()).ok();
                    }
                },
                Item::Flush(done) => done(),
                Item::EndPanel => {}
            }
        }
    }

    /// The writer of live mode: the same lines in the same order, with the block erased before
    /// and drawn after them.
    fn write_live(&self, style: LiveStyle) {
        let mut drawn = 0_usize;
        let mut last_draw: Option<Instant> = None;
        let mut active = true;
        let mut latest: Option<Panel> = None;
        let mut dirty = false;
        loop {
            let mut batch: Vec<Item> = Vec::new();
            {
                let mut state = self.lock();
                loop {
                    if let Some(panel) = state.panel.take() {
                        latest = Some(panel);
                        dirty = true;
                    }
                    if !state.items.is_empty() {
                        break;
                    }
                    if !(active && latest.is_some()) {
                        state = self
                            .ready
                            .wait(state)
                            .unwrap_or_else(PoisonError::into_inner);
                        continue;
                    }
                    let since = last_draw.map_or(Duration::MAX, |at| at.elapsed());
                    let moving = latest.as_ref().is_some_and(|panel| {
                        panel
                            .instances
                            .iter()
                            .any(|i| matches!(i.status, Status::InProgress { .. }))
                    });
                    if dirty && since >= REDRAW {
                        break;
                    }
                    if !dirty && moving && since >= REFRESH {
                        break;
                    }
                    let wait = if dirty {
                        REDRAW.saturating_sub(since)
                    } else if moving {
                        REFRESH.saturating_sub(since)
                    } else {
                        Duration::from_secs(3600)
                    };
                    state = self
                        .ready
                        .wait_timeout(state, wait.max(Duration::from_millis(1)))
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
                for _ in 0..512 {
                    let Some(item) = state.items.pop_front() else {
                        break;
                    };
                    if let Item::Text { kind, text, .. } = &item {
                        let cost = cost(text);
                        match kind {
                            Kind::Task => state.task_bytes = state.task_bytes.saturating_sub(cost),
                            Kind::Own => state.own_bytes = state.own_bytes.saturating_sub(cost),
                            Kind::Always => {}
                        }
                    }
                    batch.push(item);
                }
                self.room.notify_all();
            }
            let erase = |drawn: &mut usize| {
                if *drawn > 0 {
                    let mut out = std::io::stdout().lock();
                    out.write_all(ERASE.repeat(*drawn).as_bytes()).ok();
                    out.flush().ok();
                    *drawn = 0;
                }
            };
            let draw = |panel: &Panel| -> usize {
                let now = panel
                    .now_ms
                    .saturating_add(u64::try_from(panel.at.elapsed().as_millis()).unwrap_or(0));
                let lines = frame_rows(
                    &panel.instances,
                    now,
                    style.width,
                    style.rows.saturating_sub(1),
                    style.colour,
                );
                let mut text = String::new();
                for line in &lines {
                    text.push_str(line);
                    text.push('\n');
                }
                let mut out = std::io::stdout().lock();
                out.write_all(text.as_bytes()).ok();
                out.flush().ok();
                lines.len()
            };
            for item in batch {
                match item {
                    Item::Text { stream, text, .. } => {
                        // Erased for these lines: drawn again when the redraw is due.
                        dirty |= drawn > 0;
                        erase(&mut drawn);
                        match stream {
                            Stream::Out => {
                                let mut out = std::io::stdout().lock();
                                out.write_all(text.as_bytes()).ok();
                                out.flush().ok();
                            }
                            Stream::Err => {
                                std::io::stderr().lock().write_all(text.as_bytes()).ok();
                            }
                        }
                    }
                    Item::Flush(done) => done(),
                    Item::EndPanel => {
                        // The last change is drawn once, if it is not on the screen, then the
                        // block goes.
                        if drawn == 0
                            && let Some(panel) = &latest
                        {
                            drawn = draw(panel);
                        }
                        erase(&mut drawn);
                        active = false;
                        latest = None;
                        dirty = false;
                    }
                }
            }
            if active
                && let Some(panel) = &latest
                && last_draw.is_none_or(|at| at.elapsed() >= REDRAW)
                && (dirty || drawn == 0 || last_draw.is_none_or(|at| at.elapsed() >= REFRESH))
            {
                erase(&mut drawn);
                drawn = draw(panel);
                last_draw = Some(Instant::now());
                dirty = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_lines_are_capped_and_the_drop_is_said_once() {
        // No writer: nothing leaves the queue.
        let output = Output::default();
        let line = format!("codebase: {}\n", "x".repeat(500));
        for _ in 0..10_000 {
            output.own(Stream::Err, line.clone());
        }
        let (bytes, dropped) = {
            let state = output.lock();
            (state.own_bytes, state.dropped)
        };
        assert!(bytes <= OWN_CAPACITY, "{bytes} bytes queued");
        assert!(dropped > 0);
        let kept = u64::try_from(bytes / cost(&line)).unwrap_or(0);
        assert_eq!(kept + dropped, 10_000);
        output.always(Stream::Out, "summary\n".to_owned());
        let state = output.lock();
        let notices = state
            .items
            .iter()
            .filter(
                |item| matches!(item, Item::Text { text, .. } if text.contains("lines dropped")),
            )
            .count();
        assert_eq!(notices, 1);
    }
}
