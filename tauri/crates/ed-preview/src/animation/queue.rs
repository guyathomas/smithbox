//! Register a batch before loading any of its clips. A click or a stop can cancel just one
//! member even when it is still behind a long queue of map idles.
use std::collections::HashMap;
use std::sync::{Arc, Weak};

pub struct Ticket {
    token: Arc<()>,
    pub(super) selection: Option<u32>,
}

#[derive(Default)]
pub(super) struct Queue {
    current: HashMap<u32, Weak<()>>,
}

impl Queue {
    pub fn enqueue(&mut self, ids: impl IntoIterator<Item = u32>, selection: Option<u32>) -> Ticket {
        let token = Arc::new(());
        self.current.retain(|_, value| value.strong_count() > 0);
        self.current.extend(ids.into_iter().map(|id| (id, Arc::downgrade(&token))));
        Ticket { token, selection }
    }

    pub fn reserve(&mut self, target: u32) -> Option<Ticket> {
        if self.current.get(&target).is_some_and(|token| token.strong_count() > 0) {
            return None;
        }
        Some(self.enqueue([target], None))
    }
    pub fn stop(&mut self, target: Option<u32>) {
        if let Some(id) = target {
            self.current.remove(&id);
        } else {
            self.current.clear();
        }
    }

    pub fn pending(&self, ticket: &Ticket, id: u32, selection: u32) -> bool {
        ticket.selection.is_none_or(|requested| requested == selection)
            && self.current.get(&id).is_some_and(|value| value.ptr_eq(&Arc::downgrade(&ticket.token)))
    }
}

#[test]
fn manual_requests_and_stop_invalidate_pending_idles() {
    let mut queue = Queue::default();
    let idle = queue.enqueue([12, 25, 37], None);
    assert!(queue.pending(&idle, 25, 1));
    let manual = queue.enqueue([25], Some(1));
    assert!(!queue.pending(&idle, 25, 1));
    assert!(queue.pending(&manual, 25, 1));
    assert!(!queue.pending(&manual, 25, 2));
    assert!(queue.pending(&idle, 12, 2));
    queue.stop(Some(12));
    assert!(!queue.pending(&idle, 12, 2));
    assert!(queue.pending(&idle, 37, 2));
    let newest = queue.enqueue([25], Some(2));
    queue.stop(None);
    assert!(!queue.pending(&newest, 25, 2));
    assert!(!queue.pending(&idle, 37, 2));
}
