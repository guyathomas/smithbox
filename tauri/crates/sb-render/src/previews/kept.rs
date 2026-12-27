use std::collections::{HashMap, VecDeque};

/// Keeps a limited number of things, and lets the oldest go first
pub(super) struct Kept<T> {
    limit: usize,
    things: HashMap<String, T>,
    /// The oldest first
    order: VecDeque<String>,
}

impl<T> Kept<T> {
    pub fn new(limit: usize) -> Self {
        Self { limit, things: HashMap::new(), order: VecDeque::new() }
    }

    pub fn get(&self, id: &str) -> Option<&T> {
        self.things.get(id)
    }

    /// Lets the oldest go that isn't needed, if there is no room for another. False if all are needed.
    pub fn make_room(&mut self, is_needed: impl Fn(&str) -> bool) -> bool {
        if self.order.len() < self.limit {
            return true;
        }
        let Some(oldest) = self.order.iter().position(|id| !is_needed(id)) else { return false };
        let gone = self.order.remove(oldest).and_then(|id| self.things.remove(&id));
        gone.is_some()
    }

    pub fn add(&mut self, id: String, thing: T) {
        if self.things.insert(id.clone(), thing).is_none() {
            self.order.push_back(id);
        }
    }

    pub fn clear(&mut self) {
        self.things.clear();
        self.order.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::Kept;

    #[test]
    fn the_oldest_that_isnt_needed_goes() {
        let mut kept = Kept::new(3);
        for (number, id) in ["a", "b", "c"].into_iter().enumerate() {
            assert!(kept.make_room(|_| true));
            kept.add(id.to_owned(), number);
        }
        assert!(!kept.make_room(|_| true));
        assert!(kept.make_room(|id| id == "a"));
        assert_eq!([kept.get("a"), kept.get("b"), kept.get("c")], [Some(&0), None, Some(&2)]);
        kept.add("d".to_owned(), 3);
        assert!(kept.make_room(|_| false));
        assert_eq!([kept.get("a"), kept.get("d")], [None, Some(&3)]);
        kept.clear();
        assert!(kept.get("d").is_none() && kept.make_room(|_| true));
    }
}
