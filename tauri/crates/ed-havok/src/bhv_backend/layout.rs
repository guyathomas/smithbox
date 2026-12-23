//! Where the known fields sit in the raw data, by version and kind of file (`BhvLayout.cs`). Found by the surveys in
//! Claude/Documentation/Behavior.md.

use sb_scripts::bhv::{v12, Bhv, BhvKind, Condition};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::enums::BhvEnum;
use super::records::{BhvPlace, BhvRecordKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum BhvFieldType {
    U8,
    S16,
    S32,
    F32,
}

/// What the value of a field names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum BhvRefKind {
    /// A state of the file by its index, -1 for none.
    State,
    /// An animation record of the file by its index, -1 for none.
    Animation,
    /// An animation of a TAE file by its ID.
    TaeAnimation,
    /// A row of BehaviorChangeStateMatrixParam, 0 for none.
    ChangeStateMatrixParam,
    /// A row of SpEffectParam.
    SpEffectParam,
}

/// A known field inside a record. Little endian.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BhvField {
    /// From the start of the record.
    pub offset: usize,
    pub r#type: BhvFieldType,
    #[ts(type = "string")]
    pub label_key: &'static str,
    pub r#enum: Option<BhvEnum>,
    pub refers: Option<BhvRefKind>,
}

impl BhvField {
    const fn new(offset: usize, r#type: BhvFieldType, label_key: &'static str) -> Self {
        Self { offset, r#type, label_key, r#enum: None, refers: None }
    }

    const fn named(offset: usize, label_key: &'static str, names: BhvEnum) -> Self {
        Self { offset, r#type: U8, label_key, r#enum: Some(names), refers: None }
    }

    const fn to(offset: usize, r#type: BhvFieldType, label_key: &'static str, refers: BhvRefKind) -> Self {
        Self { offset, r#type, label_key, r#enum: None, refers: Some(refers) }
    }

    pub fn size(&self) -> usize {
        match self.r#type {
            U8 => 1,
            S16 => 2,
            S32 | F32 => 4,
        }
    }

    /// `None` when the record is too short to hold it.
    pub fn read(&self, record: &[u8]) -> Option<f64> {
        Some(match self.r#type {
            U8 => f64::from(*record.get(self.offset)?),
            S16 => f64::from(read_i16(record, self.offset)?),
            S32 => f64::from(read_i32(record, self.offset)?),
            F32 => f64::from(f32::from_bits(read_i32(record, self.offset)?.cast_unsigned())),
        })
    }

    /// The bytes of a value, which has to be in [`BhvField::range`].
    pub fn encode(&self, value: f64) -> Vec<u8> {
        match self.r#type {
            U8 => vec![value as u8],
            S16 => (value as i16).to_le_bytes().to_vec(),
            S32 => (value as i32).to_le_bytes().to_vec(),
            F32 => (value as f32).to_le_bytes().to_vec(),
        }
    }

    /// The least and the greatest value the user can give. An index has to be one of the file, or none. `None` for F32.
    pub fn range(&self, bhv: &Bhv) -> Option<(i32, i32)> {
        let last = |count: usize| i32::try_from(count).map_or(i32::MAX, |count| count - 1);
        Some(match (self.refers, self.r#type) {
            (Some(BhvRefKind::State), _) => (-1, last(bhv.states.len())),
            (Some(BhvRefKind::Animation), _) => (-1, last(bhv.animations.len())),
            (_, U8) => (0, i32::from(u8::MAX)),
            (_, S16) => (i32::from(i16::MIN), i32::from(i16::MAX)),
            (_, S32) => (i32::MIN, i32::MAX),
            (_, F32) => return None,
        })
    }
}

pub(super) fn read_i16(record: &[u8], offset: usize) -> Option<i16> {
    Some(i16::from_le_bytes(*record.get(offset..)?.first_chunk()?))
}

pub(super) fn read_i32(record: &[u8], offset: usize) -> Option<i32> {
    Some(i32::from_le_bytes(*record.get(offset..)?.first_chunk()?))
}

use BhvFieldType::{F32, S16, S32, U8};
use BhvRefKind::{Animation, ChangeStateMatrixParam, SpEffectParam, State, TaeAnimation};

/// In the order of their offsets. Version 5 has only the first of the animations, and only version 12 has the enums.
const WEAPON_BODY: &[BhvField] = &[
    BhvField::to(v12::BODY_ANIMATION_INDEX, S16, "BHV_Field_State_Animation", Animation),
    BhvField::to(v12::WEAPON_BODY_ANIMATION_INDEX2, S16, "BHV_Field_State_Animation_2", Animation),
    BhvField::to(v12::WEAPON_BODY_ANIMATION_INDEX2 + 2, S16, "BHV_Field_State_Animation_3", Animation),
    BhvField::named(v12::WEAPON_BODY_LOCAL_ACTION_TYPE, "BHV_Field_State_Local_Action_Type", BhvEnum::LocalActionType),
    BhvField::named(v12::WEAPON_BODY_ATK_ACTION_TYPES, "BHV_Field_State_Atk_Action_Type_1", BhvEnum::AtkActionType),
    BhvField::named(v12::WEAPON_BODY_ATK_ACTION_TYPES + 1, "BHV_Field_State_Atk_Action_Type_2", BhvEnum::AtkActionType),
    BhvField::named(v12::WEAPON_BODY_ATK_ACTION_TYPES + 2, "BHV_Field_State_Atk_Action_Type_3", BhvEnum::AtkActionType),
    BhvField::named(v12::WEAPON_BODY_ATK_ACTION_TYPES + 3, "BHV_Field_State_Atk_Action_Type_4", BhvEnum::AtkActionType),
];

const BASE_BODY: &[BhvField] = &[
    BhvField::to(v12::BODY_ANIMATION_INDEX, S16, "BHV_Field_State_Animation", Animation),
    BhvField::named(v12::BASE_BODY_ACTION_AI_TYPE, "BHV_Field_State_Action_Ai_Type", BhvEnum::ActionAiType),
    BhvField::named(v12::BASE_BODY_ACTION_SOUND_TYPE, "BHV_Field_State_Action_Sound_Type", BhvEnum::ActionSoundType),
    BhvField::named(v12::BASE_BODY_ACTION_TYPES, "BHV_Field_State_Action_Type_1", BhvEnum::ActionType),
    BhvField::named(v12::BASE_BODY_ACTION_TYPES + 1, "BHV_Field_State_Action_Type_2", BhvEnum::ActionType),
    BhvField::named(v12::BASE_BODY_ACTION_TYPES + 2, "BHV_Field_State_Action_Type_3", BhvEnum::ActionType),
    BhvField::named(v12::BASE_BODY_ACTION_TYPES + 3, "BHV_Field_State_Action_Type_4", BhvEnum::ActionType),
];

/// Those after the first two are in params of types 3 and 4.
const TRANSITION_PARAMS: &[BhvField] = &[
    BhvField::new(0x00, U8, "BHV_Field_Params_Flag_00"),
    BhvField::new(0x01, U8, "BHV_Field_Params_Type"),
    BhvField::new(0x02, U8, "BHV_Field_Params_Has_Time"),
    BhvField::to(
        v12::PARAMS_CHANGE_STATE_MATRIX_ID,
        S32,
        "BHV_Field_Params_Change_State_Matrix",
        ChangeStateMatrixParam,
    ),
    BhvField::new(0x08, F32, "BHV_Field_Params_Time"),
    BhvField::new(0x0C, U8, "BHV_Field_Params_Flag_0C"),
    BhvField::new(0x0D, U8, "BHV_Field_Params_Flag_0D"),
    BhvField::new(0x0E, U8, "BHV_Field_Params_Flag_0E"),
    BhvField::new(0x0F, U8, "BHV_Field_Params_Flag_0F"),
];

const SP_EFFECT_CONDITION: &[BhvField] =
    &[BhvField::to(v12::CONDITION43_SP_EFFECT_ID, S32, "BHV_Field_Condition_SpEffect", SpEffectParam)];
const ACTION_CONDITION: &[BhvField] =
    &[BhvField::named(v12::CONDITION30_ACTION_TYPE, "BHV_Field_Condition_Action_Type", BhvEnum::ActionType)];
const ATK_ACTION_CONDITION: &[BhvField] =
    &[BhvField::named(v12::CONDITION57_ATK_ACTION_TYPE, "BHV_Field_Condition_Atk_Action_Type", BhvEnum::AtkActionType)];
const LOCAL_ACTION_CONDITION: &[BhvField] = &[BhvField::named(
    v12::CONDITION48_LOCAL_ACTION_TYPE,
    "BHV_Field_Condition_Local_Action_Type",
    BhvEnum::LocalActionType,
)];

/// Before version 10 only the first is known. Those after the blend time are in weapon files.
const ANIMATION: &[BhvField] = &[
    BhvField::to(v12::ANIMATION_ID, S32, "BHV_Field_Animation_Id", TaeAnimation),
    BhvField::to(v12::ANIMATION_EXTRA_IDS, S32, "BHV_Field_Animation_Extra_Id_1", TaeAnimation),
    BhvField::to(v12::ANIMATION_EXTRA_IDS + 4, S32, "BHV_Field_Animation_Extra_Id_2", TaeAnimation),
    BhvField::to(v12::ANIMATION_EXTRA_IDS + 8, S32, "BHV_Field_Animation_Extra_Id_3", TaeAnimation),
    BhvField::new(v12::ANIMATION_BLEND_TIME, F32, "BHV_Field_Animation_Blend_Time"),
    BhvField::new(v12::ANIMATION_PART_WEIGHTS, S16, "BHV_Field_Animation_Part_1"),
    BhvField::new(v12::ANIMATION_PART_WEIGHTS + 2, S16, "BHV_Field_Animation_Weight_1"),
    BhvField::new(v12::ANIMATION_PART_WEIGHTS + 4, S16, "BHV_Field_Animation_Part_2"),
    BhvField::new(v12::ANIMATION_PART_WEIGHTS + 6, S16, "BHV_Field_Animation_Weight_2"),
    BhvField::new(v12::ANIMATION_PART_WEIGHTS + 8, S16, "BHV_Field_Animation_Part_3"),
    BhvField::new(v12::ANIMATION_PART_WEIGHTS + 10, S16, "BHV_Field_Animation_Weight_3"),
    BhvField::new(v12::ANIMATION_PART_WEIGHTS + 12, S16, "BHV_Field_Animation_Part_4"),
    BhvField::new(v12::ANIMATION_PART_WEIGHTS + 14, S16, "BHV_Field_Animation_Weight_4"),
];

const fn preamble_state(offset: usize) -> BhvField {
    BhvField::to(offset, S16, "BHV_Field_Preamble_State", State)
}

/// The last one isn't an index in version 6.
const WEAPON_PREAMBLE: &[BhvField] = &[
    BhvField::new(0x00, S16, "BHV_Field_Preamble_Weapon_Number"),
    preamble_state(0x02),
    preamble_state(0x06),
    preamble_state(0x08),
    preamble_state(0x0A),
    preamble_state(0x16),
];

const BASE_PREAMBLE: &[BhvField] = &[
    preamble_state(0x50),
    preamble_state(0x52),
    preamble_state(0x54),
    preamble_state(0x56),
    preamble_state(0x58),
    preamble_state(0x5A),
    preamble_state(0x5C),
    preamble_state(0x5E),
    preamble_state(0x60),
    preamble_state(0x62),
    preamble_state(0x80),
    BhvField::new(v12::BASE_PREAMBLE_FLAG, U8, "BHV_Field_Preamble_Flag_A4"),
    BhvField::new(v12::BASE_PREAMBLE_FLAG + 1, U8, "BHV_Field_Preamble_Value_A5"),
    preamble_state(0xCC),
    preamble_state(0xCE),
    preamble_state(0xD0),
    preamble_state(0xD4),
];

pub fn preamble_fields(bhv: &Bhv) -> &'static [BhvField] {
    match (bhv.kind(), bhv.version) {
        (BhvKind::Weapon, 6) => &WEAPON_PREAMBLE[..5],
        (BhvKind::Weapon, _) => WEAPON_PREAMBLE,
        (BhvKind::Base, _) => BASE_PREAMBLE,
        _ => &[],
    }
}

pub fn state_body_fields(bhv: &Bhv) -> &'static [BhvField] {
    match (bhv.kind(), bhv.version) {
        (BhvKind::Weapon, 12) => WEAPON_BODY,
        (BhvKind::Weapon, 5) => &WEAPON_BODY[..1],
        (BhvKind::Weapon, _) => &WEAPON_BODY[..3],
        (BhvKind::Base, 12) => BASE_BODY,
        _ => &BASE_BODY[..1],
    }
}

pub fn transition_params_fields(bhv: &Bhv, params: &[u8]) -> &'static [BhvField] {
    match bhv.version >= 10 && params.len() >= 0x20 {
        true => TRANSITION_PARAMS,
        false => &TRANSITION_PARAMS[..2],
    }
}

pub fn condition_data_fields(bhv: &Bhv, condition: &Condition) -> &'static [BhvField] {
    match (condition.r#type, bhv.version) {
        (43, 10) => &[],
        (43, _) => SP_EFFECT_CONDITION,
        (30, 12) => ACTION_CONDITION,
        (57, 12) => ATK_ACTION_CONDITION,
        (48, 12) => LOCAL_ACTION_CONDITION,
        _ => &[],
    }
}

pub fn animation_fields(bhv: &Bhv) -> &'static [BhvField] {
    match (bhv.version >= 10, bhv.kind()) {
        (true, BhvKind::Weapon) => ANIMATION,
        (true, _) => &ANIMATION[..5],
        _ => &ANIMATION[..1],
    }
}

/// The known fields of a record, in the order of their offsets. Also those that the record is too short for.
pub fn fields(bhv: &Bhv, record: BhvRecordKind, place: BhvPlace) -> &'static [BhvField] {
    match record {
        BhvRecordKind::Preamble => preamble_fields(bhv),
        BhvRecordKind::StateBody => state_body_fields(bhv),
        BhvRecordKind::TransitionParams => match place.transition(bhv) {
            Some(transition) => transition_params_fields(bhv, &transition.params),
            None => &[],
        },
        BhvRecordKind::ConditionData => match place.condition(bhv) {
            Some(condition) => condition_data_fields(bhv, condition),
            None => &[],
        },
        BhvRecordKind::Animation => animation_fields(bhv),
        BhvRecordKind::StateData | BhvRecordKind::StructC | BhvRecordKind::StructDA => &[],
    }
}

/// Where the preamble has the index of a state.
pub fn preamble_state_slots(bhv: &Bhv) -> impl Iterator<Item = usize> {
    slots(preamble_fields(bhv), State)
}

/// Where the body of a state has the index of an animation record.
pub fn body_animation_slots(bhv: &Bhv) -> impl Iterator<Item = usize> {
    slots(state_body_fields(bhv), Animation)
}

fn slots(fields: &'static [BhvField], refers: BhvRefKind) -> impl Iterator<Item = usize> {
    fields.iter().filter(move |field| field.refers == Some(refers)).map(|field| field.offset)
}
