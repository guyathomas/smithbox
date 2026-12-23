//! What can be done to a file, and whether it can (`BhvStructureEdits.cs`, and the checks of `BhvProperties.cs`).

use sb_contract::{AppError, Description, DocId, Project, Result};
use sb_scripts::bhv::Bhv;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::file::BhvFile;
use super::labels::{animation_label, location_label, state_label};
use super::layout::{fields, BhvField, BhvFieldType};
use super::records::{data, BhvPlace, BhvRecordKind};
use super::remap::{count_animation_refs, count_state_refs};
use super::BhvBank;

/// The longest state data or condition data that can be made. That of the game is much shorter.
pub const MAX_DATA_LENGTH: usize = 0x1000;

/// A field that has a place of its own in the format, instead of one in raw data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum BhvValue {
    FileUnk02,
    /// No two states of a file can have the same.
    StateId,
    StateKind,
    /// The index of a state.
    TransitionTarget,
    ConditionType,
    ConditionUnk02,
    ConditionUnk03,
    ConditionUnk08,
    ConditionUnk0B,
    StructDUnk10,
}

impl BhvValue {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::FileUnk02 => "BHV_Properties_File_Unk02",
            Self::StateId => "BHV_Properties_ID",
            Self::StateKind => "BHV_Properties_State_Kind",
            Self::TransitionTarget => "BHV_Properties_Target",
            Self::ConditionType => "BHV_Properties_Condition_Type",
            Self::ConditionUnk02 => "BHV_Properties_Condition_Unk02",
            Self::ConditionUnk03 => "BHV_Properties_Condition_Unk03",
            Self::ConditionUnk08 => "BHV_Properties_Condition_Unk08",
            Self::ConditionUnk0B => "BHV_Properties_Condition_Unk0B",
            Self::StructDUnk10 => "BHV_Properties_Unk10",
        }
    }

    /// The least and the greatest that the user can give. A transition has to lead to a state of the file.
    pub fn range(self, bhv: &Bhv) -> (i32, i32) {
        match self {
            Self::FileUnk02 | Self::StateId | Self::StateKind => (i16::MIN.into(), i16::MAX.into()),
            Self::TransitionTarget => (0, i32::try_from(bhv.states.len()).map_or(i32::MAX, |count| count - 1)),
            Self::StructDUnk10 => (i32::MIN, i32::MAX),
            _ => (0, u8::MAX.into()),
        }
    }

    /// `None` when there is no object of the right kind.
    pub fn get(self, bhv: &Bhv, place: BhvPlace) -> Option<i32> {
        Some(match (self, place) {
            (Self::FileUnk02, BhvPlace::File) => bhv.unk02.into(),
            (Self::StateId, BhvPlace::State { state }) => bhv.states.get(state)?.id.into(),
            (Self::StateKind, BhvPlace::State { state }) => bhv.states.get(state)?.kind.into(),
            (Self::TransitionTarget, BhvPlace::Transition { .. }) => place.transition(bhv)?.target_state_index,
            (Self::StructDUnk10, BhvPlace::StructD { index }) => bhv.struct_ds.get(index)?.unk10,
            _ => {
                let condition = place.condition(bhv)?;
                match self {
                    Self::ConditionType => condition.r#type,
                    Self::ConditionUnk02 => condition.unk02,
                    Self::ConditionUnk03 => condition.unk03,
                    Self::ConditionUnk08 => condition.unk08,
                    Self::ConditionUnk0B => condition.unk0b,
                    _ => return None,
                }
                .into()
            }
        })
    }

    /// Sets it and gives the old one. `None`, with nothing changed, as for [`get`](Self::get) and for a value that doesn't
    /// fit.
    pub(super) fn replace(self, bhv: &mut Bhv, place: BhvPlace, to: i32) -> Option<i32> {
        fn put<T: TryFrom<i32> + Into<i32>>(slot: &mut T, to: i32) -> Option<i32> {
            Some(std::mem::replace(slot, T::try_from(to).ok()?).into())
        }
        match (self, place) {
            (Self::FileUnk02, BhvPlace::File) => put(&mut bhv.unk02, to),
            (Self::StateId, BhvPlace::State { state }) => put(&mut bhv.states.get_mut(state)?.id, to),
            (Self::StateKind, BhvPlace::State { state }) => put(&mut bhv.states.get_mut(state)?.kind, to),
            (Self::TransitionTarget, BhvPlace::Transition { .. }) => {
                put(&mut place.transition_mut(bhv)?.target_state_index, to)
            }
            (Self::StructDUnk10, BhvPlace::StructD { index }) => put(&mut bhv.struct_ds.get_mut(index)?.unk10, to),
            _ => {
                let condition = place.condition_mut(bhv)?;
                let slot = match self {
                    Self::ConditionType => &mut condition.r#type,
                    Self::ConditionUnk02 => &mut condition.unk02,
                    Self::ConditionUnk03 => &mut condition.unk03,
                    Self::ConditionUnk08 => &mut condition.unk08,
                    Self::ConditionUnk0B => &mut condition.unk0b,
                    _ => return None,
                };
                put(slot, to)
            }
        }
    }
}

/// An edit of one file, which a [`BhvChange`](super::BhvChange) makes. Objects go by their ids; the file itself, which has
/// the preamble, by the number of its document.
#[derive(Debug, Clone, PartialEq)]
pub enum BhvEdit {
    Value {
        object: u32,
        value: BhvValue,
        to: i32,
    },
    /// One of the known [`fields`] in raw data.
    Field {
        object: u32,
        record: BhvRecordKind,
        field: BhvField,
        to: f64,
    },
    /// Raw data from an offset on. Bytes past the end are dropped.
    Bytes {
        object: u32,
        record: BhvRecordKind,
        offset: usize,
        bytes: Vec<u8>,
    },
    /// State data or condition data gets another length, up to [`MAX_DATA_LENGTH`]: its end is cut off or filled with 0.
    Resize {
        object: u32,
        record: BhvRecordKind,
        length: usize,
    },
    /// An empty state behind the others, which plays no animation.
    AddState {
        file: DocId,
    },
    /// A record without an animation, behind the others.
    AddAnimation {
        file: DocId,
    },
    /// Behind the others of the state, with no conditions. Without a target it leads to the state itself, and the game skips
    /// it until that is changed.
    AddTransition {
        state: u32,
        target: Option<u32>,
    },
    /// Behind the others of the transition: of type 0, without data, and it may fail.
    AddCondition {
        transition: u32,
    },
    /// A copy of a state, which gets a new ID, or of an animation record goes behind the others. One of a transition or
    /// condition goes right behind the original.
    Duplicate {
        object: u32,
    },
    /// A state, transition, condition or animation record. See [`delete_question`].
    Delete {
        object: u32,
    },
    /// A transition or condition goes so many places on, or back when that is negative.
    Move {
        object: u32,
        by: isize,
    },
}

impl BhvEdit {
    /// What it is done to. For an addition it is what gets the new object.
    pub(super) fn object(&self) -> u32 {
        match *self {
            Self::AddState { file } | Self::AddAnimation { file } => file.0,
            Self::AddTransition { state, .. } => state,
            Self::AddCondition { transition } => transition,
            Self::Value { object, .. }
            | Self::Field { object, .. }
            | Self::Bytes { object, .. }
            | Self::Resize { object, .. }
            | Self::Duplicate { object }
            | Self::Delete { object }
            | Self::Move { object, .. } => object,
        }
    }

    /// Whether it changes anything. An error says why it can't be done.
    pub(super) fn check(&self, file: &BhvFile, place: BhvPlace, words: &Localization) -> Result<bool> {
        let bhv = &**file.bhv();
        let record_data = |record| data(bhv, record, place).ok_or_else(wrong_object);
        Ok(match self {
            Self::Value { value, to, .. } => {
                let old = value.get(bhv, place).ok_or_else(wrong_object)?;
                if old == *to {
                    return Ok(false);
                }
                let (least, most) = value.range(bhv);
                if !(least..=most).contains(to) {
                    return Err(AppError::invalid(words.format("BHV_Edit_Out_Of_Range", &[to, &least, &most])));
                }
                if *value == BhvValue::StateId && bhv.states.iter().any(|state| i32::from(state.id) == *to) {
                    return Err(AppError::invalid(words.format("BHV_Edit_Duplicate_State_ID", &[to])));
                }
                true
            }
            Self::Field { record, field, to, .. } => {
                let bytes = record_data(*record)?;
                if !fields(bhv, *record, place).contains(field) {
                    return Err(AppError::invalid(format!("There is no field {} here", field.label_key)));
                }
                let old = bytes.get(field.offset..field.offset + field.size()).ok_or_else(wrong_object)?;
                if let Some((least, most)) = field.range(bhv) {
                    if old != field.encode(*to) && !(f64::from(least)..=f64::from(most)).contains(to) {
                        return Err(AppError::invalid(words.format("BHV_Edit_Out_Of_Range", &[to, &least, &most])));
                    }
                }
                old != field.encode(*to)
            }
            Self::Bytes { record, offset, bytes, .. } => {
                let old = record_data(*record)?.get(*offset..).unwrap_or_default();
                old.iter().zip(bytes).any(|(old, new)| old != new)
            }
            Self::Resize { record, length, .. } => {
                let old = record_data(*record)?.len();
                if !record.is_resizable() {
                    return Err(AppError::invalid(format!("{record:?} always has the same length")));
                }
                if *length > MAX_DATA_LENGTH {
                    let limits = words.format("BHV_Edit_Out_Of_Range", &[length, &0, &MAX_DATA_LENGTH]);
                    return Err(AppError::invalid(limits));
                }
                *length != old
            }
            Self::AddState { .. } | Self::AddAnimation { .. } => is_kind(place == BhvPlace::File)?,
            Self::AddTransition { target, .. } => {
                let is_state = |target| matches!(file.place(target), Some(BhvPlace::State { .. }));
                is_kind(matches!(place, BhvPlace::State { .. }) && target.is_none_or(is_state))?
            }
            Self::AddCondition { .. } => is_kind(matches!(place, BhvPlace::Transition { .. }))?,
            Self::Duplicate { .. } | Self::Delete { .. } => is_kind(matches!(
                place,
                BhvPlace::State { .. }
                    | BhvPlace::Transition { .. }
                    | BhvPlace::Condition { .. }
                    | BhvPlace::Animation { .. }
            ))?,
            Self::Move { by, .. } => *by != 0 && moved_to(bhv, place, *by)?.is_some(),
        })
    }

    /// How the history calls it: with the words of the menus and of the fields.
    pub(super) fn describe(&self, bhv: &Bhv, place: BhvPlace, words: &Localization) -> Description {
        let set = |key, value: &dyn std::fmt::Display| format!("{}: {value}", words.get(key));
        let of_kind = |state, transition, condition, animation| match place {
            BhvPlace::Transition { .. } => transition,
            BhvPlace::Condition { .. } => condition,
            BhvPlace::Animation { .. } => animation,
            _ => state,
        };
        let name = match self {
            Self::Value { value, to, .. } => set(value.label_key(), to),
            Self::Field { field, to, .. } if field.r#type == BhvFieldType::F32 => set(field.label_key, &(*to as f32)),
            Self::Field { field, to, .. } => set(field.label_key, to),
            Self::Bytes { offset, .. } => format!("{} 0x{offset:02X}", words.get("BHV_Hex_Bytes")),
            Self::Resize { length, .. } => set("BHV_Properties_Length", length),
            Self::AddState { .. } => words.get("BHV_Edit_Add_State").to_owned(),
            Self::AddAnimation { .. } => words.get("BHV_Edit_Add_Animation").to_owned(),
            Self::AddTransition { .. } => words.get("BHV_Edit_Add_Transition").to_owned(),
            Self::AddCondition { .. } => words.get("BHV_Edit_Add_Condition").to_owned(),
            Self::Duplicate { .. } => words
                .get(of_kind(
                    "BHV_Edit_Duplicate_State",
                    "BHV_Edit_Duplicate_Transition",
                    "BHV_Edit_Duplicate_Condition",
                    "BHV_Edit_Duplicate_Animation",
                ))
                .to_owned(),
            Self::Delete { .. } => {
                let name = words.get(of_kind(
                    "BHV_Edit_Delete_State",
                    "BHV_Edit_Delete_Transition",
                    "BHV_Edit_Delete_Condition",
                    "BHV_Edit_Delete_Animation",
                ));
                // The menu says with dots that a question comes first
                name.trim_end_matches(['.', '…']).to_owned()
            }
            // The game tries the last transition first, and runs the first condition first
            Self::Move { by, .. } => words
                .get(match (place, *by > 0) {
                    (BhvPlace::Condition { .. }, true) => "BHV_Edit_Run_Later",
                    (BhvPlace::Condition { .. }, false) => "BHV_Edit_Run_Sooner",
                    (_, true) => "BHV_Edit_Try_Sooner",
                    (_, false) => "BHV_Edit_Try_Later",
                })
                .to_owned(),
        };
        let record = match self {
            Self::Field { record, .. } | Self::Bytes { record, .. } | Self::Resize { record, .. } => *record,
            _ => BhvRecordKind::StateBody,
        };
        Description { name, details: Some(location_label(bhv, record, place, words)) }
    }
}

/// The index that a transition or condition moves to. `None` when that is outside of the list.
pub(super) fn moved_to(bhv: &Bhv, place: BhvPlace, by: isize) -> Result<Option<usize>> {
    let (index, count) = match place {
        BhvPlace::Transition { transition, .. } => (transition, place.state(bhv).map(|state| state.transitions.len())),
        BhvPlace::Condition { condition, .. } => {
            (condition, place.transition(bhv).map(|transition| transition.conditions.len()))
        }
        _ => return Err(wrong_object()),
    };
    Ok(index.checked_add_signed(by).filter(|to| count.is_some_and(|count| *to < count)))
}

fn is_kind(is_right: bool) -> Result<bool> {
    is_right.then_some(true).ok_or_else(wrong_object)
}

fn wrong_object() -> AppError {
    AppError::invalid("This can't be done with an object of this kind")
}

pub(super) fn gone() -> AppError {
    AppError::not_found("The object isn't there any more")
}

/// A free ID for a new state: one more than the greatest.
pub fn next_state_id(bhv: &Bhv) -> i16 {
    let Some(greatest) = bhv.states.iter().map(|state| state.id).max() else { return 0 };
    // C# goes on with -32768 then, and gives that to every further state
    let free = || (0..i16::MAX).find(|id| bhv.states.iter().all(|state| state.id != *id));
    greatest.checked_add(1).or_else(free).unwrap_or(i16::MIN)
}

/// What the user is asked before a state or an animation record is deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BhvDelete {
    /// The question with these numbers. `BHV_Delete_Unknown_Refs` is shown below it.
    pub message: String,
    /// The number of `slots` isn't 0: nobody knows whether the game accepts -1 there.
    pub is_warning: bool,
    /// The transitions to the state, which are removed. 0 for an animation record.
    pub transitions: usize,
    /// How many indices in the preamble, or for an animation record in the bodies of states, are set to -1.
    pub slots: usize,
    /// How many states or records behind it get an index that is one less.
    pub shifted: usize,
}

/// What it does to the rest of the file when this object is deleted. `None` for transitions and conditions, for which nobody is
/// asked.
pub fn delete_question(project: &Project, object: u32) -> Result<Option<BhvDelete>> {
    let (file, place) = project.parts.get::<BhvBank>()?.find(object).ok_or_else(gone)?;
    let (bhv, words) = (&**file.bhv(), project.shared.get::<Localization>());
    let index = |index: usize| i32::try_from(index).unwrap_or(i32::MAX);
    Ok(match place {
        BhvPlace::State { state } => {
            let (transitions, slots) = count_state_refs(bhv, state);
            let shifted = bhv.states.len() - state - 1;
            let label = state_label(bhv, index(state), &words);
            let message = words.format("BHV_Delete_State_Message", &[&label, &transitions, &slots, &shifted]);
            Some(BhvDelete { message, is_warning: slots > 0, transitions, slots, shifted })
        }
        BhvPlace::Animation { animation } => {
            let slots = count_animation_refs(bhv, animation);
            let shifted = bhv.animations.len() - animation - 1;
            let label = animation_label(bhv, index(animation), &words);
            let message = words.format("BHV_Delete_Animation_Message", &[&label, &slots, &shifted]);
            Some(BhvDelete { message, is_warning: slots > 0, transitions: 0, slots, shifted })
        }
        _ => None,
    })
}
