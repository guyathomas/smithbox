//! What is being loaded, for the page: `ResourceLoadTracker.cs`

use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sb_core::app_host::crash::guarded;
use serde::Serialize;
use ts_rs::TS;

use super::delivery::Message;
use super::queue::Queue;

/// A shorter load isn't shown, because it would only flicker
const DELAY: Duration = Duration::from_millis(250);
/// How often listeners hear of changes. It is also how long the counts are kept at least when a load has ended, in
/// case another one follows.
pub(super) const TICK: Duration = Duration::from_millis(100);

/// What is shown of the loads that are running. All of it is empty while there is nothing to show.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// What is loaded as a whole, such as a map: the first [`Session`]
    pub session: Option<String>,
    /// How many others are loaded besides
    pub other_sessions: usize,
    /// In the order in which they were first heard of
    pub categories: Vec<Category>,
    /// The container that was last opened, or the resource that was last loaded
    pub current_file: Option<String>,
}

/// All loads with the same [`LoadOptions::job`](super::LoadOptions::job)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub name: String,
    pub state: CategoryState,
    /// Also counts what couldn't be loaded, since there is nothing left to wait for
    pub loaded: usize,
    pub total: usize,
    /// Not all containers were read yet, so the total is a guess
    pub is_estimate: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum CategoryState {
    /// Until its load begins
    Waiting,
    Loading,
    Done,
}

type Listener = Arc<dyn Fn(&Progress) + Send + Sync>;

/// A viewport can close while other viewports keep this project's loader alive.
#[must_use = "dropping the watch stops progress updates"]
pub(crate) struct ProgressWatch {
    tracker: Weak<Tracker>,
    listener: Listener,
}

impl Drop for ProgressWatch {
    fn drop(&mut self) {
        if let Some(tracker) = self.tracker.upgrade() {
            tracker.listeners.lock().retain(|other| !Arc::ptr_eq(other, &self.listener));
        }
    }
}

pub(super) struct Tracker {
    state: Mutex<State>,
    /// Never locked while one of them is called
    listeners: Mutex<Vec<Listener>>,
    deliveries: Arc<Queue<Message>>,
}

#[derive(Default)]
struct State {
    /// Loads that run, also hidden ones
    busy: usize,
    counts: Vec<Counts>,
    sessions: Vec<(u64, String)>,
    next_session: u64,
    since: Option<Instant>,
    current_file: Option<String>,
    /// Whether the delivery thread looks for changes
    is_ticking: bool,
    /// What the listeners know
    told: Progress,
}

/// The numbers of a category. They stay until nothing is loaded any more, so that they cover all of a load that is made up of
/// many small ones.
#[derive(Debug, Default)]
struct Counts {
    name: String,
    was_requested: bool,
    running: usize,
    containers: usize,
    containers_read: usize,
    resources: usize,
    resources_done: usize,
    task_done: usize,
    task_total: usize,
}

/// Says that something is loading, which holds back unloading and the search for missing textures
pub(super) struct Busy(Arc<Tracker>);

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.state.lock().busy -= 1;
        self.0.deliveries.push(Message::Wake);
    }
}

/// Something that is loaded as a whole in several steps, such as a map. It ends when this is dropped. The counts are kept until
/// then, also while nothing is loaded for a moment.
pub struct Session {
    tracker: Arc<Tracker>,
    number: u64,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.tracker.change(|state| state.sessions.retain(|(number, _)| *number != self.number));
    }
}

/// Counts one container and what is in it. The category stays where it is while one of these is there.
pub(super) struct Counter {
    tracker: Arc<Tracker>,
    category: Option<usize>,
}

impl Counter {
    pub fn found_resource(&self) {
        self.count(|counts| counts.resources += 1);
    }

    pub fn resource_done(&self) {
        self.count(|counts| counts.resources_done += 1);
    }

    pub fn container_read(&self) {
        self.count(|counts| counts.containers_read += 1);
    }

    /// The load of the container has ended
    pub fn end(&self) {
        self.count(|counts| counts.running -= 1);
    }

    fn count(&self, change: impl FnOnce(&mut Counts)) {
        if let Some(category) = self.category {
            change(&mut self.tracker.state.lock().counts[category]);
        }
    }
}

impl Tracker {
    pub fn new(deliveries: Arc<Queue<Message>>) -> Arc<Self> {
        Arc::new(Self { state: Mutex::default(), listeners: Mutex::default(), deliveries })
    }

    fn change<R>(&self, change: impl FnOnce(&mut State) -> R) -> R {
        let mut state = self.state.lock();
        let result = change(&mut state);
        let must_wake = !std::mem::replace(&mut state.is_ticking, true);
        state.since.get_or_insert_with(Instant::now);
        drop(state);
        if must_wake {
            self.deliveries.push(Message::Wake);
        }
        result
    }

    pub fn busy(self: &Arc<Self>) -> Busy {
        self.change(|state| state.busy += 1);
        Busy(self.clone())
    }

    pub fn is_busy(&self) -> bool {
        self.state.lock().busy > 0
    }

    /// For one container. A hidden one isn't counted. There must be a [`Busy`] for as long as this is there.
    pub fn counter(self: &Arc<Self>, name: &str, is_hidden: bool) -> Counter {
        let category = (!is_hidden).then(|| {
            self.change(|state| {
                let category = state.category(name);
                state.counts[category].running += 1;
                state.counts[category].containers += 1;
                category
            })
        });
        Counter { tracker: self.clone(), category }
    }

    pub fn session(self: &Arc<Self>, name: &str) -> Session {
        let number = self.change(|state| {
            state.next_session += 1;
            state.sessions.push((state.next_session, name.to_owned()));
            state.next_session
        });
        Session { tracker: self.clone(), number }
    }

    pub fn has_session(&self) -> bool {
        !self.state.lock().sessions.is_empty()
    }

    pub fn reserve(&self, name: &str) {
        self.change(|state| state.category(name));
    }

    pub fn mark_requested(&self, name: &str) {
        self.change(|state| {
            let category = state.category(name);
            state.counts[category].was_requested = true;
        });
    }

    pub fn set_task_progress(&self, name: &str, done: usize, total: usize) {
        self.change(|state| {
            let category = state.category(name);
            let counts = &mut state.counts[category];
            (counts.was_requested, counts.task_done, counts.task_total) = (true, done, total);
        });
    }

    pub fn set_current_file(&self, name: &str) {
        self.state.lock().current_file = Some(name.to_owned());
    }

    pub fn progress(&self) -> Progress {
        self.state.lock().progress()
    }

    pub fn listen(&self, listener: Listener) {
        self.listeners.lock().push(listener);
    }

    pub fn watch(self: &Arc<Self>, listener: Listener) -> ProgressWatch {
        self.listen(listener.clone());
        ProgressWatch { tracker: Arc::downgrade(self), listener }
    }

    /// Whether [`Tracker::tick`] has something to do
    pub fn is_ticking(&self) -> bool {
        self.state.lock().is_ticking
    }

    /// Tells the listeners what changed, and forgets the counts once nothing is loaded any more
    pub fn tick(&self) {
        let progress = {
            let mut state = self.state.lock();
            if state.busy == 0 && state.sessions.is_empty() {
                state.counts.clear();
                (state.since, state.current_file, state.is_ticking) = (None, None, false);
            }
            let progress = state.progress();
            if progress == state.told {
                return;
            }
            state.told = progress.clone();
            progress
        };
        // A listener can unregister during delivery. Take a snapshot so it stays removed afterwards.
        let listeners = self.listeners.lock().clone();
        for listener in listeners {
            guarded(|| listener(&progress));
        }
    }

    pub fn forget_listeners(&self) {
        let listeners = std::mem::take(&mut *self.listeners.lock());
        drop(listeners);
    }
}

#[test]
fn reopening_a_viewport_does_not_accumulate_progress_listeners() {
    let tracker = Tracker::new(Arc::default());
    let current = Arc::new(Mutex::new(None));
    let closing = current.clone();
    let other = tracker.watch(Arc::new(move |_| drop(closing.lock().take())));
    for _ in 0..16 {
        let listener: Listener = Arc::new(|_| {});
        let old = Arc::downgrade(&listener);
        *current.lock() = Some(tracker.watch(listener));
        assert_eq!(tracker.listeners.lock().len(), 2);
        // One canvas closes the other in the middle of a delivery.
        tracker.state.lock().told.session = Some("finished".to_owned());
        tracker.tick();
        assert_eq!(tracker.listeners.lock().len(), 1);
        assert!(old.upgrade().is_none());
    }
    drop(other);
    assert!(tracker.listeners.lock().is_empty());
}

impl State {
    fn category(&mut self, name: &str) -> usize {
        self.counts.iter().position(|counts| counts.name == name).unwrap_or_else(|| {
            self.counts.push(Counts { name: name.to_owned(), ..Default::default() });
            self.counts.len() - 1
        })
    }

    fn progress(&self) -> Progress {
        if self.since.is_none_or(|since| since.elapsed() < DELAY) {
            return Progress::default();
        }
        Progress {
            session: self.sessions.first().map(|(_, name)| name.clone()),
            other_sessions: self.sessions.len().saturating_sub(1),
            categories: self.counts.iter().map(Counts::category).collect(),
            current_file: self.current_file.clone(),
        }
    }
}

impl Counts {
    fn category(&self) -> Category {
        let is_active = self.running > 0 || self.task_done < self.task_total;
        let state = match (is_active, self.was_requested || self.containers > 0) {
            (true, _) => CategoryState::Loading,
            (false, false) => CategoryState::Waiting,
            (false, true) => CategoryState::Done,
        };
        let total = estimate(self.resources, self.containers, self.containers_read);
        Category {
            name: self.name.clone(),
            state,
            loaded: self.resources_done.min(total) + self.task_done,
            total: total + self.task_total,
            is_estimate: self.containers_read < self.containers,
        }
    }
}

/// How many resources there are, if the containers that weren't read yet hold as many as those that were
pub(super) fn estimate(found: usize, containers: usize, read: usize) -> usize {
    match read {
        0 => found.max(containers),
        _ => found.max(found * containers / read),
    }
}
