use std::collections::HashMap;
use std::hash::Hash;

use parking_lot::Mutex;
use sb_contract::Project;

/// Numbers for rows that have none of their own. A row keeps its number as long as the project is open, also while it isn't in
/// the list.
#[derive(Debug)]
pub(crate) struct RowIds<K>(Mutex<Known<K>>);

#[derive(Debug)]
struct Known<K> {
    ids: HashMap<K, u32>,
    rows: HashMap<u32, K>,
}

impl<K> Default for RowIds<K> {
    fn default() -> Self {
        Self(Mutex::new(Known { ids: HashMap::new(), rows: HashMap::new() }))
    }
}

impl<K: Clone + Eq + Hash> RowIds<K> {
    pub fn id(&self, project: &Project, key: &K) -> u32 {
        let mut known = self.0.lock();
        if let Some(id) = known.ids.get(key) {
            return *id;
        }
        let id = project.new_id();
        known.ids.insert(key.clone(), id);
        known.rows.insert(id, key.clone());
        id
    }

    pub fn of(&self, id: u32) -> Option<K> {
        self.0.lock().rows.get(&id).cloned()
    }

    pub fn retain(&self, keep: impl Fn(&K) -> bool) {
        let known = &mut *self.0.lock();
        known.ids.retain(|key, _| keep(key));
        known.rows.retain(|_, key| keep(key));
    }
}
