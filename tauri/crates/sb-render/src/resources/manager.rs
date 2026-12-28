use std::io;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sb_assets::tpf::Texture;
use sb_project::project_model::ProjectModel;

use super::budget::{Budget, LoadingMemory, Share};
use super::delivery::{self, Message};
use super::load::{helps_loading, Load};
use super::missing::{self, Requests, ToFind};
use super::parse::parse;
use super::pool_state::PoolInner;
use super::progress::{ProgressWatch, Session, Tracker};
use super::queue::{Queue, Taken};
use super::read::{read, ToParse, ToRead};
use super::texture_source::{read_texture, ReadTextureError};
use super::{uploads, Handle, Kind, LoadSettings, Loaders, OwnedPool, Pool, Progress};
use crate::gpu_core::{stop_waits_on_close, Gpu};
use crate::textures::{TextureResource, TextureTables};

const DELIVER: &str = "resources deliver";
/// How long a reader waits for memory before it goes on without
const PATIENCE: Duration = Duration::from_secs(30);
/// How long dropping [`Resources`] waits for the threads. They end after what they are at, unless a loader hangs.
const LONGEST_END: Duration = Duration::from_secs(5);

/// Everything that is loaded of a project to be drawn. Dropping it unloads all, ends all loads and waits a moment for the threads,
/// so nobody should do so with a lock that a listener needs.
pub struct Resources {
    shared: Arc<Shared>,
    default_pool: OwnedPool,
    connect_collision_pool: OwnedPool,
    threads: Mutex<Threads>,
}

type ConsumptionObserver = Box<dyn Fn(Kind, &str, usize) + Send + Sync>;

/// What the threads and the pools have in common
pub(super) struct Shared {
    pub consumption: OnceLock<ConsumptionObserver>,
    pub project: ProjectModel,
    pub gpu: Arc<Gpu>,
    pub tables: Arc<TextureTables>,
    pub loaders: Loaders,
    pub settings: Mutex<LoadSettings>,
    pub budget: Arc<Budget>,
    pub tracker: Arc<Tracker>,
    pub to_read: Queue<ReadWork>,
    pub to_parse: Queue<ToParse>,
    pub deliveries: Arc<Queue<Message>>,
    pub uploads: Queue<Share>,
    pub missing: Mutex<Requests>,
    pools: Mutex<Vec<Arc<PoolInner>>>,
    is_closing: Arc<AtomicBool>,
}

/// What the threads that read do
pub(super) enum ReadWork {
    Container(ToRead),
    Find(ToFind),
}

#[derive(Default)]
struct Threads {
    readers: Vec<JoinHandle<()>>,
    others: Vec<JoinHandle<()>>,
}

impl Shared {
    pub fn is_closing(&self) -> bool {
        self.is_closing.load(SeqCst)
    }

    pub fn pools(&self) -> Vec<Arc<PoolInner>> {
        self.pools.lock().clone()
    }

    pub fn forget_pool(&self, pool: &Arc<PoolInner>) {
        self.pools.lock().retain(|known| !Arc::ptr_eq(known, pool));
    }

    fn add_pool(self: &Arc<Self>, name: &str, is_models_only: bool) -> OwnedPool {
        let inner = PoolInner::new(name, is_models_only, self.deliveries.clone());
        self.pools.lock().push(inner.clone());
        OwnedPool::new(Pool::new(self.clone(), inner))
    }
}

impl Resources {
    pub(crate) fn observe_consumption(&self, observe: impl Fn(Kind, &str, usize) + Send + Sync + 'static) {
        let _ = self.shared.consumption.set(Box::new(observe));
    }

    /// Fails if the system has no more threads
    pub fn new(
        project: ProjectModel,
        gpu: Arc<Gpu>,
        tables: Arc<TextureTables>,
        loaders: Loaders,
        settings: LoadSettings,
    ) -> io::Result<Self> {
        let deliveries = Arc::new(Queue::default());
        let shared = Arc::new(Shared {
            consumption: OnceLock::new(),
            project,
            gpu,
            tables,
            loaders,
            budget: Budget::new(settings.budget, PATIENCE),
            settings: Mutex::new(settings),
            tracker: Tracker::new(deliveries.clone()),
            to_read: Queue::default(),
            to_parse: Queue::default(),
            deliveries,
            uploads: Queue::default(),
            missing: Mutex::default(),
            pools: Mutex::default(),
            is_closing: Arc::default(),
        });
        let default_pool = shared.add_pool("Default", false);
        let connect_collision_pool = shared.add_pool("Connect Collision", false);
        // From here on dropping it ends the threads that have begun
        let resources = Self { shared, default_pool, connect_collision_pool, threads: Mutex::default() };
        resources.start_threads()?;
        Ok(resources)
    }

    fn start_threads(&self) -> io::Result<()> {
        let mut threads = self.threads.lock();
        let start = |name: String, run: fn(&Arc<Shared>)| start(&self.shared, name, run);
        threads.others.push(start(DELIVER.to_owned(), delivery::run)?);
        threads.others.push(start("resources uploads".to_owned(), |shared| uploads::run(shared))?);
        // Drawing needs a core too. More than this wait for each other rather than work.
        let parsers = thread::available_parallelism().map_or(4, usize::from).saturating_sub(1).clamp(2, 8);
        for number in 1..=parsers {
            threads.others.push(start(format!("resources parse {number}"), |shared| {
                while let Taken::Item(item) = shared.to_parse.take(0, None) {
                    parse(shared, item);
                }
            })?);
        }
        let readers = self.shared.settings.lock().readers;
        self.start_readers(&mut threads, readers)
    }

    /// Those that are too many end by themselves
    fn start_readers(&self, threads: &mut Threads, count: usize) -> io::Result<()> {
        let count = count.max(1);
        self.shared.to_read.set_takers(count);
        for number in 0..count {
            let is_there = threads.readers.get(number).is_some_and(|thread| !thread.is_finished());
            if is_there {
                continue;
            }
            let thread = start(&self.shared, format!("resources read {}", number + 1), move |shared| {
                while let Taken::Item(work) = shared.to_read.take(number, None) {
                    match work {
                        ReadWork::Container(container) => read(shared, container),
                        ReadWork::Find(request) => missing::find(shared, request),
                    }
                }
            })?;
            match threads.readers.get_mut(number) {
                Some(ended) => *ended = thread,
                None => threads.readers.push(thread),
            }
        }
        Ok(())
    }

    /// Goes for loads that are running too
    pub fn set_settings(&self, settings: LoadSettings) {
        let readers = settings.readers;
        self.shared.budget.set_limit(settings.budget);
        *self.shared.settings.lock() = settings;
        if let Err(error) = self.start_readers(&mut self.threads.lock(), readers) {
            tracing::warn!("fewer containers are read at once than set: {error}");
        }
    }

    /// For what needs no pool of its own
    pub fn default_pool(&self) -> &Pool {
        &self.default_pool
    }

    /// Connect collision is in the same files as other collision, and so has the same names
    pub fn connect_collision_pool(&self) -> &Pool {
        &self.connect_collision_pool
    }

    /// The models in one for `models_only` are to look at their shape. They don't ask for textures.
    pub fn new_pool(&self, name: &str, models_only: bool) -> OwnedPool {
        self.shared.add_pool(name, models_only)
    }

    /// All there are, in the order they were made
    pub fn pools(&self) -> Vec<Pool> {
        self.shared.pools().into_iter().map(|pool| Pool::new(self.shared.clone(), pool)).collect()
    }

    /// Unloads what nobody uses, in all pools. While something is loading it does nothing, because that isn't in use yet.
    pub fn unload_unused(&self) {
        if self.is_loading() {
            return;
        }
        self.shared.pools().iter().for_each(|pool| pool.unload_unused());
        self.shared.deliveries.push(Message::Wake);
    }

    /// Loads the textures that were asked for but that no loaded container had, from where the game keeps them. It begins once
    /// nothing else is loading. A second call before that is the same load.
    pub fn load_missing_textures(&self) -> Load {
        let load = self.shared.missing.lock().ask();
        self.shared.deliveries.push(Message::Wake);
        load
    }

    /// Reads a texture that is loaded again from its container, because once it is drawn its data isn't kept. This takes a while.
    pub fn read_texture(&self, handle: &Handle<TextureResource>) -> Result<Texture, ReadTextureError> {
        let source = handle.source().ok_or(ReadTextureError::NotLoaded)?;
        let options = self.shared.settings.lock().read;
        read_texture(&self.shared.project, options, &source)
    }

    /// Whether any load is running, also hidden ones
    pub fn is_loading(&self) -> bool {
        self.shared.tracker.is_busy()
    }

    /// Bytes that were read and that nobody has made resources of yet
    pub fn loading_memory(&self) -> LoadingMemory {
        self.shared.budget.memory()
    }

    /// What is to be shown of the loads
    pub fn progress(&self) -> Progress {
        self.shared.tracker.progress()
    }

    /// Calls this when the progress has changed, ten times a second at most, on the thread that calls the other listeners
    pub fn on_progress(&self, listener: impl FnMut(&Progress) + Send + 'static) {
        let listener = Mutex::new(listener);
        self.shared.tracker.listen(Arc::new(move |progress| listener.lock()(progress)));
    }

    pub(crate) fn watch_progress(&self, listener: impl Fn(&Progress) + Send + Sync + 'static) -> ProgressWatch {
        self.shared.tracker.watch(Arc::new(listener))
    }

    /// Something is loaded as a whole, such as a map, until what is returned is dropped
    #[must_use]
    pub fn session(&self, name: &str) -> Session {
        self.shared.tracker.session(name)
    }

    /// A session until a load has finished
    pub fn track(&self, name: &str, load: &Load) {
        if !load.is_finished() {
            let session = self.session(name);
            load.when_finished(move || drop(session));
        }
    }

    /// Whether something is loaded as a whole, and not only single resources
    pub fn has_session(&self) -> bool {
        self.shared.tracker.has_session()
    }

    /// Shows a category of loads as waiting until it has one
    pub fn reserve(&self, category: &str) {
        self.shared.tracker.reserve(category);
    }

    /// The loads of a category were started. It is shown as done when they have ended, also if there were none.
    pub fn mark_requested(&self, category: &str) {
        self.shared.tracker.mark_requested(category);
    }

    /// The progress of work that isn't a load, during a [`Session`]
    pub fn set_task_progress(&self, category: &str, done: usize, total: usize) {
        self.shared.tracker.set_task_progress(category, done, total);
    }
}

fn start(
    shared: &Arc<Shared>,
    name: String,
    run: impl FnOnce(&Arc<Shared>) + Send + 'static,
) -> io::Result<JoinHandle<()>> {
    let shared = shared.clone();
    thread::Builder::new().name(name).spawn(move || {
        stop_waits_on_close(&shared.is_closing);
        helps_loading();
        run(&shared);
    })
}

impl Drop for Resources {
    /// First those that make work end, then the one that finishes it: it tells all listeners, and everyone who waits
    fn drop(&mut self) {
        let shared = &self.shared;
        shared.is_closing.store(true, SeqCst);
        shared.pools().iter().for_each(|pool| pool.state.lock().start_closing());
        shared.budget.close();
        shared.to_read.close();
        shared.to_parse.close();
        shared.uploads.close();
        let threads = std::mem::take(&mut *self.threads.lock());
        let until = Instant::now() + LONGEST_END;
        let is_last = |thread: &JoinHandle<()>| thread.thread().name() == Some(DELIVER);
        let (last, mut others): (Vec<_>, Vec<_>) = threads.others.into_iter().partition(is_last);
        others.extend(threads.readers);
        end(others, until);
        shared.deliveries.close();
        end(last, until);
    }
}

/// Waits for threads, but not for ever, and not for the one that it is called on
fn end(threads: Vec<JoinHandle<()>>, until: Instant) {
    for thread in threads.into_iter().filter(|thread| thread.thread().id() != thread::current().id()) {
        while !thread.is_finished() {
            if Instant::now() >= until {
                tracing::warn!("{:?} is still at work and is left alone", thread.thread().name());
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
    }
}
