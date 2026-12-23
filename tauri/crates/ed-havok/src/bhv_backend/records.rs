//! The objects of a file by where they are, and the raw data they have (`BhvRecords.cs`).

use sb_scripts::bhv::{Bhv, Condition, State, Transition};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::layout::{self, BhvField};

/// Which raw data of an object it is. Only a state has two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum BhvRecordKind {
    Preamble,
    StateBody,
    StateData,
    TransitionParams,
    ConditionData,
    Animation,
    StructC,
    StructDA,
}

impl BhvRecordKind {
    /// Whether it can have another length. The game reads the other kinds with a size of its own.
    pub fn is_resizable(self) -> bool {
        matches!(self, Self::StateData | Self::ConditionData)
    }
}

/// Where an object is in its file, by indices. They change with edits, unlike the id of the object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum BhvPlace {
    /// The file itself, with its preamble.
    File,
    State {
        state: usize,
    },
    Transition {
        state: usize,
        transition: usize,
    },
    Condition {
        state: usize,
        transition: usize,
        condition: usize,
    },
    Animation {
        animation: usize,
    },
    StructC {
        index: usize,
    },
    StructD {
        index: usize,
    },
    StructDA {
        index: usize,
        da: usize,
    },
}

impl BhvPlace {
    /// What it is in: the state of a transition, the transition of a condition, the struct D of a DA, and else the file.
    #[must_use]
    pub fn parent(self) -> Self {
        match self {
            Self::Transition { state, .. } => Self::State { state },
            Self::Condition { state, transition, .. } => Self::Transition { state, transition },
            Self::StructDA { index, .. } => Self::StructD { index },
            _ => Self::File,
        }
    }

    /// The state that it is or belongs to.
    pub fn state(self, bhv: &Bhv) -> Option<&State> {
        let (Self::State { state } | Self::Transition { state, .. } | Self::Condition { state, .. }) = self else {
            return None;
        };
        bhv.states.get(state)
    }

    /// The transition that it is or belongs to.
    pub fn transition(self, bhv: &Bhv) -> Option<&Transition> {
        let (Self::Transition { transition, .. } | Self::Condition { transition, .. }) = self else { return None };
        self.state(bhv)?.transitions.get(transition)
    }

    pub fn condition(self, bhv: &Bhv) -> Option<&Condition> {
        let Self::Condition { condition, .. } = self else { return None };
        self.transition(bhv)?.conditions.get(condition)
    }

    pub(super) fn state_mut(self, bhv: &mut Bhv) -> Option<&mut State> {
        let (Self::State { state } | Self::Transition { state, .. } | Self::Condition { state, .. }) = self else {
            return None;
        };
        bhv.states.get_mut(state)
    }

    pub(super) fn transition_mut(self, bhv: &mut Bhv) -> Option<&mut Transition> {
        let (Self::Transition { transition, .. } | Self::Condition { transition, .. }) = self else { return None };
        self.state_mut(bhv)?.transitions.get_mut(transition)
    }

    pub(super) fn condition_mut(self, bhv: &mut Bhv) -> Option<&mut Condition> {
        let Self::Condition { condition, .. } = self else { return None };
        self.transition_mut(bhv)?.conditions.get_mut(condition)
    }
}

/// One piece of raw data with its known fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BhvRecord<'a> {
    pub kind: BhvRecordKind,
    pub place: BhvPlace,
    pub data: &'a [u8],
    pub fields: &'static [BhvField],
}

/// All raw data of a file, for Search, Used By and Problems.
pub fn records(bhv: &Bhv) -> impl Iterator<Item = BhvRecord<'_>> {
    let record = move |kind, place, data| BhvRecord { kind, place, data, fields: layout::fields(bhv, kind, place) };
    let states = bhv.states.iter().enumerate().flat_map(move |(state, item)| {
        let place = BhvPlace::State { state };
        let own = [(BhvRecordKind::StateBody, &item.body), (BhvRecordKind::StateData, &item.data)];
        let transitions = item.transitions.iter().enumerate().flat_map(move |(transition, item)| {
            let place = BhvPlace::Transition { state, transition };
            let conditions = item.conditions.iter().enumerate().map(move |(condition, item)| {
                let place = BhvPlace::Condition { state, transition, condition };
                record(BhvRecordKind::ConditionData, place, item.data.as_slice())
            });
            [record(BhvRecordKind::TransitionParams, place, item.params.as_slice())].into_iter().chain(conditions)
        });
        own.into_iter().map(move |(kind, data)| record(kind, place, data.as_slice())).chain(transitions)
    });
    let animations = bhv.animations.iter().enumerate().map(move |(animation, data)| {
        record(BhvRecordKind::Animation, BhvPlace::Animation { animation }, data.as_slice())
    });
    let struct_cs = bhv.struct_cs.iter().enumerate();
    let struct_cs = struct_cs
        .map(move |(index, data)| record(BhvRecordKind::StructC, BhvPlace::StructC { index }, data.as_slice()));
    let struct_das = bhv.struct_ds.iter().enumerate().flat_map(move |(index, item)| {
        let place = move |da| BhvPlace::StructDA { index, da };
        let das = item.struct_das.iter().enumerate();
        das.map(move |(da, data)| record(BhvRecordKind::StructDA, place(da), data.as_slice()))
    });
    let preamble = record(BhvRecordKind::Preamble, BhvPlace::File, bhv.preamble.as_slice());
    [preamble].into_iter().chain(states).chain(animations).chain(struct_cs).chain(struct_das)
}

/// The raw data of an object. `None` when it isn't there or has no data of this kind.
pub fn data(bhv: &Bhv, record: BhvRecordKind, place: BhvPlace) -> Option<&Vec<u8>> {
    match (record, place) {
        (BhvRecordKind::Preamble, BhvPlace::File) => Some(&bhv.preamble),
        (BhvRecordKind::StateBody, BhvPlace::State { state }) => Some(&bhv.states.get(state)?.body),
        (BhvRecordKind::StateData, BhvPlace::State { state }) => Some(&bhv.states.get(state)?.data),
        (BhvRecordKind::TransitionParams, BhvPlace::Transition { .. }) => Some(&place.transition(bhv)?.params),
        (BhvRecordKind::ConditionData, BhvPlace::Condition { .. }) => Some(&place.condition(bhv)?.data),
        (BhvRecordKind::Animation, BhvPlace::Animation { animation }) => bhv.animations.get(animation),
        (BhvRecordKind::StructC, BhvPlace::StructC { index }) => bhv.struct_cs.get(index),
        (BhvRecordKind::StructDA, BhvPlace::StructDA { index, da }) => bhv.struct_ds.get(index)?.struct_das.get(da),
        _ => None,
    }
}

pub(super) fn data_mut(bhv: &mut Bhv, record: BhvRecordKind, place: BhvPlace) -> Option<&mut Vec<u8>> {
    match (record, place) {
        (BhvRecordKind::Preamble, BhvPlace::File) => Some(&mut bhv.preamble),
        (BhvRecordKind::StateBody, BhvPlace::State { state }) => Some(&mut bhv.states.get_mut(state)?.body),
        (BhvRecordKind::StateData, BhvPlace::State { state }) => Some(&mut bhv.states.get_mut(state)?.data),
        (BhvRecordKind::TransitionParams, BhvPlace::Transition { .. }) => Some(&mut place.transition_mut(bhv)?.params),
        (BhvRecordKind::ConditionData, BhvPlace::Condition { .. }) => Some(&mut place.condition_mut(bhv)?.data),
        (BhvRecordKind::Animation, BhvPlace::Animation { animation }) => bhv.animations.get_mut(animation),
        (BhvRecordKind::StructC, BhvPlace::StructC { index }) => bhv.struct_cs.get_mut(index),
        (BhvRecordKind::StructDA, BhvPlace::StructDA { index, da }) => {
            bhv.struct_ds.get_mut(index)?.struct_das.get_mut(da)
        }
        _ => None,
    }
}

/// Every offset at which these bytes are in the data. None for no bytes.
pub fn find_bytes<'a>(data: &'a [u8], pattern: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    let windows = data.windows(pattern.len().max(1)).enumerate();
    windows.filter(move |(_, window)| *window == pattern).map(|(offset, _)| offset)
}
