//! The types of edits and undo. `sb-edit` adds the methods that run them to [`Project`].

use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

use crate::editor::editor_id;
use crate::host::Project;
use crate::Result;

/// An open document. One of the project's ids, like those of the objects in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub struct DocId(pub u32);

/// One step in a history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub struct StepId(pub u32);

/// An undo history belongs to one view of an editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
pub struct HistoryId {
    #[ts(type = "string")]
    pub editor: &'static str,
    pub view: u32,
}

#[derive(Deserialize)]
struct SentHistoryId {
    editor: String,
    view: u32,
}

impl<'de> Deserialize<'de> for HistoryId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let sent = SentHistoryId::deserialize(deserializer)?;
        let editor = editor_id(&sent.editor);
        let editor =
            editor.ok_or_else(|| serde::de::Error::custom(format!("there is no editor \"{}\"", sent.editor)))?;
        Ok(Self { editor, view: sent.view })
    }
}

/// One undoable edit. It acts on the whole project, so one step can change a param and a text.
pub trait Action: Send + Sync {
    /// Makes the change. Check everything first: an action that returns an error must leave the data as it was.
    /// `redo` is true when it was undone before; it then puts back the very objects it made the first time.
    fn apply(&mut self, project: &mut Project, redo: bool) -> Result<Changes>;

    fn undo(&mut self, project: &mut Project) -> Result<Changes>;

    fn describe(&self) -> Description;

    /// Opts this action into selective undo. Actions with distinct IDs in
    /// the same history must commute in either direction. Use only for
    /// edits of one stable object that have no effect on other objects.
    /// A group, structural edit or any other action is a barrier by default.
    fn independent_object(&self) -> Option<u32> {
        None
    }
}

/// What an action changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    /// Every document it touched. Unloading one of them drops the step.
    pub docs: Vec<DocId>,
    pub ids: ChangedIds,
    pub reveal: Option<Reveal>,
}

/// The objects that changed, were added or were removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub enum ChangedIds {
    /// Any object of the documents.
    All,
    These(Vec<u32>),
}

impl Default for ChangedIds {
    fn default() -> Self {
        Self::These(Vec::new())
    }
}

/// Selects these objects afterwards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Reveal {
    #[ts(type = "string")]
    pub editor: &'static str,
    pub view: u32,
    pub objects: Vec<u32>,
}

/// How the history list and the undo menu call a step.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Description {
    pub name: String,
    /// For the tooltip, such as the whole script of a mass edit.
    pub details: Option<String>,
}

impl Description {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), details: None }
    }
}
