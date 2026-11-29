//! The output of `codebase run`: one writer thread for standard output and one for standard
//! error, each fed by a queue. The scheduler never writes itself, so a blocked terminal or a
//! pipe nobody reads does not stop timeouts or Ctrl-C. The lines of the tasks wait for room in
//! a bounded queue: when it is full their reader threads block, and the tasks block on their
//! pipes, so a task that prints fast cannot fill the memory. Codebase's own lines and the
//! summary never wait for room (they are few). A write that fails (a closed pipe) is ignored.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// The bytes of task lines a queue holds at most, each line counted with [`OVERHEAD`].
const CAPACITY: usize = 1024 * 1024;

/// What a queued line costs besides its text: the many short lines of a task count too.
const OVERHEAD: usize = 64;

enum Item {
    Text(String),
    /// Answered once everything queued before it is written.
    Flush(mpsc::Sender<()>),
}

#[derive(Default)]
struct State {
    items: VecDeque<Item>,
    bytes: usize,
}

/// The queue of one writer.
#[derive(Default)]
pub(super) struct Queue {
    state: Mutex<State>,
    ready: Condvar,
    room: Condvar,
}

fn cost(item: &Item) -> usize {
    match item {
        Item::Text(text) => text.len().saturating_add(OVERHEAD),
        Item::Flush(_) => OVERHEAD,
    }
}

impl Queue {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn put(&self, item: Item, wait_for_room: bool) {
        let mut state = self.lock();
        let cost = cost(&item);
        while wait_for_room && state.bytes > 0 && state.bytes.saturating_add(cost) > CAPACITY {
            state = self
                .room
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        state.bytes = state.bytes.saturating_add(cost);
        state.items.push_back(item);
        self.ready.notify_one();
    }

    /// A line of a task: waits while the queue is full.
    pub(super) fn line(&self, text: String) {
        self.put(Item::Text(text), true);
    }

    /// Codebase's own text: never waits.
    pub(super) fn text(&self, text: String) {
        self.put(Item::Text(text), false);
    }

    fn take(&self) -> Item {
        let mut state = self.lock();
        loop {
            if let Some(item) = state.items.pop_front() {
                state.bytes = state.bytes.saturating_sub(cost(&item));
                self.room.notify_all();
                return item;
            }
            state = self
                .ready
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// The two writers.
pub(super) struct Output {
    pub(super) out: Arc<Queue>,
    pub(super) err: Arc<Queue>,
}

fn write(queue: &Queue, stderr: bool) {
    loop {
        match queue.take() {
            Item::Text(text) => {
                if stderr {
                    std::io::stderr().lock().write_all(text.as_bytes()).ok();
                } else {
                    std::io::stdout().lock().write_all(text.as_bytes()).ok();
                }
            }
            Item::Flush(done) => {
                if stderr {
                    std::io::stderr().flush().ok();
                } else {
                    std::io::stdout().flush().ok();
                }
                done.send(()).ok();
            }
        }
    }
}

impl Output {
    /// Starts the two writer threads.
    ///
    /// # Errors
    ///
    /// A thread that cannot be started.
    pub(super) fn start() -> std::io::Result<Self> {
        let out = Arc::new(Queue::default());
        let err = Arc::new(Queue::default());
        for (queue, stderr) in [(Arc::clone(&out), false), (Arc::clone(&err), true)] {
            std::thread::Builder::new()
                .name(if stderr { "stderr" } else { "stdout" }.to_owned())
                .spawn(move || write(&queue, stderr))?;
        }
        Ok(Self { out, err })
    }

    /// Returns once everything queued so far is written (or failed to be).
    pub(super) fn flush(&self) {
        let mut answers = Vec::new();
        for queue in [&self.out, &self.err] {
            let (done, answer) = mpsc::channel();
            queue.put(Item::Flush(done), false);
            answers.push(answer);
        }
        for answer in answers {
            answer.recv().ok();
        }
    }
}
