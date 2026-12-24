//! How the objects of a file are called in messages and results (`BhvDisplay.cs`).

use sb_scripts::bhv::{v12, Bhv, BhvKind};
use sb_settings::Localization;

use super::layout::read_i32;
use super::records::{BhvPlace, BhvRecordKind};

/// `[3] ID 11, kind 0`
pub fn state_label(bhv: &Bhv, state: i32, words: &Localization) -> String {
    let Ok(index) = usize::try_from(state) else { return words.get("BHV_Label_None").to_owned() };
    match bhv.states.get(index) {
        Some(item) => words.format("BHV_Label_State", &[&state, &item.id, &item.kind]),
        None => words.format("BHV_Label_Out_Of_Range", &[&state]),
    }
}

/// `[3] TAE 3000`
pub fn animation_label(bhv: &Bhv, animation: i32, words: &Localization) -> String {
    let Ok(index) = usize::try_from(animation) else { return words.get("BHV_Label_None").to_owned() };
    match bhv.animations.get(index) {
        Some(record) => match read_i32(record, v12::ANIMATION_ID).filter(|id| *id >= 0) {
            Some(id) => words.format("BHV_Label_Animation", &[&animation, &id]),
            None => words.format("BHV_Label_Animation_No_Id", &[&animation]),
        },
        None => words.format("BHV_Label_Out_Of_Range", &[&animation]),
    }
}

/// Where a record is: `[11] ID 11, kind 0  ·  transition #2  ·  condition 0`
pub fn location_label(bhv: &Bhv, record: BhvRecordKind, place: BhvPlace, words: &Localization) -> String {
    let index = |index: usize| i32::try_from(index).unwrap_or(i32::MAX);
    let transition_label = |state, transition: usize| {
        let transition = words.format("BHV_Location_Transition", &[&transition]);
        format!("{}  ·  {transition}", state_label(bhv, index(state), words))
    };
    match place {
        BhvPlace::File => words.get("BHV_Location_Preamble").to_owned(),
        BhvPlace::State { state } if record == BhvRecordKind::StateData => {
            format!("{}  ·  {}", state_label(bhv, index(state), words), words.get("BHV_Location_Data"))
        }
        BhvPlace::State { state } => state_label(bhv, index(state), words),
        BhvPlace::Transition { state, transition } => transition_label(state, transition),
        BhvPlace::Condition { state, transition, condition } => {
            let condition = words.format("BHV_Location_Condition", &[&condition]);
            format!("{}  ·  {condition}", transition_label(state, transition))
        }
        BhvPlace::Animation { animation } => animation_label(bhv, index(animation), words),
        BhvPlace::StructC { index } => words.format("BHV_Location_Struct_C", &[&index]),
        BhvPlace::StructD { index } => {
            let item = bhv.struct_ds.get(index);
            let (unk10, count) = item.map_or((0, 0), |item| (item.unk10, item.struct_das.len()));
            words.format("BHV_StructureList_Struct_D_Entry", &[&index, &unk10, &count])
        }
        BhvPlace::StructDA { index, da } => words.format("BHV_Location_Struct_DA", &[&index, &da]),
    }
}

pub fn kind_label(kind: BhvKind, words: &Localization) -> &str {
    words.get(match kind {
        BhvKind::Weapon => "BHV_Kind_Weapon",
        BhvKind::Base => "BHV_Kind_Base",
        BhvKind::Empty => "BHV_Kind_Empty",
        BhvKind::Unknown => "BHV_Kind_Unknown",
    })
}
