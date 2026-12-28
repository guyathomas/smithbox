mod compare;
mod value_text;

pub(crate) use value_text::{enum_names, value_text};

use sb_contract::Result;
use sb_havok::Value;
use sb_settings::Localization;

use crate::doc_model::{Draft, Place};

/// An event, a variable or an object with a name that a mod adds, removes or changes.
#[derive(Debug, Clone, PartialEq)]
pub struct BehaviorChange {
    pub subject: Subject,
    pub status: ChangeStatus,
    /// `event`, `variable`, or the class that C# gives the object.
    pub class: &'static str,
    pub name: String,
    /// What differs, when it is in both files.
    pub fields: Vec<FieldChange>,
}

/// What a change is about, and where that is in the mod's file. `None` for what the mod removes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    Event(Option<i32>),
    Variable(Option<i32>),
    Object(Option<Place>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeStatus {
    Added,
    Removed,
    Modified,
}

/// A field that differs from the game's.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldChange {
    /// `m_transitions[3].m_eventId`. For variables it starts with `info`, `bounds` or `initial`.
    pub path: String,
    pub old: FieldText,
    pub new: FieldText,
    pub revert: Revert,
}

/// What a field has, for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldText {
    Nothing,
    /// A list with this many elements.
    Entries(usize),
    /// A value, the name of an event or a variable, or an object.
    Text(String),
}

/// How a field can go back to what the game has.
#[derive(Debug, Clone, PartialEq)]
pub enum Revert {
    /// By this value there. For an event or a variable it is the number that the name has in the mod's file.
    To(Place, Value),
    /// Not at all, because the mod's file doesn't have the event or variable.
    Missing,
    /// Not at all, because an object or the length of a list differs.
    Structure,
}

impl FieldText {
    pub fn text(&self, words: &Localization) -> String {
        match self {
            Self::Nothing => words.get("HAVOK_Changes_None").to_string(),
            Self::Entries(count) => words.format("HAVOK_Changes_Entries", &[count]),
            Self::Text(text) => text.clone(),
        }
    }
}

impl FieldChange {
    /// Puts the field back to what the game has, if that is possible. The draft must be one of the document that was compared.
    pub fn put_back(&self, draft: &mut Draft) -> Result<()> {
        match &self.revert {
            Revert::To(place, value) => draft.set(place, value.clone()),
            Revert::Missing | Revert::Structure => Ok(()),
        }
    }
}
