//! One `.bhv` file, and the ids of the objects in it.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use sb_containers::DcxType;
use sb_contract::DocId;
use sb_scripts::bhv::{Bhv, State, StructD, Transition};

use super::records::BhvPlace;

/// A `.bhv` file in a binder. It is a document of its own.
///
/// Every state, transition, condition, animation record, struct C, D and DA has an id of the project
/// (tauri/docs/architecture/backend.md §4.6). It stays the same when others are added or go, and comes back when a deletion
/// is undone. The file itself, which has the preamble, goes by the number of its document.
#[derive(Debug, Clone)]
pub struct BhvFile {
    pub id: DocId,
    /// The entry in the binder.
    pub(super) entry: Entry,
    pub(super) bhv: Arc<Bhv>,
    pub(super) ids: Arc<Ids>,
    /// The entry as it was last read or saved, for the comparison with the game.
    pub(super) saved: Arc<[u8]>,
}

/// How to find an entry again, and what to write it with.
#[derive(Debug, Clone)]
pub(super) struct Entry {
    pub name: String,
    pub id: i32,
    /// Of the entries with this name, how many are before it.
    pub nth: usize,
    pub compression: DcxType,
}

impl BhvFile {
    /// The name of the entry in the binder, often with a whole path.
    pub fn key(&self) -> &str {
        &self.entry.name
    }

    /// The name without folders, such as `w315.bhv`.
    pub fn name(&self) -> &str {
        self.entry.name.rsplit(['\\', '/']).next().unwrap_or_default()
    }

    /// 7000600 is `basenormal`, 7000610 `weapon`, and those from 7000620 are the weapons.
    pub fn entry_id(&self) -> i32 {
        self.entry.id
    }

    /// Cheap to clone, for work outside of the project's lock.
    pub fn bhv(&self) -> &Arc<Bhv> {
        &self.bhv
    }

    /// The id of the object at a place.
    pub fn object(&self, place: BhvPlace) -> Option<u32> {
        let ids = &*self.ids;
        Some(match place {
            BhvPlace::File => self.id.0,
            BhvPlace::State { state } => ids.states.get(state)?.id,
            BhvPlace::Transition { state, transition } => ids.states.get(state)?.transitions.get(transition)?.id,
            BhvPlace::Condition { state, transition, condition } => {
                *ids.states.get(state)?.transitions.get(transition)?.children.get(condition)?
            }
            BhvPlace::Animation { animation } => *ids.animations.get(animation)?,
            BhvPlace::StructC { index } => *ids.struct_cs.get(index)?,
            BhvPlace::StructD { index } => ids.struct_ds.get(index)?.id,
            BhvPlace::StructDA { index, da } => *ids.struct_ds.get(index)?.children.get(da)?,
        })
    }

    /// Where an object is now. `None` when it isn't in this file, or not any more.
    pub fn place(&self, object: u32) -> Option<BhvPlace> {
        if object == self.id.0 {
            return Some(BhvPlace::File);
        }
        self.ids.places().find(|(id, _)| *id == object).map(|(_, place)| place)
    }

    /// The places of all objects by their ids, for whoever needs many of them.
    pub fn places(&self) -> HashMap<u32, BhvPlace> {
        [(self.id.0, BhvPlace::File)].into_iter().chain(self.ids.places()).collect()
    }
}

/// An object with others in it: a transition with its conditions, a struct D with its DA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ParentIds {
    pub id: u32,
    pub children: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StateIds {
    pub id: u32,
    pub transitions: Vec<ParentIds>,
}

/// The ids of the objects, at the same places as the objects in the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Ids {
    pub states: Vec<StateIds>,
    pub animations: Vec<u32>,
    pub struct_cs: Vec<u32>,
    pub struct_ds: Vec<ParentIds>,
}

impl ParentIds {
    fn new(children: usize, free: &mut Range<u32>) -> Self {
        Self { id: take(free), children: (0..children).map(|_| take(free)).collect() }
    }

    pub fn of_transition(transition: &Transition, free: &mut Range<u32>) -> Self {
        Self::new(transition.conditions.len(), free)
    }

    fn of_struct_d(item: &StructD, free: &mut Range<u32>) -> Self {
        Self::new(item.struct_das.len(), free)
    }
}

impl StateIds {
    pub fn new(state: &State, free: &mut Range<u32>) -> Self {
        let id = take(free);
        Self { id, transitions: state.transitions.iter().map(|item| ParentIds::of_transition(item, free)).collect() }
    }
}

pub(super) fn count_in_state(state: &State) -> usize {
    1 + state.transitions.iter().map(|transition| 1 + transition.conditions.len()).sum::<usize>()
}

impl Ids {
    /// How many a file needs.
    pub fn count(bhv: &Bhv) -> usize {
        let states: usize = bhv.states.iter().map(count_in_state).sum();
        let struct_ds: usize = bhv.struct_ds.iter().map(|item| 1 + item.struct_das.len()).sum();
        states + bhv.animations.len() + bhv.struct_cs.len() + struct_ds
    }

    /// `free` has to have as many as [`Ids::count`] says.
    pub fn new(bhv: &Bhv, free: &mut Range<u32>) -> Self {
        Self {
            states: bhv.states.iter().map(|state| StateIds::new(state, free)).collect(),
            animations: bhv.animations.iter().map(|_| take(free)).collect(),
            struct_cs: bhv.struct_cs.iter().map(|_| take(free)).collect(),
            struct_ds: bhv.struct_ds.iter().map(|item| ParentIds::of_struct_d(item, free)).collect(),
        }
    }

    fn places(&self) -> impl Iterator<Item = (u32, BhvPlace)> + '_ {
        let states = self.states.iter().enumerate().flat_map(|(state, item)| {
            let transitions = item.transitions.iter().enumerate().flat_map(move |(transition, item)| {
                let conditions = item.children.iter().enumerate();
                let conditions =
                    conditions.map(move |(condition, id)| (*id, BhvPlace::Condition { state, transition, condition }));
                [(item.id, BhvPlace::Transition { state, transition })].into_iter().chain(conditions)
            });
            [(item.id, BhvPlace::State { state })].into_iter().chain(transitions)
        });
        let animations = self.animations.iter().enumerate();
        let struct_cs = self.struct_cs.iter().enumerate();
        let struct_ds = self.struct_ds.iter().enumerate().flat_map(|(index, item)| {
            let das = item.children.iter().enumerate();
            let das = das.map(move |(da, id)| (*id, BhvPlace::StructDA { index, da }));
            [(item.id, BhvPlace::StructD { index })].into_iter().chain(das)
        });
        states
            .chain(animations.map(|(animation, id)| (*id, BhvPlace::Animation { animation })))
            .chain(struct_cs.map(|(index, id)| (*id, BhvPlace::StructC { index })))
            .chain(struct_ds)
    }
}

/// There are always enough: they were counted before.
fn take(free: &mut Range<u32>) -> u32 {
    free.next().unwrap_or_default()
}
