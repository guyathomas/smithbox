use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use sb_core::app_host::crash::guarded;

/// A load that goes on by itself. It is finished when all it loads is in its pool and the listeners were told, also when some of
/// it failed, which is in the log. It always finishes: at the latest when the [`Resources`](super::Resources) are dropped.
#[derive(Clone)]
pub struct Load(Arc<Shared>);

struct Shared {
    state: Mutex<State>,
    done: Condvar,
}

#[derive(Default)]
struct State {
    is_finished: bool,
    callbacks: Vec<Callback>,
}

type Callback = Box<dyn FnOnce() + Send>;

/// Finishes a load when it is dropped, so that no way out leaves someone waiting
pub(super) struct Finisher(Load);

thread_local! {
    static HELPS_LOADING: Cell<bool> = const { Cell::new(false) };
}

/// Marks a thread that a load may need to finish
pub(super) fn helps_loading() {
    HELPS_LOADING.set(true);
}

impl Load {
    pub(super) fn start() -> (Self, Finisher) {
        let load = Self(Arc::new(Shared { state: Mutex::default(), done: Condvar::new() }));
        (load.clone(), Finisher(load))
    }

    /// For when there is nothing to load
    pub fn finished() -> Self {
        Self::start().0
    }

    /// Finishes with the last of them
    pub fn all(loads: impl IntoIterator<Item = Self>) -> Self {
        let (all, finisher) = Self::start();
        let finisher = Arc::new(finisher);
        for load in loads {
            let finisher = finisher.clone();
            load.when_finished(move || drop(finisher));
        }
        all
    }

    pub fn is_finished(&self) -> bool {
        self.0.state.lock().is_finished
    }

    /// Waits at most this long, and says whether it is finished. Not on the threads that load and call listeners: it might wait
    /// for itself there, so it answers at once.
    pub fn wait(&self, longest: Duration) -> bool {
        let mut state = self.0.state.lock();
        if !state.is_finished && HELPS_LOADING.get() {
            tracing::error!("a loader or listener waited for a load, which might need it to finish");
            return false;
        }
        let until = Instant::now() + longest;
        while !state.is_finished && !self.0.done.wait_until(&mut state, until).timed_out() {}
        state.is_finished
    }

    /// Calls this at the end, on the thread that calls the listeners. If it is finished already, at once on this one.
    pub fn when_finished(&self, callback: impl FnOnce() + Send + 'static) {
        let mut state = self.0.state.lock();
        if state.is_finished {
            drop(state);
            callback();
        } else {
            state.callbacks.push(Box::new(callback));
        }
    }
}

impl Drop for Finisher {
    fn drop(&mut self) {
        let mut state = self.0 .0.state.lock();
        state.is_finished = true;
        let callbacks = std::mem::take(&mut state.callbacks);
        drop(state);
        self.0 .0.done.notify_all();
        for callback in callbacks {
            guarded(callback);
        }
    }
}
