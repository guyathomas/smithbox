//! One name in a pool, with the resource that is loaded for it, if any

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Weak};

use parking_lot::Mutex;
use sb_core::app_host::crash::guarded;

use super::loaders::{AnyResource, Source};
use super::pool_state::PoolInner;
use super::{AccessLevel, Kind};

/// Only the delivery thread changes what is loaded
pub(super) struct Slot {
    pub kind: Kind,
    pub name: String,
    /// Rises with every one that its pool makes
    pub number: u64,
    pub pool: Weak<PoolInner>,
    pub state: Mutex<SlotState>,
}

#[derive(Default)]
pub(super) struct SlotState {
    pub loaded: Option<Loaded>,
    /// How many [`Use`]s there are
    pub uses: usize,
    /// The last use has gone, and it is to be unloaded for that. A load that would have loaded it again takes this back.
    pub is_unused: bool,
    listeners: Vec<Weak<ListenerEntry>>,
}

/// A resource that is in a slot
pub(super) struct Loaded {
    pub resource: AnyResource,
    pub source: Arc<Source>,
    pub access: AccessLevel,
    /// The number of the job that loaded it
    pub job: u64,
    /// Different for every resource that gets into a pool, for the listeners to tell them apart
    pub arrival: u64,
    /// Whatever is loaded next may replace it
    pub gives_way: bool,
    /// The jobs that loaded it or left it out because it was there, with the places of their containers. Those containers are no
    /// longer loaded in full when it goes.
    pub needed_by: Vec<(u32, u64)>,
    /// The SFX binders were already searched for a better copy
    pub sfx_searched: bool,
}

impl Loaded {
    pub fn is_needed_by(&mut self, sequence: u32, job: u64) {
        match self.needed_by.iter_mut().find(|(known, _)| *known == sequence) {
            Some((_, last)) => *last = job,
            None => self.needed_by.push((sequence, job)),
        }
    }
}

impl Slot {
    pub fn is_loaded(&self) -> bool {
        self.state.lock().loaded.is_some()
    }

    /// Tells the listeners what is in the slot now. On the delivery thread only, without a lock.
    pub fn tell(&self) {
        let (loaded, listeners) = {
            let state = self.state.lock();
            let loaded = state.loaded.as_ref();
            let loaded = loaded.map(|loaded| (loaded.arrival, loaded.access, loaded.resource.clone()));
            (loaded, state.listeners.clone())
        };
        for listener in listeners.iter().filter_map(Weak::upgrade) {
            listener.tell(loaded.as_ref());
        }
    }
}

/// Counts as a use of a resource for as long as it is there. When the last one goes, the resource is unloaded, once nothing is
/// being loaded: what is loaded next often needs it too.
///
/// A resource that nobody has used yet stays, until [`Resources::unload_unused`](super::Resources::unload_unused).
pub struct Use(Arc<Slot>);

impl Use {
    pub(super) fn new(slot: &Arc<Slot>) -> Self {
        let mut state = slot.state.lock();
        state.uses += 1;
        state.is_unused = false;
        Self(slot.clone())
    }
}

impl Clone for Use {
    fn clone(&self) -> Self {
        Self::new(&self.0)
    }
}

impl Drop for Use {
    fn drop(&mut self) {
        {
            let mut state = self.0.state.lock();
            if state.uses > 1 || state.loaded.is_none() {
                state.uses -= 1;
                return;
            }
        }
        match self.0.pool.upgrade() {
            Some(pool) => pool.last_use_ended(&self.0),
            None => self.0.state.lock().uses -= 1,
        }
    }
}

/// Is told what happens to a resource until it is dropped. A call that has begun on another thread by then still ends.
pub struct Listener(Arc<ListenerEntry>);

pub(super) type Loading<'a> = Option<&'a (u64, AccessLevel, AnyResource)>;

pub(super) struct ListenerEntry {
    slot: Arc<Slot>,
    access: AccessLevel,
    has_ended: AtomicBool,
    /// Only the delivery thread takes this, so nothing can wait for it
    calls: Mutex<Calls>,
}

struct Calls {
    /// Of the resource it was told of last, unless it was told that it is gone
    told: Option<u64>,
    callback: Box<dyn FnMut(Option<AnyResource>) + Send>,
}

impl Listener {
    pub(super) fn new(
        slot: &Arc<Slot>,
        access: AccessLevel,
        callback: Box<dyn FnMut(Option<AnyResource>) + Send>,
    ) -> (Self, Arc<ListenerEntry>) {
        let calls = Mutex::new(Calls { told: None, callback });
        let entry = Arc::new(ListenerEntry { slot: slot.clone(), access, has_ended: AtomicBool::new(false), calls });
        slot.state.lock().listeners.push(Arc::downgrade(&entry));
        (Self(entry.clone()), entry)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.0.has_ended.store(true, Relaxed);
        self.0.slot.state.lock().listeners.retain(|listener| !std::ptr::eq(listener.as_ptr(), &*self.0));
    }
}

impl ListenerEntry {
    /// Says what is there by now, if that is something new
    pub fn tell_first(&self) {
        let loaded = {
            let state = self.slot.state.lock();
            state.loaded.as_ref().map(|loaded| (loaded.arrival, loaded.access, loaded.resource.clone()))
        };
        self.tell(loaded.as_ref());
    }

    fn tell(&self, loaded: Loading) {
        let loaded = loaded.filter(|(_, access, _)| *access >= self.access);
        let arrival = loaded.map(|(arrival, ..)| *arrival);
        let mut calls = self.calls.lock();
        if self.has_ended.load(Relaxed) || calls.told == arrival {
            return;
        }
        calls.told = arrival;
        let resource = loaded.map(|(.., resource)| resource.clone());
        guarded(|| (calls.callback)(resource));
    }
}
