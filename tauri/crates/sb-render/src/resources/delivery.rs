//! The thread that puts resources into their pools, takes them out and tells the listeners. It is the only one that does, so
//! listeners hear of everything in the order in which it happens.
//!
//! The C# does this on its main thread, 4 ms in every frame. Here it holds nobody up. Work that a frame has to do for a new
//! resource must be paced by whoever draws.

use std::sync::Arc;
use std::time::Instant;

use sb_core::app_host::crash::guarded;

use super::job::{Job, Ticket};
use super::kind::Kind;
use super::loaders::AnyResource;
use super::manager::{ReadWork, Shared};
use super::missing::{Found, ToFind};
use super::pool_state::{Arrival, Outcome, PoolInner, PoolState};
use super::progress::TICK;
use super::queue::Taken;
use super::slot::{ListenerEntry, Loaded, Slot};

pub(super) enum Message {
    Arrived(Arrival, Ticket),
    /// The last ticket of a job has gone
    Ended(Arc<Job>),
    /// A listener was added, and is to know what is there
    Listen(Arc<ListenerEntry>),
    /// The container in this place of the pool was unloaded
    Unload(Arc<PoolInner>, u32),
    /// Takes the place of what is in the slot
    Replace(Arc<Slot>, AnyResource),
    /// One resource goes, whoever uses it
    Discard(Arc<PoolInner>, Kind, String),
    Close(Arc<PoolInner>),
    /// The search for missing textures is over
    Found(Found),
    /// Something else has changed that is looked after when nothing is loading, or the progress
    Wake,
}

struct Delivery<'a> {
    shared: &'a Arc<Shared>,
    arrivals: u64,
    next_tick: Instant,
}

pub(super) fn run(shared: &Arc<Shared>) {
    let mut delivery = Delivery { shared, arrivals: 0, next_tick: Instant::now() };
    loop {
        let tick = shared.tracker.is_ticking().then_some(delivery.next_tick);
        match shared.deliveries.take(0, tick) {
            // A mistake in here must not end all loading
            Taken::Item(message) => _ = guarded(|| delivery.handle(message)),
            Taken::TimedOut => {}
            Taken::Closed => break,
        }
        if !shared.is_closing() && !shared.tracker.is_busy() {
            guarded(|| delivery.look_after_idle());
        }
        if Instant::now() >= delivery.next_tick {
            shared.tracker.tick();
            delivery.next_tick = Instant::now() + TICK;
        }
    }
    for pool in shared.pools() {
        guarded(|| close(&pool));
    }
    let request = shared.missing.lock().close();
    drop(request);
    shared.tracker.forget_listeners();
}

impl Delivery<'_> {
    fn handle(&mut self, message: Message) {
        match message {
            Message::Arrived(arrival, ticket) => self.put(&ticket.job.pool, arrival),
            Message::Ended(job) => job.end(),
            Message::Listen(listener) => listener.tell_first(),
            Message::Unload(pool, sequence) => tell_of(change(&pool, |state| state.take_unloaded(sequence))),
            Message::Replace(slot, resource) => self.replace(&slot, resource),
            Message::Discard(pool, kind, name) => tell_of(change(&pool, |state| state.take_one(kind, &name))),
            Message::Close(pool) => close(&pool),
            Message::Found(found) => found.load(self.shared),
            Message::Wake => {}
        }
    }

    fn put(&mut self, pool: &Arc<PoolInner>, arrival: Arrival) {
        self.shared.tracker.set_current_file(&arrival.source.name);
        self.arrivals += 1;
        let outcome = change(pool, |state| state.register(pool, arrival, self.arrivals));
        match outcome {
            Outcome::Taken(slot, before) => {
                slot.tell();
                drop(before);
            }
            Outcome::Refused(resource) => drop(resource),
        }
    }

    fn replace(&mut self, slot: &Slot, resource: AnyResource) {
        self.arrivals += 1;
        let before = slot.state.lock().loaded.as_mut().map(|loaded| {
            loaded.arrival = self.arrivals;
            std::mem::replace(&mut loaded.resource, resource)
        });
        if before.is_some() {
            slot.tell();
        }
        drop(before);
    }

    /// Nothing is loading, so what isn't used can go, and what is still missing can be looked for
    fn look_after_idle(&self) {
        for pool in self.shared.pools() {
            tell_of(change(&pool, PoolState::take_unused));
        }
        // Not if a listener has started a load just now. It comes back here when that has ended.
        if self.shared.tracker.is_busy() {
            return;
        }
        let request = self.shared.missing.lock().next.take();
        if let Some(request) = request {
            let busy = self.shared.tracker.busy();
            self.shared.to_read.push(ReadWork::Find(ToFind { request, busy }));
        }
    }
}

fn change<R>(pool: &PoolInner, change: impl FnOnce(&mut PoolState) -> R) -> R {
    change(&mut pool.state.lock())
}

/// Tells the listeners of what was taken out, and then drops it
fn tell_of(taken: Vec<(Arc<Slot>, Loaded)>) {
    for (slot, loaded) in taken {
        slot.tell();
        drop(loaded);
    }
}

fn close(pool: &Arc<PoolInner>) {
    tell_of(change(pool, PoolState::close));
}
