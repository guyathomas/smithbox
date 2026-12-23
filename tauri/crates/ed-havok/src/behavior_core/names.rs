use sb_havok::Value;

use super::symbols::Behavior;
use crate::doc_model::IndexRole;

/// A list of names that numbers in a behavior file stand for.
#[derive(Debug, Clone, Copy, Default)]
pub struct Names<'a>(&'a [Value]);

impl<'a> Names<'a> {
    /// Those of a list of texts.
    pub fn new(values: &'a [Value]) -> Self {
        Self(values)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The name with a number. `None` when it is outside of the list, and nothing for one that is null.
    pub fn get(&self, index: i32) -> Option<&'a str> {
        self.0.get(usize::try_from(index).ok()?).map(name)
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &'a str> + DoubleEndedIterator + Clone {
        self.0.iter().map(name)
    }

    /// Which copy of its name an entry is: 0 for the first. Dark Souls 3 and Sekiro have names of events more than once, such as
    /// `State00_WC`.
    pub fn occurrence_of(&self, index: i32) -> usize {
        let Some(name) = self.get(index) else { return 0 };
        self.iter().take(index as usize).filter(|other| *other == name).count()
    }

    /// The number of a copy of a name, or of the first when there are fewer. So a field keeps its own copy when it goes to
    /// another file with the same names.
    pub fn index_of(&self, name: &str, occurrence: usize) -> Option<i32> {
        let mut copies = self.iter().enumerate().filter(|(_, other)| *other == name).map(|(index, _)| index as i32);
        let first = copies.next()?;
        if occurrence == 0 {
            return Some(first);
        }
        Some(copies.nth(occurrence - 1).unwrap_or(first))
    }
}

fn name(value: &Value) -> &str {
    match value {
        Value::String(Some(name)) => name,
        _ => "",
    }
}

impl<'a> Behavior<'a> {
    /// The names that a field with this role has a number of. `None` for states, whose names depend on the state machine, and
    /// for animations in files that have no list of them.
    pub fn names(&self, role: IndexRole) -> Option<Names<'a>> {
        let field = match role {
            IndexRole::Event => "eventNames",
            IndexRole::Variable => "variableNames",
            IndexRole::CharacterProperty => "characterPropertyNames",
            IndexRole::Animation => "animationNames",
            IndexRole::State => return None,
        };
        self.record(&self.symbols.string_data)?.list(field).ok().map(Names)
    }

    pub fn event_name(&self, index: i32) -> Option<&'a str> {
        self.names(IndexRole::Event)?.get(index)
    }

    /// The number of the first event with this name.
    pub fn find_event(&self, name: &str) -> Option<i32> {
        self.names(IndexRole::Event)?.index_of(name, 0)
    }

    pub fn variable_name(&self, index: i32) -> Option<&'a str> {
        self.names(IndexRole::Variable)?.get(index)
    }
}
