use std::cell::OnceCell;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::behavior_core::Behavior;
use crate::doc_model::Place;

/// Finds an object again in a file that is read anew. Most have no name of their own, so its number is needed too. It is another
/// one after an edit that adds or removes such an object before it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct ObjectLocator {
    /// `hkbStateMachine`, `StateInfo`.
    pub class: String,
    /// Its `m_name`, or nothing.
    pub name: String,
    /// Which one it is of those with this class and name, in the order of [`Symbols::objects`](super::super::Symbols::objects).
    pub ordinal: i32,
}

impl ObjectLocator {
    pub fn find(&self, behavior: &Behavior) -> Option<Place> {
        let ordinal = usize::try_from(self.ordinal).ok()?;
        let is_one = |place: &&Place| kind(behavior, place) == (&*self.class, &*self.name);
        behavior.symbols.objects().iter().filter(is_one).nth(ordinal).cloned()
    }
}

fn kind<'a>(behavior: &Behavior<'a>, place: &Place) -> (&'static str, &'a str) {
    (behavior.class_name(place), behavior.text(place, "name"))
}

/// Makes the locators of a file's objects. The first one takes a walk through the whole file.
#[derive(Debug)]
pub struct Locators<'a> {
    behavior: Behavior<'a>,
    ordinals: OnceCell<HashMap<&'a Place, i32>>,
}

impl<'a> Locators<'a> {
    pub fn new(behavior: Behavior<'a>) -> Self {
        Self { behavior, ordinals: OnceCell::new() }
    }

    /// `None` when the file has no such object.
    pub fn get(&self, object: &Place) -> Option<ObjectLocator> {
        let ordinals = self.ordinals.get_or_init(|| {
            let mut counts: HashMap<_, i32> = HashMap::new();
            let count = |object: &'a Place| {
                let count = counts.entry(kind(&self.behavior, object)).or_default();
                *count += 1;
                (object, *count - 1)
            };
            self.behavior.symbols.objects().iter().map(count).collect()
        });
        let ordinal = *ordinals.get(object)?;
        let (class, name) = kind(&self.behavior, object);
        Some(ObjectLocator { class: class.to_owned(), name: name.to_owned(), ordinal })
    }
}
