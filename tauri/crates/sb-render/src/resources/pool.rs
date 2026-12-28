use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_project::locators::resource_name::normalize;
use sb_project::locators::ResourceDescriptor;
use sb_project::project_model::ProjectModel;

use super::delivery::Message;
use super::job::{Job, Ticket};
use super::load::Load;
use super::manager::{ReadWork, Shared};
use super::pool_state::{PoolInner, Start};
use super::read::ToRead;
use super::{AccessLevel, Container, Handle, Kind, LoadOptions, Names, Resource};

/// A set of resources by name. What needs its own names has its own pool, such as each map that is looked at.
///
/// Of two resources with one name, the one from the container that was loaded first stays. This is a reference to the pool
/// that is cheap to clone. Without its [`OwnedPool`], nothing can be loaded into it any more.
#[derive(Clone)]
pub struct Pool {
    shared: Arc<Shared>,
    pub(super) inner: Arc<PoolInner>,
}

/// What [`Pool::entries`] says of a resource
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolEntry {
    pub kind: Kind,
    pub name: String,
    /// `None` while it isn't loaded
    pub access: Option<AccessLevel>,
    /// How many [`Use`](super::Use)s there are
    pub uses: usize,
}

/// A pool of one's own: [`Resources::new_pool`](super::Resources::new_pool). When this is dropped, what is in it is unloaded and its
/// loads stop.
pub struct OwnedPool(Pool);

impl Pool {
    pub(super) fn new(shared: Arc<Shared>, inner: Arc<PoolInner>) -> Self {
        Self { shared, inner }
    }

    pub fn name(&self) -> &str {
        &self.inner.name
    }

    pub(crate) fn loaded_model(&self, name: &str, bytes: usize) {
        if let Some(observe) = self.shared.consumption.get() {
            observe(Kind::Model, name, bytes);
        }
    }

    /// Whether only the shapes of models are of interest here: they are not to ask for their textures
    pub fn is_models_only(&self) -> bool {
        self.inner.is_models_only
    }

    pub fn project(&self) -> &ProjectModel {
        &self.shared.project
    }

    /// The resource with this name, which may be a path or a file name too. It need not be there.
    pub fn find<T: Resource>(&self, name: &str) -> Handle<T> {
        Handle::new(self.inner.slot(T::KIND, &normalize(name)), &self.shared.deliveries)
    }

    /// Whether it is there with at least this access
    pub fn is_loaded<T: Resource>(&self, name: &str, access: AccessLevel) -> bool {
        self.inner.state.lock().is_loaded(T::KIND, &normalize(name), access)
    }

    /// All that are loaded or that someone has asked for
    pub fn handles<T: Resource>(&self) -> Vec<Handle<T>> {
        let slots = self.inner.slots(T::KIND).into_iter();
        slots.map(|slot| Handle::new(slot, &self.shared.deliveries)).collect()
    }

    /// All of every kind that are loaded or that someone has asked for, to look at
    pub fn entries(&self) -> Vec<PoolEntry> {
        let slots = Kind::ALL.into_iter().flat_map(|kind| self.inner.slots(kind));
        slots
            .map(|slot| {
                let state = slot.state.lock();
                let access = state.loaded.as_ref().map(|loaded| loaded.access);
                PoolEntry { kind: slot.kind, name: slot.name.clone(), access, uses: state.uses }
            })
            .collect()
    }

    /// Unloads one resource, also when it is in use. Those who use it are told. C#: `Release(true)` of a handle.
    pub fn unload(&self, kind: Kind, name: &str) {
        self.shared.deliveries.push(Message::Discard(self.inner.clone(), kind, normalize(name)));
    }

    /// The names of those that someone has asked for and still has a [`Handle`] of, but that aren't loaded. After a load of models
    /// these are the textures that they still need.
    pub fn requested<T: Resource>(&self) -> HashSet<String> {
        let slots = self.inner.slots(T::KIND);
        slots.iter().filter(|slot| !slot.is_loaded()).map(|slot| slot.name.clone()).collect()
    }

    /// Loads what is in a container: a binder with all in it, a TPF or a file with one resource. What is there already is left
    /// out. A load of the same that is running is joined.
    pub fn load_container(&self, container: impl Into<Container>, options: &LoadOptions) -> Load {
        self.load([(container.into(), None)], options)
    }

    /// Loads several. Of resources with the same name, that of the first container wins.
    pub fn load_containers<C: Into<Container>>(
        &self,
        containers: impl IntoIterator<Item = C>,
        options: &LoadOptions,
    ) -> Load {
        self.load(containers.into_iter().map(|container| (container.into(), None)), options)
    }

    /// Loads a container that is only in memory. The extension of the name says what it is, as in `c1234.chrbnd.dcx`.
    pub fn load_data(&self, name: &str, bytes: Vec<u8>, options: &LoadOptions) -> Load {
        self.load([(Container::Memory(name.to_owned()), Some(bytes))], options)
    }

    fn load(&self, containers: impl IntoIterator<Item = (Container, Option<Vec<u8>>)>, options: &LoadOptions) -> Load {
        let mut loads = Vec::new();
        for (container, bytes) in containers {
            // Before the pool is looked at, so that nothing is unloaded that this counts on
            let busy = self.shared.tracker.busy();
            let mut state = self.inner.state.lock();
            let (sequence, number) = match state.start(&container, options) {
                None | Some(Start::Loaded) => continue,
                Some(Start::Joined(load)) => {
                    loads.push(load);
                    continue;
                }
                Some(Start::New { sequence, job }) => (sequence, job),
            };
            let (load, finisher) = Load::start();
            state.run(sequence, number, options, &load);
            drop(state);
            loads.push(load);
            let default_name = || format!("{}: {container}", self.name());
            let name = options.job.clone().unwrap_or_else(default_name);
            let job = Job {
                pool: self.inner.clone(),
                container,
                sequence,
                number,
                options: options.clone(),
                was_read: false.into(),
                counter: self.shared.tracker.counter(&name, options.hidden),
                ending: Mutex::new(Some((busy, finisher))),
                deliveries: self.shared.deliveries.clone(),
                tickets: 0.into(),
            };
            self.shared.to_read.push(ReadWork::Container(ToRead { ticket: Ticket::for_container(job), bytes }));
        }
        match loads.len() {
            1 => loads.remove(0),
            _ => Load::all(loads),
        }
    }

    /// Loads the container that an asset is in, unless the asset is there. Finished at once if the asset has no container.
    pub fn load_asset<T: Resource>(&self, asset: &ResourceDescriptor, options: &LoadOptions) -> Load {
        if asset.virtual_path.is_some() && self.is_loaded::<T>(&asset.name(), options.access) {
            return Load::finished();
        }
        self.load_containers(asset.container(self.project()), options)
    }

    /// Loads the containers of several assets, each only once. With `only_listed` nothing else is loaded from them.
    pub fn load_assets<'a>(
        &self,
        assets: impl IntoIterator<Item = &'a ResourceDescriptor>,
        options: &LoadOptions,
        only_listed: bool,
    ) -> Load {
        let mut containers = Vec::new();
        let mut names: HashMap<_, Vec<_>> = HashMap::new();
        for asset in assets {
            let Some(container) = asset.container(self.project()) else { continue };
            let listed = names.entry(container.clone()).or_default();
            if listed.is_empty() {
                containers.push(container);
            }
            listed.push(asset.name());
        }
        if !only_listed {
            return self.load_containers(containers, options);
        }
        Load::all(containers.into_iter().map(|container| {
            let only = names.get(&container).map(Names::from_iter);
            self.load_container(container, &LoadOptions { only, ..options.clone() })
        }))
    }

    /// Whether all of a container was loaded, and nothing of it has gone since. Not for one of which only some names were
    /// loaded, nor for one from memory.
    pub fn is_container_loaded(&self, container: impl Into<Container>) -> bool {
        self.inner.state.lock().is_complete(&container.into())
    }

    /// Unloads what came from a container, also what is in use, and what a load of it that is running still brings. A load that is
    /// started after this isn't affected.
    pub fn unload_container(&self, container: impl Into<Container>) {
        let sequence = self.inner.state.lock().unload(&container.into());
        if let Some(sequence) = sequence {
            self.shared.deliveries.push(Message::Unload(self.inner.clone(), sequence));
        }
    }

    /// Lets what is loaded next replace these, also from a container that was loaded after theirs. A reload of the same
    /// container doesn't need it.
    pub fn release_priority<T: Resource>(&self, handles: &[Handle<T>]) {
        let handles = handles.iter().filter(|handle| handle.is_of(&self.inner));
        self.inner.release_priority(handles.map(|handle| &handle.slot));
    }

    pub(super) fn close(&self) {
        self.inner.state.lock().start_closing();
        self.shared.forget_pool(&self.inner);
        self.shared.deliveries.push(Message::Close(self.inner.clone()));
    }
}

impl OwnedPool {
    pub(super) fn new(pool: Pool) -> Self {
        Self(pool)
    }
}

impl Deref for OwnedPool {
    type Target = Pool;

    fn deref(&self) -> &Pool {
        &self.0
    }
}

impl Drop for OwnedPool {
    fn drop(&mut self) {
        self.0.close();
    }
}
