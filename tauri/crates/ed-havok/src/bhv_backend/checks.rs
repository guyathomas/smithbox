//! What the Problems tool finds (`BhvChecks.cs`). The files of the game have no errors, some warnings and many notes.

use std::collections::{HashMap, HashSet};

use sb_scripts::bhv::{v12, Bhv};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::layout::{animation_fields, body_animation_slots, preamble_state_slots, read_i16, read_i32, BhvRefKind};
use super::records::{BhvPlace, BhvRecordKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub enum BhvSeverity {
    /// An index that the game would read past the end of a list.
    Error,
    /// A reference to data outside of the file that isn't there.
    Warning,
    /// Normal in the files of the game, but worth to see.
    Note,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub enum BhvProblem {
    DuplicateStateId,
    AnimationOutOfRange,
    TargetOutOfRange,
    /// The game skips it.
    SelfTransition,
    MissingChangeStateMatrix,
    EmptyType0Condition,
    MissingSpEffect,
    PreambleStateOutOfRange,
    MissingTaeAnimation,
    /// No transition of the file leads to the state.
    EnteredByCode,
}

impl BhvProblem {
    pub fn severity(self) -> BhvSeverity {
        match self {
            Self::DuplicateStateId
            | Self::AnimationOutOfRange
            | Self::TargetOutOfRange
            | Self::PreambleStateOutOfRange => BhvSeverity::Error,
            Self::MissingChangeStateMatrix | Self::MissingSpEffect | Self::MissingTaeAnimation => BhvSeverity::Warning,
            Self::SelfTransition | Self::EmptyType0Condition | Self::EnteredByCode => BhvSeverity::Note,
        }
    }

    /// The key of its text, which is formatted with [`BhvFinding::args`].
    pub fn text_key(self) -> &'static str {
        match self {
            Self::DuplicateStateId => "BHV_Check_Duplicate_State_ID",
            Self::AnimationOutOfRange => "BHV_Check_Animation_Out_Of_Range",
            Self::TargetOutOfRange => "BHV_Check_Target_Out_Of_Range",
            Self::SelfTransition => "BHV_Check_Self_Transition",
            Self::MissingChangeStateMatrix => "BHV_Check_Missing_Change_State_Matrix",
            Self::EmptyType0Condition => "BHV_Check_Empty_Type_0_Condition",
            Self::MissingSpEffect => "BHV_Check_Missing_SpEffect",
            Self::PreambleStateOutOfRange => "BHV_Check_Preamble_State_Out_Of_Range",
            Self::MissingTaeAnimation => "BHV_Check_Missing_Tae_Animation",
            Self::EnteredByCode => "BHV_Check_Entered_By_Code",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BhvFinding {
    pub severity: BhvSeverity,
    pub problem: BhvProblem,
    pub record: BhvRecordKind,
    pub place: BhvPlace,
    pub args: Vec<i32>,
}

/// What there is outside of the file. A check is left out when its data isn't loaded.
#[derive(Debug, Clone, Copy, Default)]
pub struct BhvCheckContext<'a> {
    /// The animations in the TAE files of the character.
    pub tae_animations: Option<&'a HashSet<i64>>,
    /// The IDs of the rows of BehaviorChangeStateMatrixParam.
    pub change_state_matrix_rows: Option<&'a HashSet<i32>>,
    /// The IDs of the rows of SpEffectParam.
    pub sp_effect_rows: Option<&'a HashSet<i32>>,
}

/// The problems of a file, errors first.
pub fn check(bhv: &Bhv, context: &BhvCheckContext) -> Vec<BhvFinding> {
    let mut checking = Checking { bhv, context, found: Vec::new(), is_entered: vec![false; bhv.states.len()] };
    checking.states();
    checking.preamble();
    checking.animations();
    for (state, is_entered) in checking.is_entered.iter().enumerate() {
        if !is_entered {
            let place = BhvPlace::State { state };
            checking.found.push(finding(BhvProblem::EnteredByCode, BhvRecordKind::StateBody, place, &[]));
        }
    }
    checking.found.sort_by_key(|finding| finding.severity);
    checking.found
}

fn finding(problem: BhvProblem, record: BhvRecordKind, place: BhvPlace, args: &[i32]) -> BhvFinding {
    BhvFinding { severity: problem.severity(), problem, record, place, args: args.to_vec() }
}

fn number(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

struct Checking<'a> {
    bhv: &'a Bhv,
    context: &'a BhvCheckContext<'a>,
    found: Vec<BhvFinding>,
    /// By state: whether another state leads to it, or the preamble has it.
    is_entered: Vec<bool>,
}

impl Checking<'_> {
    fn add(&mut self, problem: BhvProblem, record: BhvRecordKind, place: BhvPlace, args: &[i32]) {
        self.found.push(finding(problem, record, place, args));
    }

    fn states(&mut self) {
        let bhv = self.bhv;
        let mut first_with_id = HashMap::new();
        for (state, item) in bhv.states.iter().enumerate() {
            let place = BhvPlace::State { state };
            let first = *first_with_id.entry(item.id).or_insert(state);
            if first != state {
                let args = [item.id.into(), number(first)];
                self.add(BhvProblem::DuplicateStateId, BhvRecordKind::StateBody, place, &args);
            }
            for offset in body_animation_slots(bhv) {
                let Some(animation) = read_i16(&item.body, offset).map(i32::from) else { continue };
                let count = number(bhv.animations.len());
                if animation >= count || animation < -1 {
                    let args = [number(offset), animation, count];
                    self.add(BhvProblem::AnimationOutOfRange, BhvRecordKind::StateBody, place, &args);
                }
            }
            for transition in 0..item.transitions.len() {
                self.transition(state, transition);
            }
        }
    }

    fn transition(&mut self, state: usize, transition: usize) {
        let bhv = self.bhv;
        let place = BhvPlace::Transition { state, transition };
        let item = &bhv.states[state].transitions[transition];
        let target = usize::try_from(item.target_state_index).ok().filter(|target| *target < bhv.states.len());
        match target {
            None => {
                let args = [item.target_state_index, number(bhv.states.len())];
                self.add(BhvProblem::TargetOutOfRange, BhvRecordKind::TransitionParams, place, &args);
            }
            Some(target) if target == state => {
                self.add(BhvProblem::SelfTransition, BhvRecordKind::TransitionParams, place, &[]);
            }
            Some(target) => self.is_entered[target] = true,
        }
        if let (true, Some(row)) = (bhv.version >= 10, read_i32(&item.params, v12::PARAMS_CHANGE_STATE_MATRIX_ID)) {
            if row != 0 && self.context.change_state_matrix_rows.is_some_and(|rows| !rows.contains(&row)) {
                self.add(BhvProblem::MissingChangeStateMatrix, BhvRecordKind::TransitionParams, place, &[row]);
            }
        }
        for (condition, item) in item.conditions.iter().enumerate() {
            let place = BhvPlace::Condition { state, transition, condition };
            if item.r#type == 0 && item.data.is_empty() {
                self.add(BhvProblem::EmptyType0Condition, BhvRecordKind::ConditionData, place, &[]);
            }
            if item.r#type != 43 || bhv.version == 10 {
                continue;
            }
            let row = read_i32(&item.data, v12::CONDITION43_SP_EFFECT_ID).filter(|row| *row > 0);
            if let (Some(row), Some(rows)) = (row, self.context.sp_effect_rows) {
                if !rows.contains(&row) {
                    self.add(BhvProblem::MissingSpEffect, BhvRecordKind::ConditionData, place, &[row]);
                }
            }
        }
    }

    fn preamble(&mut self) {
        let count = self.bhv.states.len();
        for offset in preamble_state_slots(self.bhv) {
            let Some(state) = read_i16(&self.bhv.preamble, offset) else { continue };
            match usize::try_from(state) {
                Ok(state) if state < count => self.is_entered[state] = true,
                Err(_) if state == -1 => {}
                _ => {
                    let args = [number(offset), state.into(), number(count)];
                    self.add(BhvProblem::PreambleStateOutOfRange, BhvRecordKind::Preamble, BhvPlace::File, &args);
                }
            }
        }
    }

    /// Before version 10 the numbers match the TAE files only half of the time, so they mean something else there.
    fn animations(&mut self) {
        let Some(known) = self.context.tae_animations.filter(|_| self.bhv.version >= 10) else { return };
        let bhv = self.bhv;
        let ids = || animation_fields(bhv).iter().filter(|field| field.refers == Some(BhvRefKind::TaeAnimation));
        for (animation, record) in bhv.animations.iter().enumerate() {
            for field in ids() {
                let Some(id) = read_i32(record, field.offset).filter(|id| *id >= 0) else { continue };
                if !known.contains(&id.into()) {
                    let (place, args) = (BhvPlace::Animation { animation }, [id, number(field.offset)]);
                    self.add(BhvProblem::MissingTaeAnimation, BhvRecordKind::Animation, place, &args);
                }
            }
        }
    }
}
