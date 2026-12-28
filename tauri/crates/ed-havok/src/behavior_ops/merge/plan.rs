//! A change carries the source and destination positions, never an absolute index into a
//! different graph. Edits relocate those positions after each earlier operation.
use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{AppError, Result};
use sb_havok::{HavokDocument, ObjectId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::index::Entry;
use crate::behavior_core::Symbols;
use crate::doc_model::Place;

#[derive(Debug)]
pub(super) struct Plan {
    pub source: Arc<HavokDocument>,
    pub symbols: Arc<Symbols>,
    /// Source pointers to named objects already present on our side.
    pub aliases: HashMap<ObjectId, ObjectId>,
    pub changes: Vec<Change>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Owner {
    Event(Arc<str>),
    Variable(Arc<str>),
    Object(Place, Arc<str>),
}

impl Owner {
    pub fn text(&self) -> String {
        match self {
            Self::Event(name) => format!("Event {name}"),
            Self::Variable(name) => format!("Variable {name}"),
            Self::Object(_, label) => label.to_string(),
        }
    }
}

#[derive(Debug)]
pub(super) struct Change {
    pub owner: Owner,
    pub path: String,
    pub values: [String; 3],
    pub action: Action,
    pub rule: Rule,
}

#[derive(Debug)]
pub(super) enum Action {
    AddEvent,
    DeleteEvent,
    AddVariable(i32),
    DeleteVariable,
    Retype(i32),
    Field { source: Place, destination: Place },
    Insert { source: Place, list: Place, order: Arc<[Entry]>, at: usize, append: bool, state: bool },
    Remove { item: Place },
    Reorder { list: Place, order: Vec<Entry> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rule {
    Always,
    Conflict,
    Optional(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
pub(super) enum BehaviorMergeChoice {
    #[default]
    Default,
    Ours,
    Theirs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub(super) enum BehaviorMergeKind {
    Add,
    Field,
    Conflict,
    Insert,
    Restore,
    Remove,
    Reorder,
}

impl Change {
    pub fn kind(&self) -> BehaviorMergeKind {
        use BehaviorMergeKind::*;
        match self.action {
            Action::AddEvent | Action::AddVariable(_) if self.rule == Rule::Always => Add,
            Action::AddVariable(_) => Restore,
            Action::Insert { .. } if self.rule == Rule::Optional(false) => Restore,
            Action::Insert { .. } => Insert,
            Action::DeleteEvent | Action::DeleteVariable | Action::Remove { .. } => Remove,
            Action::Reorder { .. } => Reorder,
            Action::Retype(_) | Action::Field { .. } if self.rule == Rule::Conflict => Conflict,
            Action::Retype(_) | Action::Field { .. } => Field,
            Action::AddEvent => Add,
        }
    }
}

#[derive(Debug, Default, Clone)]
pub(super) struct Choices {
    pub strategy: BehaviorMergeChoice,
    pub items: HashMap<Owner, BehaviorMergeChoice>,
    pub rows: HashMap<usize, BehaviorMergeChoice>,
}

impl Choices {
    pub fn effective(&self, id: usize, change: &Change) -> BehaviorMergeChoice {
        use BehaviorMergeChoice::*;
        if change.rule == Rule::Always {
            return Theirs;
        }
        if let Some(&choice) = self.rows.get(&id).filter(|&&c| c != Default) {
            return choice;
        }
        match change.rule {
            Rule::Always | Rule::Optional(true) => Theirs,
            Rule::Optional(false) => Ours,
            Rule::Conflict => self.items.get(&change.owner).copied().filter(|c| *c != Default).unwrap_or(self.strategy),
        }
    }

    pub fn selected<'a>(&self, plan: &'a Plan) -> Result<Vec<&'a Change>> {
        let mut chosen = Vec::new();
        for (id, change) in plan.changes.iter().enumerate() {
            match self.effective(id, change) {
                BehaviorMergeChoice::Ours => (),
                BehaviorMergeChoice::Theirs => chosen.push(change),
                BehaviorMergeChoice::Default => {
                    return Err(AppError::refused("Resolve the behavior merge conflicts before applying."))
                }
            }
        }
        Ok(chosen)
    }
}
