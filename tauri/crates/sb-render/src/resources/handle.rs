use std::marker::PhantomData;
use std::sync::Arc;

use super::delivery::Message;
use super::loaders::Source;
use super::pool_state::PoolInner;
use super::queue::Queue;
use super::slot::{Listener, Slot, Use};
use super::{AccessLevel, Resource};

/// A resource of a pool by its name, whether it is loaded or not. It stays good when the resource goes or is replaced.
/// Asking for one that isn't loaded is also how a texture gets onto the list of those that are missing.
pub struct Handle<T> {
    pub(super) slot: Arc<Slot>,
    deliveries: Arc<Queue<Message>>,
    kind: PhantomData<fn() -> T>,
}

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        Self { slot: self.slot.clone(), deliveries: self.deliveries.clone(), kind: PhantomData }
    }
}

/// Whether they are of the same resource
impl<T> PartialEq for Handle<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.slot, &other.slot)
    }
}

impl<T> Eq for Handle<T> {}

impl<T> std::fmt::Debug for Handle<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:?} {}", self.slot.kind, self.slot.name)
    }
}

/// What a listener is told
pub enum Change<T> {
    /// It is there, perhaps in place of an earlier one
    Loaded(Arc<T>),
    /// It is gone, or was replaced by one with less access than was asked for
    Unloaded,
}

impl<T: Resource> Handle<T> {
    pub(super) fn new(slot: Arc<Slot>, deliveries: &Arc<Queue<Message>>) -> Self {
        Self { slot, deliveries: deliveries.clone(), kind: PhantomData }
    }

    pub fn name(&self) -> &str {
        &self.slot.name
    }

    /// The resource, if it is loaded. Never waits for one, so it can be used while drawing.
    pub fn get(&self) -> Option<Arc<T>> {
        let resource = self.slot.state.lock().loaded.as_ref()?.resource.clone();
        resource.downcast().ok()
    }

    /// Read the resource and the file it came from under one lock. A simultaneous reload cannot
    /// replace the source between these two reads.
    pub fn with_source(&self) -> Option<(Arc<Source>, Arc<T>)> {
        let state = self.slot.state.lock();
        let loaded = state.loaded.as_ref()?;
        Some((loaded.source.clone(), loaded.resource.clone().downcast().ok()?))
    }

    pub fn is_loaded(&self) -> bool {
        self.slot.is_loaded()
    }

    pub fn access(&self) -> Option<AccessLevel> {
        self.slot.state.lock().loaded.as_ref().map(|loaded| loaded.access)
    }

    /// Where the resource came from that is loaded
    pub fn source(&self) -> Option<Arc<Source>> {
        self.slot.state.lock().loaded.as_ref().map(|loaded| loaded.source.clone())
    }

    /// Says that the resource is in use, so that it isn't unloaded before this is dropped. It can be done before it is loaded.
    /// Only [`Pool::unload_container`](super::Pool::unload_container), a reload and the end of the pool take no notice.
    #[must_use]
    pub fn acquire(&self) -> Use {
        Use::new(&self.slot)
    }

    /// How many [`Use`]s there are
    pub fn use_count(&self) -> usize {
        self.slot.state.lock().uses
    }

    /// Calls this when the resource is loaded, replaced or unloaded, from the time when it is loaded with at least this access.
    /// If it is there already, it is called for that too, soon after.
    ///
    /// All listeners are called on one thread, `resources deliver`, one after another. No lock is held, so they can do
    /// anything with the pool, but all loading waits for them: longer work belongs elsewhere.
    #[must_use]
    pub fn listen(&self, access: AccessLevel, mut listener: impl FnMut(Change<T>) + Send + 'static) -> Listener {
        let callback = move |resource: Option<Arc<_>>| match resource.map(Arc::downcast) {
            Some(Ok(resource)) => listener(Change::Loaded(resource)),
            // Not that it could be of another type
            Some(Err(_)) => {}
            None => listener(Change::Unloaded),
        };
        let (listener, entry) = Listener::new(&self.slot, access, Box::new(callback));
        self.deliveries.push(Message::Listen(entry));
        listener
    }

    /// Puts something in place of what is loaded, such as the mesh of an edited file, and tells the listeners. Nothing happens if
    /// nothing is loaded by then. It keeps the source and the uses, and gives way to a reload.
    pub fn replace(&self, resource: T) {
        self.deliveries.push(Message::Replace(self.slot.clone(), Arc::new(resource)));
    }

    pub(super) fn is_of(&self, pool: &Arc<PoolInner>) -> bool {
        std::ptr::eq(self.slot.pool.as_ptr(), Arc::as_ptr(pool))
    }
}
