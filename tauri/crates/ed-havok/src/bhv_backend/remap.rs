//! Keeps the known indices right when states or animation records move or go (`BhvIndexRemap.cs`). An index in data that
//! nobody decoded yet stays as it is, which the user is told before a deletion.

use sb_scripts::bhv::Bhv;

use super::layout::{body_animation_slots, preamble_state_slots, read_i16};
use super::records::{data, data_mut, BhvPlace, BhvRecordKind};

/// What happened to a list of states or animation records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renumber {
    /// One was put in at this index.
    Inserted(usize),
    Deleted(usize),
    Moved {
        from: usize,
        to: usize,
    },
}

impl Renumber {
    /// The new index of what was at `index`. `None` when it is gone.
    pub fn map(self, index: usize) -> Option<usize> {
        match self {
            Self::Inserted(at) => Some(if index >= at { index + 1 } else { index }),
            Self::Deleted(at) if index == at => None,
            Self::Deleted(at) => Some(if index > at { index - 1 } else { index }),
            Self::Moved { from, to } if index == from => Some(to),
            Self::Moved { from, to } if index > from && index <= to => Some(index - 1),
            Self::Moved { from, to } if index >= to && index < from => Some(index + 1),
            Self::Moved { .. } => Some(index),
        }
    }
}

/// An index that gets another value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefChange {
    pub place: BhvPlace,
    pub slot: RefSlot,
    pub to: i32,
}

/// Where an object has an index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefSlot {
    /// The target of a transition.
    Target,
    /// An offset in the preamble or in the body of a state.
    Record(usize),
}

impl RefChange {
    /// Changes places with what is in the file. `None` when the object isn't there.
    pub fn swap(&mut self, bhv: &mut Bhv) -> Option<()> {
        match self.slot {
            RefSlot::Target => {
                std::mem::swap(&mut self.place.transition_mut(bhv)?.target_state_index, &mut self.to);
            }
            RefSlot::Record(offset) => {
                let bytes = data_mut(bhv, record_of(self.place), self.place)?;
                let slot = bytes.get_mut(offset..)?.first_chunk_mut()?;
                let old = i16::from_le_bytes(*slot);
                *slot = i16::try_from(self.to).ok()?.to_le_bytes();
                self.to = old.into();
            }
        }
        Some(())
    }
}

fn record_of(place: BhvPlace) -> BhvRecordKind {
    match place {
        BhvPlace::File => BhvRecordKind::Preamble,
        _ => BhvRecordKind::StateBody,
    }
}

/// What has to change in a file after its states or animation records were renumbered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Remap {
    /// The transitions to a state that is gone, in the order of the file. They have to be removed.
    pub gone: Vec<BhvPlace>,
    /// By the places the objects have before that.
    pub changes: Vec<RefChange>,
}

impl Remap {
    pub fn of_states(bhv: &Bhv, by: Renumber) -> Self {
        let mut remap = Self::default();
        for (state, item) in bhv.states.iter().enumerate() {
            for (transition, item) in item.transitions.iter().enumerate() {
                let place = BhvPlace::Transition { state, transition };
                // One that leads nowhere stays, so that the user finds it with the Problems tool. C# removes it
                let Ok(old) = usize::try_from(item.target_state_index) else { continue };
                match by.map(old) {
                    None => remap.gone.push(place),
                    Some(new) if new == old => {}
                    Some(new) => remap.changes.push(RefChange { place, slot: RefSlot::Target, to: index(new) }),
                }
            }
        }
        remap.add_slots(bhv, BhvPlace::File, preamble_state_slots(bhv), by);
        remap
    }

    pub fn of_animations(bhv: &Bhv, by: Renumber) -> Self {
        let mut remap = Self::default();
        for state in 0..bhv.states.len() {
            remap.add_slots(bhv, BhvPlace::State { state }, body_animation_slots(bhv), by);
        }
        remap
    }

    fn add_slots(&mut self, bhv: &Bhv, place: BhvPlace, slots: impl Iterator<Item = usize>, by: Renumber) {
        for (offset, old) in indices(bhv, place, slots) {
            let new = by.map(old);
            if new != Some(old) {
                self.changes.push(RefChange { place, slot: RefSlot::Record(offset), to: new.map_or(-1, index) });
            }
        }
    }

    /// How many indices outside of transitions are set to -1.
    pub fn cleared(&self) -> usize {
        self.changes.iter().filter(|change| change.to < 0).count()
    }
}

fn index(index: usize) -> i32 {
    i32::try_from(index).unwrap_or(i32::MAX)
}

/// The indices in the raw data of an object, with their offsets.
fn indices<'a>(
    bhv: &'a Bhv,
    place: BhvPlace,
    slots: impl Iterator<Item = usize> + 'a,
) -> impl Iterator<Item = (usize, usize)> + 'a {
    let record = data(bhv, record_of(place), place).map_or(&[][..], Vec::as_slice);
    slots.filter_map(move |offset| Some((offset, usize::try_from(read_i16(record, offset)?).ok()?)))
}

/// How many transitions lead to a state, and how many slots of the preamble have its index.
pub fn count_state_refs(bhv: &Bhv, state: usize) -> (usize, usize) {
    let transitions = bhv.states.iter().flat_map(|state| &state.transitions);
    let leads_there = |target: i32| usize::try_from(target) == Ok(state);
    let slots = indices(bhv, BhvPlace::File, preamble_state_slots(bhv));
    (
        transitions.filter(|transition| leads_there(transition.target_state_index)).count(),
        slots.filter(|(_, index)| *index == state).count(),
    )
}

/// How many slots in the bodies of states have the index of an animation record.
pub fn count_animation_refs(bhv: &Bhv, animation: usize) -> usize {
    let states = (0..bhv.states.len()).map(|state| BhvPlace::State { state });
    let slots = states.flat_map(|place| indices(bhv, place, body_animation_slots(bhv)));
    slots.filter(|(_, index)| *index == animation).count()
}
