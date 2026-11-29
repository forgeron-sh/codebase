//! The output of `codebase run`: ONE writer thread and ONE ordered queue for everything that
//! is printed (the lines of the tasks, to standard output or error, Codebase's own lines, the
//! summary). Each item is a whole line, written with one `write_all`, and only this thread
//! writes: two lines never mix, also when both streams go to one pipe, and the summary, queued
//! last, is written after every line queued before it. When one stream blocks, the writer
//! blocks, and everything waits behind it; the scheduler never writes, so timeouts and Ctrl-C
//! go on.
//!
//! The lines of the tasks wait for room: past [`CAPACITY`] their reader threads block, and the
//! tasks block on their pipes. Codebase's own lines never wait: past [`OWN_CAPACITY`] they are
//! dropped and counted, and one line says how many once there is room again or at the end. A
//! write that fails (a closed pipe) is ignored.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// The bytes of task lines the queue holds at most, each line counted with [`OVERHEAD`].
pub(super) const CAPACITY: usize = 1024 * 1024;

/// The bytes of Codebase's own lines the queue holds at most.
pub(super) const OWN_CAPACITY: usize = 1024 * 1024;

/// What a queued line costs besides its text: the many short lines of a task count too.
const OVERHEAD: usize = 64;

/// How often a reader waiting for room looks whether its task was given up.
const RECHECK: Duration = Duration::from_millis(100);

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
}

#[derive(Default)]
struct State {
    items: VecDeque<Item>,
    task_bytes: usize,
    own_bytes: usize,
    dropped: u64,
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
    pub(super) fn start() -> std::io::Result<Arc<Self>> {
        let output = Arc::new(Self::default());
        let writer = Arc::clone(&output);
        std::thread::Builder::new()
            .name("output".to_owned())
            .spawn(move || writer.write())?;
        Ok(output)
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
