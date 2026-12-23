//! The items of an effect before and after a change of structure.

use sb_fxmodel::fx_model::{FxEffect, FxState, ItemId, Place};
use sb_io::Result;
use std::collections::HashMap;

#[derive(Debug)]
pub struct Change {
    pub kind: usize,
    /// Whether there are more items, fewer, or the same.
    pub added: i32,
    /// The action with a value of another type.
    pub retyped: Option<ItemId>,
}

impl Change {
    pub fn new(kind: usize) -> Self {
        Self { kind, added: 0, retyped: None }
    }
}

/// All items, each with what a change of something else doesn't change.
#[derive(Default, PartialEq)]
pub struct Items {
    pub contents: HashMap<ItemId, String>,
    /// The kinds of the items and where they are, without the ids.
    pub shape: Vec<String>,
}

impl Items {
    pub fn add(&mut self, model: &FxEffect, place: Option<Place>, id: ItemId, content: String) {
        let place = place.unwrap();
        assert_eq!(model.kind_of(id), Some(place.kind));
        self.shape.push(format!("{:?} {} {content}", place.kind, place.index));
        assert!(self.contents.insert(id, content).is_none(), "an id is there twice");
    }

    /// The states with their exits.
    pub fn add_states(&mut self, model: &FxEffect, states: &[FxState], place: impl Fn(ItemId) -> Option<Place>) {
        for state in states {
            assert_eq!(model.state(state.id).as_ref(), Some(state));
            self.add(model, place(state.id), state.id, String::new());
            for exit in &state.transitions {
                assert_eq!(model.exit(exit.id).as_ref(), Some(exit));
                self.add(model, place(exit.id), exit.id, format!("{:?}", exit.condition));
            }
        }
    }

    /// Those that are still there are the same, and some came or went only if they should. What is removed can be left
    /// in another place.
    pub fn check(&self, after: &Self, change: &Change) {
        for (id, content) in &self.contents {
            let now = after.contents.get(id);
            assert!(now.is_none_or(|now| now == content || change.retyped == Some(*id)), "{content} became {now:?}");
        }
        let kept = self.contents.keys().filter(|id| after.contents.contains_key(id)).count();
        let (before, after) = (self.contents.len(), after.contents.len());
        match change.added {
            0 => assert_eq!((before, after), (kept, kept)),
            1 => assert!(before == kept && after > kept),
            _ => assert!(after == kept),
        }
    }
}

/// Duplicates an item. The copy has to be after it.
pub fn copy<E>(
    effect: &mut E,
    id: ItemId,
    duplicate: fn(&mut E, ItemId) -> Result<ItemId>,
    place: fn(&E, ItemId) -> Option<Place>,
) -> Result<ItemId> {
    let old = place(effect, id).unwrap();
    let copy = duplicate(effect, id)?;
    assert_eq!(place(effect, id), Some(old));
    assert_eq!(place(effect, copy), Some(Place { index: old.index + 1, ..old }));
    Ok(copy)
}
