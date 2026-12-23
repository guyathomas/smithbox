use sb_contract::{HistoryId, Registry, StepId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::history::Edit;

pub fn register(r: &mut Registry) {
    r.edit("edit/undo", |project, history: HistoryId| project.undo(history));
    r.edit("edit/redo", |project, history: HistoryId| project.redo(history));
    r.edit("edit/undo-to", |project, args: StepOf| project.undo_to(args.history, args.step));
    r.edit("edit/redo-to", |project, args: StepOf| project.redo_to(args.history, args.step));
    r.query("edit/steps", |project, history: HistoryId| Ok(project.steps(history)));
    r.edit("live/cancel", |project, history: HistoryId| project.cancel_live(history));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct StepOf {
    #[serde(flatten)]
    pub history: HistoryId,
    pub step: StepId,
}

/// A history changes with every `doc-changed` whose cause names it, and with `view-changed` `History` of its view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Steps {
    pub version: u32,
    /// Why nothing can be edited, undone or redone right now.
    pub refused: Option<String>,
    /// The latest first.
    pub undo: Vec<StepInfo>,
    /// The next one first.
    pub redo: Vec<StepInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StepInfo {
    pub id: StepId,
    pub name: String,
    pub details: Option<String>,
}
