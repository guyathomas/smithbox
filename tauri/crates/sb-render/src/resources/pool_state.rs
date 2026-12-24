//! The state of a pool: which resources it has and which containers they came from. The rules of `ResourcePool.cs` on what is
//! loaded, joined and replaced are all here.
//!
//! The lock of a pool may be held while that of a slot, a queue or the tracker is taken, and never the other way around.
//! Nothing is called or dropped under it that could need a lock.

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;

use super::delivery::Message;
use super::load::Load;
use super::loaders::{AnyResource, Source};
use super::missing::Tried;
use super::queue::Queue;
use super::slot::{Loaded, Slot};
use super::{AccessLevel, Container, Kind, Kinds, LoadOptions};

pub(super) struct PoolInner {
    pub name: String,
    pub is_models_only: bool,
    pub state: Mutex<PoolState>,
    pub tried: Mutex<Tried>,
    deliveries: Arc<Queue<Message>>,
}

#[derive(Default)]
pub(super) struct PoolState {
    /// By kind and name
    slots: [HashMap<String, Arc<Slot>>; Kind::COUNT],
    slots_made: u64,
    /// So many slots there may be before those that nobody has are looked for
    slots_expected: usize,
    /// The place of each container. It keeps it when it is loaded again.
    sequences: HashMap<Container, u32>,
    containers: Vec<Known>,
    /// Jobs are numbered in the order they were asked for
    pub jobs: u64,
    unused: Vec<Arc<Slot>>,
    is_closed: bool,
}

/// A container that was loaded, or is about to be
#[derive(Default)]
struct Known {
    /// What of it is loaded in full
    complete: Option<(Kinds, AccessLevel)>,
    running: Vec<Running>,
    /// What this job and those before it have loaded of it, or will, is to go
    unloaded_up_to: u64,
}

struct Running {
    job: u64,
    options: LoadOptions,
    load: Load,
    /// Something that it relied on has gone
    misses_something: bool,
}

pub(super) enum Start {
    /// All of it is there
    Loaded,
    /// This load will do
    Joined(Load),
    New {
        sequence: u32,
        job: u64,
    },
}

/// A resource that was just loaded
pub(super) struct Arrival {
    pub kind: Kind,
    pub resource: AnyResource,
    pub source: Arc<Source>,
    pub access: AccessLevel,
    pub job: u64,
    pub is_reload: bool,
}

/// What came of an [`Arrival`]
pub(super) enum Outcome {
    /// It is in this slot, in place of another if there was one
    Taken(Arc<Slot>, Option<Loaded>),
    /// Something better was there, or nobody wants it any more
    Refused(AnyResource),
}

impl PoolInner {
    pub fn new(name: &str, is_models_only: bool, deliveries: Arc<Queue<Message>>) -> Arc<Self> {
        let (state, tried) = Default::default();
        Arc::new(Self { name: name.to_owned(), is_models_only, state, tried, deliveries })
    }

    pub fn slot(self: &Arc<Self>, kind: Kind, name: &str) -> Arc<Slot> {
        self.state.lock().slot(self, kind, name)
    }

    /// Those that are loaded, or that someone has asked for, in the order they were made
    pub fn slots(&self, kind: Kind) -> Vec<Arc<Slot>> {
        let is_there = |slot: &&Arc<Slot>| Arc::strong_count(slot) > 1 || slot.is_loaded();
        let mut slots: Vec<_> = self.state.lock().slots[kind as usize].values().filter(is_there).cloned().collect();
        slots.sort_by_key(|slot| slot.number);
        slots
    }

    pub fn last_use_ended(&self, slot: &Arc<Slot>) {
        let mut pool = self.state.lock();
        let mut state = slot.state.lock();
        state.uses -= 1;
        if state.uses > 0 || state.loaded.is_none() || state.is_unused {
            return;
        }
        state.is_unused = true;
        drop(state);
        pool.unused.push(slot.clone());
        drop(pool);
        self.deliveries.push(Message::Wake);
    }

    pub fn release_priority<'a>(&self, slots: impl Iterator<Item = &'a Arc<Slot>>) {
        let _pool = self.state.lock();
        for slot in slots {
            if let Some(loaded) = &mut slot.state.lock().loaded {
                loaded.gives_way = true;
            }
        }
    }

    /// As if everything that nobody uses had been used until now
    pub fn unload_unused(&self) {
        let mut pool = self.state.lock();
        let pool = &mut *pool;
        for slot in pool.slots.iter().flat_map(HashMap::values) {
            let mut state = slot.state.lock();
            if state.loaded.is_some() && state.uses == 0 && !state.is_unused {
                state.is_unused = true;
                pool.unused.push(slot.clone());
            }
        }
    }
}

impl PoolState {
    fn slot(&mut self, pool: &Arc<PoolInner>, kind: Kind, name: &str) -> Arc<Slot> {
        if let Some(slot) = self.slots[kind as usize].get(name) {
            return slot.clone();
        }
        self.slots_made += 1;
        let slot = Arc::new(Slot {
            kind,
            name: name.to_owned(),
            number: self.slots_made,
            pool: Arc::downgrade(pool),
            state: Mutex::default(),
        });
        if !self.is_closed {
            self.forget_slots();
            self.slots[kind as usize].insert(name.to_owned(), slot.clone());
        }
        slot
    }

    /// Drops the slots that have nothing and that nobody has, now and then, because it looks at all of them
    fn forget_slots(&mut self) {
        let count = |slots: &[HashMap<_, _>]| slots.iter().map(HashMap::len).sum::<usize>();
        if count(&self.slots) < self.slots_expected {
            return;
        }
        for slots in &mut self.slots {
            slots.retain(|_, slot| Arc::strong_count(slot) > 1 || slot.is_loaded());
        }
        self.slots_expected = (count(&self.slots) * 2).max(1000);
    }

    /// Finds out whether a container has to be loaded, and gives it its place if so. [`PoolState::run`] must follow then,
    /// before the lock is released.
    pub fn start(&mut self, container: &Container, options: &LoadOptions) -> Option<Start> {
        if self.is_closed {
            return None;
        }
        let sequence = match self.sequences.get(container) {
            Some(sequence) => *sequence,
            None => {
                let sequence = self.containers.len() as u32;
                self.containers.push(Known::default());
                self.sequences.insert(container.clone(), sequence);
                sequence
            }
        };
        let is_memory = matches!(container, Container::Memory(_));
        if !options.reload && !is_memory {
            let known = &self.containers[sequence as usize];
            // The C# joins any load of the same file, also one of other names, which then never come
            let covers = |running: &&Running| !running.misses_something && running.options.cover(options);
            if let Some(running) = known.running.iter().find(covers) {
                return Some(Start::Joined(running.load.clone()));
            }
            let is_complete =
                |(kinds, access): (Kinds, AccessLevel)| kinds.contains_all(options.kinds) && access >= options.access;
            // With names it is loaded again, and what is there is left out: the C# does so too
            if options.only.is_none() && known.complete.is_some_and(is_complete) {
                self.keep(sequence);
                return Some(Start::Loaded);
            }
        }
        self.jobs += 1;
        Some(Start::New { sequence, job: self.jobs })
    }

    pub fn run(&mut self, sequence: u32, job: u64, options: &LoadOptions, load: &Load) {
        let running = Running { job, options: options.clone(), load: load.clone(), misses_something: false };
        self.containers[sequence as usize].running.push(running);
    }

    /// What is about to be unloaded because nobody uses it stays if this container has it: someone has asked for that again
    fn keep(&mut self, sequence: u32) {
        self.unused.retain(|slot| {
            let mut state = slot.state.lock();
            let is_needed = |loaded: &Loaded| loaded.needed_by.iter().any(|(known, _)| *known == sequence);
            state.is_unused &= !state.loaded.as_ref().is_some_and(is_needed);
            state.is_unused
        });
    }

    /// Whether what is loaded for a name serves someone who wants this access. It then isn't unloaded just now.
    pub fn is_loaded(&mut self, kind: Kind, name: &str, access: AccessLevel) -> bool {
        let Some(slot) = self.slots[kind as usize].get(name) else { return false };
        let mut state = slot.state.lock();
        let serves = |loaded: &Loaded| loaded.access >= access && !self.is_going(loaded);
        let is_loaded = state.loaded.as_ref().is_some_and(serves);
        state.is_unused &= !is_loaded;
        is_loaded
    }

    /// Whether something in a container has to be loaded: not if it is there from a container with a lower place, or from
    /// earlier in this one
    pub fn should_load(&mut self, kind: Kind, source: &Source, job: u64, options: &LoadOptions) -> bool {
        if options.reload {
            return true;
        }
        let Some(slot) = self.slots[kind as usize].get(&source.name) else { return true };
        let mut state = slot.state.lock();
        let state = &mut *state;
        let Some(loaded) = &mut state.loaded else { return true };
        if loaded.gives_way
            || loaded.source.order > source.order
            || loaded.access < options.access
            || self.is_going(loaded)
        {
            return true;
        }
        loaded.is_needed_by(source.sequence(), job);
        state.is_unused = false;
        false
    }

    /// Whether its container is about to be unloaded
    fn is_going(&self, loaded: &Loaded) -> bool {
        loaded.job <= self.containers[loaded.source.sequence() as usize].unloaded_up_to
    }

    /// Puts something that was loaded into its slot, if nothing better is there
    pub fn register(&mut self, pool: &Arc<PoolInner>, arrival: Arrival, number: u64) -> Outcome {
        let Arrival { kind, resource, source, access, job, is_reload } = arrival;
        let sequence = source.sequence();
        if self.is_closed || job <= self.containers[sequence as usize].unloaded_up_to {
            return Outcome::Refused(resource);
        }
        let slot = self.slot(pool, kind, &source.name);
        let mut state = slot.state.lock();
        if let Some(there) = &mut state.loaded {
            if !self.is_going(there) && !is_better(there, &source, access, job, is_reload) {
                there.is_needed_by(sequence, job);
                return Outcome::Refused(resource);
            }
        }
        state.is_unused = false;
        let mut needed_by = vec![(sequence, job)];
        if let Some(there) = &state.loaded {
            if access >= there.access {
                // The others still have what they relied on
                needed_by.extend(there.needed_by.iter().filter(|(known, _)| *known != sequence));
            } else {
                self.forget_complete(there);
            }
        }
        let loaded =
            Loaded { resource, source, access, job, arrival: number, gives_way: false, needed_by, sfx_searched: false };
        let before = state.loaded.replace(loaded);
        drop(state);
        Outcome::Taken(slot, before)
    }

    /// The containers that a resource was needed by are no longer loaded in full
    fn forget_complete(&mut self, gone: &Loaded) {
        for (sequence, job) in &gone.needed_by {
            let known = &mut self.containers[*sequence as usize];
            known.complete = None;
            for running in known.running.iter_mut().filter(|running| running.job == *job) {
                running.misses_something = true;
            }
        }
    }

    /// Takes out what nobody uses. Loads that have begun meanwhile have taken back what they need of it.
    pub fn take_unused(&mut self) -> Vec<(Arc<Slot>, Loaded)> {
        let unused = std::mem::take(&mut self.unused);
        self.take_out(unused, |state| std::mem::take(&mut state.is_unused) && state.uses == 0)
    }

    pub fn take_one(&mut self, kind: Kind, name: &str) -> Vec<(Arc<Slot>, Loaded)> {
        let slot = self.slots[kind as usize].get(name).cloned();
        self.take_out(slot.into_iter().collect(), |_| true)
    }

    fn take_out(
        &mut self,
        slots: Vec<Arc<Slot>>,
        goes: impl Fn(&mut super::slot::SlotState) -> bool,
    ) -> Vec<(Arc<Slot>, Loaded)> {
        let mut taken = Vec::new();
        for slot in slots {
            let mut state = slot.state.lock();
            if goes(&mut state) {
                if let Some(loaded) = state.loaded.take() {
                    self.forget_complete(&loaded);
                    drop(state);
                    taken.push((slot, loaded));
                }
            }
        }
        taken
    }

    pub fn is_complete(&self, container: &Container) -> bool {
        self.sequences.get(container).is_some_and(|sequence| self.containers[*sequence as usize].complete.is_some())
    }

    /// From now on nothing counts that was loaded from the container, or is being loaded. [`PoolState::take_unloaded`] then
    /// takes it out.
    pub fn unload(&mut self, container: &Container) -> Option<u32> {
        let sequence = *self.sequences.get(container)?;
        let known = &mut self.containers[sequence as usize];
        known.complete = None;
        known.unloaded_up_to = self.jobs;
        known.running.iter_mut().for_each(|running| running.misses_something = true);
        Some(sequence)
    }

    pub fn take_unloaded(&mut self, sequence: u32) -> Vec<(Arc<Slot>, Loaded)> {
        let up_to = self.containers[sequence as usize].unloaded_up_to;
        self.take_out(self.all_slots(), |state| {
            state.loaded.as_ref().is_some_and(|there| there.source.sequence() == sequence && there.job <= up_to)
        })
    }

    fn all_slots(&self) -> Vec<Arc<Slot>> {
        self.slots.iter().flat_map(HashMap::values).cloned().collect()
    }

    /// The end of a load. `is_complete` says that it went through all of the container.
    pub fn finish(&mut self, sequence: u32, job: u64, is_complete: bool) {
        let known = &mut self.containers[sequence as usize];
        let Some(at) = known.running.iter().position(|running| running.job == job) else { return };
        let Running { options, misses_something, .. } = known.running.swap_remove(at);
        if is_complete && !misses_something && options.only.is_none() {
            let does_all_of = |(kinds, access): &(Kinds, AccessLevel)| {
                options.kinds.contains_all(*kinds) && options.access >= *access
            };
            let (kinds, access) =
                known.complete.filter(|done| !does_all_of(done)).unwrap_or((Kinds::NONE, options.access));
            known.complete = Some((kinds | options.kinds, access.min(options.access)));
        }
    }

    /// Whether a job can stop, because what it loads is wanted no more
    pub fn is_given_up(&self, sequence: u32, job: u64) -> bool {
        self.is_closed || job <= self.containers[sequence as usize].unloaded_up_to
    }

    /// Nothing gets in any more. What is there is returned.
    pub fn close(&mut self) -> Vec<(Arc<Slot>, Loaded)> {
        self.is_closed = true;
        let taken = self.take_out(self.all_slots(), |_| true);
        self.slots.iter_mut().for_each(HashMap::clear);
        self.unused.clear();
        taken
    }

    pub fn start_closing(&mut self) {
        self.is_closed = true;
    }
}

/// Whether a new resource replaces the one that is there. In the C# the lower place in the order wins, also of two loads of the
/// same container. Then an older load can undo a reload, and a reload brings nothing if the file has a new entry before it.
fn is_better(there: &Loaded, source: &Source, access: AccessLevel, job: u64, is_reload: bool) -> bool {
    if there.gives_way {
        return true;
    }
    if there.source.sequence() == source.sequence() && there.job != job {
        let is_newer = job > there.job;
        if is_reload || !is_newer {
            return is_newer;
        }
    }
    source.order < there.source.order || (source.order == there.source.order && access > there.access)
}
