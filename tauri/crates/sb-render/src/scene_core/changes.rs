use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sb_core::app_host::crash::guarded;

use super::{RenderScene, SceneResources};

/// How long changes that can wait may hold up a frame
const BUDGET: Duration = Duration::from_millis(12);
/// So many are made in a frame even if they take longer
const AT_LEAST: usize = 500;
/// While loading, when no scene is drawn and the window should stay responsive
const AT_LEAST_LOADING: usize = 2;

type Change = Box<dyn FnOnce(&mut RenderScene, &Arc<SceneResources>) + Send>;
type Wake = Arc<dyn Fn() + Send + Sync>;

/// The way to change a scene from other threads than the one that draws it
pub fn scene_changes() -> (ChangeSender, ChangeQueue) {
    let shared = Arc::new(Shared::default());
    (ChangeSender { shared: shared.clone() }, ChangeQueue { shared })
}

/// Sends changes to a scene, from any thread
#[derive(Clone)]
pub struct ChangeSender {
    shared: Arc<Shared>,
}

/// The end that the scene's thread has
pub struct ChangeQueue {
    shared: Arc<Shared>,
}

/// A scene is loading until this is dropped, and the changes sent by then with [`ChangeSender::send_later`] are made.
#[must_use = "the load ends when this is dropped"]
pub struct Load {
    shared: Arc<Shared>,
}

/// What [`ChangeQueue::run`] found
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ran {
    /// The picture may be another one now
    pub changed: bool,
    /// The scene has gaps. Don't draw it, but only the background, or keep the last picture.
    pub is_loading: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    urgent: Vec<Change>,
    later: VecDeque<Change>,
    loads: usize,
    /// From the start of a load until `later` is empty after it
    is_loading: bool,
    wake: Option<Wake>,
    closed: bool,
}

impl Shared {
    fn wake(&self) {
        // Not with the lock held, since it may lock what a sender holds
        let wake = self.state.lock().wake.clone();
        if let Some(wake) = wake {
            wake();
        }
    }

    fn send(&self, change: Change, add: impl FnOnce(&mut State, Change)) -> bool {
        let mut state = self.state.lock();
        if state.closed {
            return false;
        }
        add(&mut state, change);
        drop(state);
        self.wake();
        true
    }
}

impl ChangeSender {
    /// Has `change` made before the next frame. For what a person does, such as moving an object, and for small changes.
    ///
    /// False if the scene is gone. The change is dropped then.
    pub fn send(&self, change: impl FnOnce(&mut RenderScene, &Arc<SceneResources>) + Send + 'static) -> bool {
        self.shared.send(Box::new(change), |state, change| state.urgent.push(change))
    }

    /// Has `change` made when there is time for it, in the order in which they are sent. For the many objects of a load.
    ///
    /// False if the scene is gone. The change is dropped then.
    pub fn send_later(&self, change: impl FnOnce(&mut RenderScene, &Arc<SceneResources>) + Send + 'static) -> bool {
        self.shared.send(Box::new(change), |state, change| state.later.push_back(change))
    }

    /// Begins a load. Until it ends the scene isn't drawn, because it would show objects without their surroundings or
    /// their textures, and because loading is faster then.
    ///
    /// Before it is dropped, [flush](crate::gpu_core::GeometryPool::flush) the geometry, or the last meshes are missing.
    pub fn start_load(&self) -> Load {
        let mut state = self.shared.state.lock();
        state.loads += 1;
        state.is_loading = true;
        drop(state);
        Load { shared: self.shared.clone() }
    }

    /// Sets what is called, on any thread, when there is something for [`ChangeQueue::run`] to do. It should call
    /// [`Viewport::changed`](crate::presenter::Viewport::changed), through a [`Weak`](std::sync::Weak), so that the scene
    /// doesn't keep its own viewport open.
    pub fn wake_with(&self, wake: impl Fn() + Send + Sync + 'static) {
        self.shared.state.lock().wake = Some(Arc::new(wake));
        // What was sent before had nobody to wake
        self.shared.wake();
    }

    /// Changes that aren't made yet
    pub fn waiting(&self) -> usize {
        let state = self.shared.state.lock();
        state.urgent.len() + state.later.len()
    }
}

impl Drop for Load {
    fn drop(&mut self) {
        self.shared.state.lock().loads -= 1;
        self.shared.wake();
    }
}

impl ChangeQueue {
    /// Makes changes on the scene's thread, at the start of each frame: all that are urgent, and of the others as many as
    /// there is time for. If some are left it wakes the viewport for them.
    ///
    /// What is sent while it runs, also by a change, waits for the next frame. A change that panics is reported, and the
    /// others are still made.
    pub fn run(&mut self, scene: &mut RenderScene, resources: &Arc<SceneResources>) -> Ran {
        let begun = Instant::now();
        let (urgent, waiting, was_loading) = {
            let mut state = self.shared.state.lock();
            (std::mem::take(&mut state.urgent), state.later.len(), state.is_loading)
        };
        let mut change = |change: Change| {
            if guarded(|| change(scene, resources)).is_none() {
                resources.gpu.report("a change of the scene panicked".to_owned());
            }
        };
        let mut changed = !urgent.is_empty() || waiting > 0;
        urgent.into_iter().for_each(&mut change);

        let at_least = if was_loading { AT_LEAST_LOADING } else { AT_LEAST };
        for made in 0..waiting {
            if made >= at_least && begun.elapsed() > BUDGET {
                break;
            }
            let Some(next) = self.shared.state.lock().later.pop_front() else { break };
            change(next);
        }

        let mut state = self.shared.state.lock();
        let is_waiting = !state.later.is_empty();
        if state.loads == 0 && !is_waiting {
            state.is_loading = false;
        }
        let is_loading = state.is_loading;
        drop(state);
        changed |= was_loading && !is_loading;
        if is_waiting {
            self.shared.wake();
        }
        Ran { changed, is_loading }
    }
}

impl Drop for ChangeQueue {
    fn drop(&mut self) {
        let mut state = self.shared.state.lock();
        state.closed = true;
        let dropped = (std::mem::take(&mut state.urgent), std::mem::take(&mut state.later), state.wake.take());
        // Not with the lock held: a change can have a sender or a load
        drop(state);
        drop(dropped);
    }
}
