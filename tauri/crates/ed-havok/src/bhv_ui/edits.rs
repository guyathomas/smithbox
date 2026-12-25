//! Adding, copying, moving and deleting objects (the menus of `BhvStructureEdits.cs`).

use sb_contract::{AppError, Registry};
use sb_edit::Edit;
use serde::Deserialize;
use ts_rs::TS;

use crate::bhv_backend::{delete_question, BhvChange, BhvEdit, BhvSelection, BhvValue, HISTORY};
use sb_contract::DocId;

pub(super) fn register(r: &mut Registry) {
    // Any object of the project: a file, by its document, or something in it
    r.edit("bhv/select", |project, object: u32| {
        project.take_back()?;
        BhvSelection::select(project, object)
    });
    // Null when nobody is asked, as for a transition
    r.query("bhv/delete/question", |project, object: u32| delete_question(project, object));
    r.edit("bhv/edit", |project, edit: BhvUiEdit| {
        project.take_back()?;
        match BhvChange::new(project, edit.into())? {
            Some(change) => project.execute(HISTORY, Box::new(change)).map(|_| ()),
            None => Ok(()),
        }
    });
}

/// An edit of the menus. What was made or moved is selected after it.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(tag = "kind")]
enum BhvUiEdit {
    AddState {
        file: DocId,
    },
    AddAnimation {
        file: DocId,
    },
    /// Without a target it leads to the state itself.
    AddTransition {
        state: u32,
        target: Option<u32>,
    },
    /// It leads to another state: the one with this index.
    Retarget {
        transition: u32,
        target: i32,
    },
    AddCondition {
        transition: u32,
    },
    Duplicate {
        object: u32,
    },
    Delete {
        object: u32,
    },
    /// So many places on in the file.
    Move {
        object: u32,
        by: i32,
    },
}

impl From<BhvUiEdit> for BhvEdit {
    fn from(edit: BhvUiEdit) -> Self {
        match edit {
            BhvUiEdit::AddState { file } => Self::AddState { file },
            BhvUiEdit::AddAnimation { file } => Self::AddAnimation { file },
            BhvUiEdit::AddTransition { state, target } => Self::AddTransition { state, target },
            BhvUiEdit::Retarget { transition, target } => {
                Self::Value { object: transition, value: BhvValue::TransitionTarget, to: target }
            }
            BhvUiEdit::AddCondition { transition } => Self::AddCondition { transition },
            BhvUiEdit::Duplicate { object } => Self::Duplicate { object },
            BhvUiEdit::Delete { object } => Self::Delete { object },
            BhvUiEdit::Move { object, by } => Self::Move { object, by: by as isize },
        }
    }
}

pub(super) fn gone() -> AppError {
    AppError::not_found("The object isn't there any more")
}

/// The bytes of `0A FF 12` or `0aff12`; everything but hex digits is left out, as in C#. `None` for no digits and for an odd
/// number of them.
pub(super) fn parse_bytes(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<_> = text.chars().filter_map(|c| c.to_digit(16)).collect();
    let is_whole = !digits.is_empty() && digits.len().is_multiple_of(2);
    is_whole.then(|| digits.as_chunks::<2>().0.iter().map(|[high, low]| (high * 16 + low) as u8).collect())
}
