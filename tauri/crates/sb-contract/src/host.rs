use std::any::{type_name, Any, TypeId};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ops::Range;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::event::{Event, EventSink};
use crate::list::Lists;
use crate::registry::{self, catch, panicked, Answer, Call, Registry};
use crate::shared::Shared;
use crate::{AppError, Result};

/// One open project. A project that is opened again gets a new one, so an outdated id never reaches it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub struct ProjectId(pub u32);

/// What a crate keeps in a project or in the app: `impl Part for ParamBanks {}`.
pub trait Part: Any + Send + Sync {}

#[derive(Default)]
pub struct Parts(HashMap<TypeId, Box<dyn Any + Send + Sync>>);

impl Parts {
    /// Returns the part of that type that was there before.
    pub fn insert<T: Part>(&mut self, part: T) -> Option<T> {
        self.0.insert(TypeId::of::<T>(), Box::new(part)).and_then(|old| old.downcast().ok()).map(|old| *old)
    }

    /// `NotLoaded` when that editor's data isn't loaded.
    pub fn get<T: Part>(&self) -> Result<&T> {
        self.0.get(&TypeId::of::<T>()).and_then(|part| part.downcast_ref()).ok_or_else(not_loaded::<T>)
    }

    pub fn get_mut<T: Part>(&mut self) -> Result<&mut T> {
        self.0.get_mut(&TypeId::of::<T>()).and_then(|part| part.downcast_mut()).ok_or_else(not_loaded::<T>)
    }

    pub fn get_or_default<T: Part + Default>(&mut self) -> &mut T {
        let part = self.0.entry(TypeId::of::<T>()).or_insert_with(|| Box::new(T::default()));
        part.downcast_mut().expect("the key is the part's type")
    }

    pub fn remove<T: Part>(&mut self) -> Option<T> {
        self.0.remove(&TypeId::of::<T>()).and_then(|part| part.downcast().ok()).map(|part| *part)
    }

    pub fn contains<T: Part>(&self) -> bool {
        self.0.contains_key(&TypeId::of::<T>())
    }
}

fn not_loaded<T>() -> AppError {
    AppError::not_loaded("The data for this isn't loaded").with_details(type_name::<T>())
}

/// What exists before and beside any project: the list of projects, the windows.
#[derive(Default)]
pub struct App {
    pub shared: Shared,
    pub parts: Parts,
    events: Mutex<Vec<Event>>,
}

impl App {
    pub fn new(shared: Shared) -> Self {
        Self { shared, ..Self::default() }
    }

    /// Sends an event once the command is over and its lock released.
    pub fn emit(&self, event: Event) {
        self.events.lock().push(event);
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(self.events.get_mut())
    }
}

/// Everything of one open project.
pub struct Project {
    pub id: ProjectId,
    pub shared: Shared,
    pub parts: Parts,
    events: Mutex<Vec<Event>>,
    next_id: AtomicU32,
    version: AtomicU32,
    pub(crate) lists: Lists,
}

impl Project {
    /// Tests make one directly; in the program [`Host::add_project`] does.
    pub fn new(id: ProjectId, shared: Shared) -> Self {
        Self {
            id,
            shared,
            parts: Parts::default(),
            events: Mutex::default(),
            next_id: AtomicU32::new(1),
            version: AtomicU32::new(0),
            lists: Lists::default(),
        }
    }

    /// Takes a block of ids that no object of this project ever had or will have. 0 is never one of them.
    pub fn ids(&self, count: u32) -> Range<u32> {
        let start = self.next_id.try_update(Relaxed, Relaxed, |next| next.checked_add(count));
        let start = start.expect("the project ran out of ids and has to be reloaded");
        start..start + count
    }

    /// One id, as from [`ids`](Self::ids).
    pub fn new_id(&self) -> u32 {
        self.ids(1).start
    }

    /// Goes up with every change to any document or list of the project. A document's own version is the value it had
    /// after the document's last change, so versions of different documents can be compared.
    pub fn version(&self) -> u32 {
        self.version.load(Relaxed)
    }

    /// Called for each change, by what changes documents and lists. Returns the new version.
    pub fn next_version(&self) -> u32 {
        self.version.fetch_add(1, Relaxed) + 1
    }

    /// Sends an event once the command is over and its lock released.
    pub fn emit(&self, event: Event) {
        self.events.lock().push(event);
    }

    /// For tests, and for `trial`, which drops what was sent meanwhile.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(self.events.get_mut())
    }
}

struct OpenProject {
    closed: AtomicBool,
    state: RwLock<Project>,
}

/// The program: its commands, the app and the open projects, each behind its own lock.
///
/// Locks are taken here only, in the order app, then one project. A thread that already holds one gets an error
/// instead of a deadlock.
pub struct Host {
    pub shared: Shared,
    registry: Registry,
    app: RwLock<App>,
    projects: RwLock<BTreeMap<ProjectId, Arc<OpenProject>>>,
    next_project: AtomicU32,
    outbox: Mutex<VecDeque<Event>>,
    delivering: Mutex<()>,
    sinks: RwLock<Vec<Arc<dyn EventSink>>>,
}

impl Host {
    /// `shared` may hold settings and services already.
    pub fn new(shared: Shared, mut registry: Registry) -> Arc<Self> {
        let (registered, services) = registry.take_registered();
        shared.set_registered(registered, services);
        Arc::new(Self {
            app: RwLock::new(App::new(shared.clone())),
            shared,
            registry,
            projects: RwLock::default(),
            next_project: AtomicU32::new(1),
            outbox: Mutex::default(),
            delivering: Mutex::default(),
            sinks: RwLock::default(),
        })
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// Runs a command and waits for it. For a task that is only its start: the answer is the `TaskId`.
    pub fn call(self: &Arc<Self>, call: Call) -> Result<Answer> {
        self.registry.call(self, call)
    }

    /// Everything that is emitted goes to every sink.
    pub fn subscribe(&self, sink: Arc<dyn EventSink>) {
        self.sinks.write().push(sink);
    }

    /// Opens a project with an id of its own. `fill` puts in the first parts; the editors' data follows in the task
    /// that loads them.
    pub fn add_project(&self, fill: impl FnOnce(&mut Project) -> Result<()>) -> Result<ProjectId> {
        let id = ProjectId(self.next_project.fetch_add(1, Relaxed));
        let mut project = Project::new(id, self.shared.clone());
        fill(&mut project)?;
        self.post(project.take_events());
        let open = OpenProject { closed: AtomicBool::new(false), state: RwLock::new(project) };
        self.projects.write().insert(id, Arc::new(open));
        self.deliver();
        Ok(id)
    }

    /// Closes a project, unless `last` returns an error. That runs under the project's lock, after every other command
    /// is done with it: check there that nothing is unsaved, then unload the editors. Its tasks are cancelled.
    pub fn close_project(&self, id: ProjectId, last: impl FnOnce(&mut Project) -> Result<()>) -> Result<()> {
        let open = self.open_project(id)?;
        self.edit_project(id, |project| {
            last(project)?;
            // Commands that wait for the lock see this when they get it
            open.closed.store(true, Relaxed);
            Ok(())
        })?;
        self.projects.write().remove(&id);
        self.shared.tasks().cancel_project(id);
        Ok(())
    }

    pub fn projects(&self) -> Vec<ProjectId> {
        self.projects.read().keys().copied().collect()
    }

    pub fn is_open(&self, id: ProjectId) -> bool {
        self.open_project(id).is_ok()
    }

    fn open_project(&self, id: ProjectId) -> Result<Arc<OpenProject>> {
        let open = self.projects.read().get(&id).cloned();
        open.filter(|open| !open.closed.load(Relaxed)).ok_or_else(closed)
    }

    pub fn read_project<R>(&self, id: ProjectId, read: impl FnOnce(&Project) -> Result<R>) -> Result<R> {
        let open = self.open_project(id)?;
        self.locked(PROJECT, || {
            let project = open.state.read();
            if open.closed.load(Relaxed) {
                return Err(closed());
            }
            let result = catch(|| read(&project));
            self.post(std::mem::take(&mut project.events.lock()));
            result
        })
    }

    pub fn edit_project<R>(&self, id: ProjectId, edit: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        let open = self.open_project(id)?;
        self.locked(PROJECT, || {
            let mut project = open.state.write();
            if open.closed.load(Relaxed) {
                return Err(closed());
            }
            let result = std::panic::catch_unwind(AssertUnwindSafe(|| edit(&mut project))).unwrap_or_else(|panic| {
                self.after_panic(&mut project);
                Err(panicked(panic))
            });
            self.post(project.take_events());
            result
        })
    }

    pub fn read_app<R>(&self, read: impl FnOnce(&App) -> Result<R>) -> Result<R> {
        self.locked(APP, || {
            let app = self.app.read();
            let result = catch(|| read(&app));
            self.post(std::mem::take(&mut app.events.lock()));
            result
        })
    }

    pub fn edit_app<R>(&self, edit: impl FnOnce(&mut App) -> Result<R>) -> Result<R> {
        self.locked(APP, || {
            let mut app = self.app.write();
            let result = catch(|| edit(&mut app));
            self.post(app.take_events());
            result
        })
    }

    /// Nobody knows how far the edit got, so what its editor has open counts as unsaved. For a command that belongs to
    /// no single editor (`props/edit`), that is every editor.
    fn after_panic(&self, project: &mut Project) {
        let command = registry::current_command().unwrap_or_default();
        let owner = self.shared.editor(command.split('/').next().unwrap_or_default());
        let editors = owner.map_or(self.shared.editors(), std::slice::from_ref);
        for editor in editors {
            let _ = catch(|| {
                editor.mark_unsaved(project);
                Ok(())
            });
        }
    }

    /// Sends an event that comes from no project or app state, such as a log line.
    pub fn emit(&self, event: Event) {
        self.post(vec![event]);
        self.deliver();
    }

    /// Queues events. For those of a command its lock is still held, which keeps two commands' events in order.
    pub(crate) fn post(&self, events: Vec<Event>) {
        if !events.is_empty() {
            self.outbox.lock().extend(events);
        }
    }

    /// Hands the queued events to the sinks. While this thread still holds a lock, that waits for its end; while any
    /// thread is doing it, that one takes the new events along. So a command can return just before its events arrive.
    pub(crate) fn deliver(&self) {
        if HELD.get() != 0 {
            return;
        }
        // Again after each round: an event may have been queued between the last look and the unlock
        while !self.outbox.lock().is_empty() {
            let Some(_order) = self.delivering.try_lock() else { return };
            let _held = Held::new(DELIVERY);
            let sinks = self.sinks.read().clone();
            while let Some(event) = self.next_event() {
                for sink in &sinks {
                    // One that panics costs neither the command its answer nor the other sinks the event
                    let _ = catch(|| {
                        sink.send(&event);
                        Ok(())
                    });
                }
            }
        }
    }

    fn next_event(&self) -> Option<Event> {
        self.outbox.lock().pop_front()
    }

    fn locked<R>(&self, lock: u8, run: impl FnOnce() -> Result<R>) -> Result<R> {
        if HELD.get() & (lock | PROJECT) != 0 {
            return Err(AppError::internal("A command took a lock while it held one"));
        }
        let held = Held::new(lock);
        let result = run();
        drop(held);
        self.deliver();
        result
    }
}

fn closed() -> AppError {
    AppError::not_found("The project is closed")
}

const APP: u8 = 1;
const PROJECT: u8 = 2;
const DELIVERY: u8 = 4;

thread_local! {
    /// What this thread is inside of
    static HELD: Cell<u8> = const { Cell::new(0) };
}

struct Held(u8);

impl Held {
    fn new(what: u8) -> Self {
        HELD.set(HELD.get() | what);
        Self(what)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        HELD.set(HELD.get() & !self.0);
    }
}
