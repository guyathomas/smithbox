//! What every page asks for first.

use sb_contract::{DocId, Registry};
use sb_edit::Edit;
use sb_project::vfs::ProjectFiles;
use sb_scripts::bhv::Bhv;
use serde::Serialize;
use ts_rs::TS;

use super::{number, selection, words};
use crate::bhv_backend::labels::state_label;
use crate::bhv_backend::{BhvBank, BhvPlace};

pub(super) fn register(r: &mut Registry) {
    r.query("bhv/info", |project, (): ()| {
        let bank = project.parts.get::<BhvBank>()?;
        let mut info = BhvInfo { has_binders: !bank.binders().is_empty(), ..BhvInfo::default() };
        let selection = selection(project);
        let Some(doc) = selection.file() else { return Ok(info) };
        let file = bank.file(doc)?;
        let bhv = &**file.bhv();
        let counts = BhvCounts::of(bhv);
        let at = |place: BhvPlace| {
            let object = file.object(place)?;
            let (index, count) = siblings(bhv, place);
            Some(BhvSelected { object, place, index, count, parent: file.object(place.parent())? })
        };
        info.file = Some(BhvShown {
            doc,
            name: file.name().to_owned(),
            binder: bank.binder_of(doc)?.name.clone(),
            is_unsaved: project.documents().is_unsaved(doc),
            version: bhv.version.into(),
            counts,
        });
        info.state = selection.state().and_then(|state| at(BhvPlace::State { state }));
        info.state_label = selection.state().map(|state| state_label(bhv, number(state), &words(project)));
        let state = selection.state().and_then(|state| bhv.states.get(state));
        info.leaving = state.map_or(0, |state| state.transitions.len());
        info.target = selection.target().and_then(at);
        Ok(info)
    });
    // Another number whenever it may have become known how a file compares with the game's, for which there is no event
    r.query("bhv/status-version", |project, (): ()| {
        Ok(project.parts.get::<BhvBank>()?.status_version(project.parts.get::<ProjectFiles>()?))
    });
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BhvInfo {
    /// Whether the project has binders with behaviors at all.
    has_binders: bool,
    file: Option<BhvShown>,
    /// The state whose transitions are shown. It stays when an animation is selected.
    state: Option<BhvSelected>,
    state_label: Option<String>,
    /// How many transitions leave that state.
    leaving: usize,
    /// What the Properties window shows, and what the Edit menu is for.
    target: Option<BhvSelected>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BhvShown {
    doc: DocId,
    name: String,
    binder: String,
    is_unsaved: bool,
    version: i32,
    counts: BhvCounts,
}

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct BhvCounts {
    pub states: usize,
    pub transitions: usize,
    pub conditions: usize,
    pub animations: usize,
}

impl BhvCounts {
    pub fn of(bhv: &Bhv) -> Self {
        let transitions = || bhv.states.iter().flat_map(|state| &state.transitions);
        Self {
            states: bhv.states.len(),
            transitions: transitions().count(),
            conditions: transitions().map(|transition| transition.conditions.len()).sum(),
            animations: bhv.animations.len(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BhvSelected {
    /// Its id, for edits.
    object: u32,
    place: BhvPlace,
    /// Which one it is in its list, and how many there are.
    index: usize,
    count: usize,
    /// What it is in: the state of a transition, the transition of a condition, and else the file.
    parent: u32,
}

/// Where an object is in its list, and how long that is.
pub(super) fn siblings(bhv: &Bhv, place: BhvPlace) -> (usize, usize) {
    match place {
        BhvPlace::File => (0, 1),
        BhvPlace::State { state } => (state, bhv.states.len()),
        BhvPlace::Transition { transition, .. } => {
            (transition, place.state(bhv).map_or(0, |state| state.transitions.len()))
        }
        BhvPlace::Condition { condition, .. } => {
            (condition, place.transition(bhv).map_or(0, |transition| transition.conditions.len()))
        }
        BhvPlace::Animation { animation } => (animation, bhv.animations.len()),
        BhvPlace::StructC { index } => (index, bhv.struct_cs.len()),
        BhvPlace::StructD { index } => (index, bhv.struct_ds.len()),
        BhvPlace::StructDA { index, da } => (da, bhv.struct_ds.get(index).map_or(0, |item| item.struct_das.len())),
    }
}
