use std::collections::HashMap;
use std::sync::LazyLock;

use parking_lot::RwLock;
use sb_fields::{TypeDesc, TypeRef};

/// Something that is worked out from the fields of a type, once for each. What is in it should be cheap to clone.
pub(crate) struct PerType<T> {
    make: fn(&TypeDesc) -> T,
    /// By where the description is in memory, which never changes.
    known: LazyLock<RwLock<HashMap<usize, T>>>,
}

impl<T: Clone> PerType<T> {
    pub const fn new(make: fn(&TypeDesc) -> T) -> Self {
        Self { make, known: LazyLock::new(RwLock::default) }
    }

    pub fn of(&self, ty: &TypeRef) -> T {
        let TypeRef::Static(desc) = ty else { return (self.make)(ty) };
        let key = std::ptr::from_ref(*desc).addr();
        if let Some(known) = self.known.read().get(&key) {
            return known.clone();
        }
        let made = (self.make)(ty);
        self.known.write().insert(key, made.clone());
        made
    }
}
