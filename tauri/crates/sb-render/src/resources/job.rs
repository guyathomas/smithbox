use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;

use parking_lot::Mutex;

use super::delivery::Message;
use super::load::Finisher;
use super::pool_state::PoolInner;
use super::progress::{Busy, Counter};
use super::queue::Queue;
use super::{Container, LoadOptions};

/// The load of one container
pub(super) struct Job {
    pub pool: Arc<PoolInner>,
    pub container: Container,
    pub sequence: u32,
    pub number: u64,
    pub options: LoadOptions,
    /// Whether the container was read to its end. Not when it couldn't be opened, or the load was given up.
    pub was_read: AtomicBool,
    pub counter: Counter,
    /// Until the end of the job
    pub ending: Mutex<Option<(Busy, Finisher)>>,
    pub deliveries: Arc<Queue<Message>>,
    pub tickets: AtomicUsize,
}

impl Job {
    /// Whether what it loads is wanted no more
    pub fn is_given_up(&self) -> bool {
        self.pool.state.lock().is_given_up(self.sequence, self.number)
    }

    /// Called once, by the delivery thread, when everything of it is in the pool
    pub fn end(&self) {
        let was_read = self.was_read.load(SeqCst) && !matches!(self.container, Container::Memory(_));
        self.pool.state.lock().finish(self.sequence, self.number, was_read);
        self.counter.end();
        let ending = self.ending.lock().take();
        if let Some((busy, finisher)) = ending {
            // In this order, so that whoever waited for the load finds that nothing is loading
            drop(busy);
            drop(finisher);
        }
    }
}

/// A part of a job that isn't done. With the last one the job ends, whatever became of the parts: also a panic drops it.
pub(super) struct Ticket {
    pub job: Arc<Job>,
    is_resource: bool,
}

impl Ticket {
    pub fn for_container(job: Job) -> Self {
        let job = Arc::new(job);
        job.tickets.fetch_add(1, SeqCst);
        Self { job, is_resource: false }
    }

    /// For something in the container. Only while the container has its ticket.
    pub fn for_resource(&self) -> Self {
        self.job.tickets.fetch_add(1, SeqCst);
        self.job.counter.found_resource();
        Self { job: self.job.clone(), is_resource: true }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        match self.is_resource {
            true => self.job.counter.resource_done(),
            false => self.job.counter.container_read(),
        }
        if self.job.tickets.fetch_sub(1, SeqCst) == 1 {
            self.job.deliveries.push(Message::Ended(self.job.clone()));
        }
    }
}
