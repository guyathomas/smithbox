use std::collections::VecDeque;
use std::time::Instant;

use parking_lot::{Condvar, Mutex};

/// Hands work from any thread to one or more others. Nothing is dropped while its lock is held, because dropping work can
/// put something else into a queue.
pub(super) struct Queue<T> {
    state: Mutex<State<T>>,
    wake: Condvar,
}

struct State<T> {
    items: VecDeque<T>,
    /// How many threads may take from it. Those with a higher number are to end.
    takers: usize,
    is_closed: bool,
}

pub(super) enum Taken<T> {
    Item(T),
    TimedOut,
    /// Nothing will come any more
    Closed,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        let state = State { items: VecDeque::new(), takers: usize::MAX, is_closed: false };
        Self { state: Mutex::new(state), wake: Condvar::new() }
    }
}

impl<T> Queue<T> {
    /// Drops the item if the queue is closed
    pub fn push(&self, item: T) {
        let mut state = self.state.lock();
        if state.is_closed {
            drop(state);
            return drop(item);
        }
        state.items.push_back(item);
        drop(state);
        // Not one of them: it could be a thread that is to end
        self.wake.notify_all();
    }

    /// Waits for something, at most until a time. What was there when the queue was closed is still given out.
    pub fn take(&self, taker: usize, until: Option<Instant>) -> Taken<T> {
        let mut state = self.state.lock();
        loop {
            if taker >= state.takers {
                return Taken::Closed;
            }
            if let Some(item) = state.items.pop_front() {
                return Taken::Item(item);
            }
            if state.is_closed {
                return Taken::Closed;
            }
            match until {
                None => self.wake.wait(&mut state),
                Some(until) => {
                    if self.wake.wait_until(&mut state, until).timed_out() && state.items.is_empty() {
                        return Taken::TimedOut;
                    }
                }
            }
        }
    }

    /// All that is there, without waiting
    pub fn take_all(&self) -> VecDeque<T> {
        std::mem::take(&mut self.state.lock().items)
    }

    pub fn set_takers(&self, takers: usize) {
        self.state.lock().takers = takers;
        self.wake.notify_all();
    }

    pub fn close(&self) {
        self.state.lock().is_closed = true;
        self.wake.notify_all();
    }
}
