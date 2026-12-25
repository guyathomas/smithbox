//! `behavior/uses`: what uses the selected object, event or variable. Selecting a row shows it in the outline.

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{ListRow, ListSource, Project, Registry, Result};
use serde::Deserialize;
use serde_json::Value as Json;

use super::state::navigate;
use super::{index_of, BehaviorContents, Shown};
use crate::behavior_core::{EventUse, EventUseKind};
use crate::doc_model::{gone, IndexRole, Place};
use crate::editor_ui::args;

pub(super) fn register(r: &mut Registry) {
    r.list("behavior/uses", Arc::new(Uses));
}

/// `{ view }`. The rows are numbered from 1. Cells for an object: one that refers to it, the field, and the node of the outline that
/// is above it, which is empty for a node. For an event: the end of the key of its kind, where it is, the field, and `1` for
/// a transition. For a variable: the object that is bound to it, and the path of the field.
struct Uses;

#[derive(Deserialize)]
struct Args {
    view: u32,
}

/// Something that uses what is selected.
struct Use {
    cells: Vec<String>,
    of: UseOf,
    /// What to show in the outline.
    target: Place,
}

/// What to take away so that it isn't used there.
#[derive(Debug, Clone)]
pub(super) enum UseOf {
    Object {
        parent: Place,
        child: Place,
    },
    /// On an event.
    Transition(Place),
    /// One with the index of an event.
    Field {
        owner: Place,
        field: String,
    },
    /// To a variable.
    Binding {
        object: Place,
        binding: Place,
    },
}

fn key(kind: EventUseKind) -> &'static str {
    match kind {
        EventUseKind::Transition => "Transition",
        EventUseKind::Wildcard => "Wildcard",
        EventUseKind::StateMachine => "StateMachineField",
        EventUseKind::Notify => "Notify",
    }
}

impl Shown<'_> {
    fn event_use(&self, event: &EventUse) -> Use {
        let behavior = self.behavior();
        let to = event.machine.as_ref().filter(|_| event.is_transition());
        let to = to.and_then(|machine| behavior.state(machine, event.to)).or_else(|| event.from.clone());
        let field = behavior.record(&event.owner).map(|record| format!("m_{}", record.ty().fields()[event.field].name));
        let is_transition = if event.is_transition() { "1" } else { "" };
        let of = match behavior.record(&event.owner) {
            Some(record) if !event.is_transition() => {
                let field = record.ty().fields()[event.field].name.to_string();
                UseOf::Field { owner: event.owner.clone(), field }
            }
            _ => UseOf::Transition(event.owner.clone()),
        };
        Use {
            of,
            cells: vec![
                key(event.kind).to_owned(),
                behavior.describe_event_use(event),
                field.unwrap_or_default(),
                is_transition.to_owned(),
            ],
            target: to.unwrap_or_else(|| event.owner.clone()),
        }
    }

    fn holder(&self, object: &Place, parent: &Place) -> Use {
        let behavior = self.behavior();
        let via = match behavior.is_outline_node(parent) {
            true => String::new(),
            false => behavior.outline_node(parent).map_or_else(|| "-".to_owned(), |node| behavior.outline_label(&node)),
        };
        let field = behavior.field_of(parent, object).unwrap_or_else(|| "?".to_owned());
        Use {
            cells: vec![behavior.label(parent), field, via],
            of: UseOf::Object { parent: parent.clone(), child: object.clone() },
            target: parent.clone(),
        }
    }

    fn uses(&self) -> Vec<Use> {
        let Some(chosen) = self.chosen() else { return Vec::new() };
        let index = index_of(&chosen).unwrap_or(-1);
        match self.state.contents.role() {
            Some(IndexRole::Event) => {
                let uses = self.event_uses();
                let uses = usize::try_from(index).ok().and_then(|index| uses.get(index).cloned());
                uses.iter().flatten().map(|event| self.event_use(event)).collect()
            }
            Some(_) => {
                let behavior = self.behavior();
                let bindings = behavior.bindings_to(index, false).into_iter();
                let bound = |(object, binding): (Place, Place)| Use {
                    cells: vec![behavior.label(&object), behavior.text(&binding, "memberPath").to_owned()],
                    of: UseOf::Binding { object: object.clone(), binding },
                    target: object,
                };
                bindings.map(bound).collect()
            }
            None => self.symbols.parents(&chosen).map(|parent| self.holder(&chosen, parent)).collect(),
        }
    }

    /// By the row of the list.
    pub(super) fn use_at(&self, row: u32) -> Option<UseOf> {
        let at = (row as usize).checked_sub(1)?;
        self.uses().into_iter().nth(at).map(|one| one.of)
    }

    pub(super) fn use_count(&self) -> usize {
        match (self.state.contents.role(), self.chosen()) {
            (_, None) => 0,
            (None, Some(object)) => self.symbols.parents(&object).len(),
            _ => self.uses().len(),
        }
    }
}

impl ListSource for Uses {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let Args { view } = args(of)?;
        let shown = Shown::of(project, view)?.filter(|shown| shown.state.contents != BehaviorContents::Objects);
        let Some(shown) = shown else { return Ok(ListContent::default()) };
        Ok(ListContent { rows: (1..=shown.use_count() as u32).collect(), docs: vec![shown.doc.id] })
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let Args { view } = args(of)?;
        let mut uses = Shown::of(project, view)?.map(|shown| shown.uses()).unwrap_or_default();
        let cells = |row: &u32| uses.get_mut((*row as usize).checked_sub(1)?).map(|one| std::mem::take(&mut one.cells));
        let mut cells = cells;
        Ok(rows
            .iter()
            .map(|row| cells(row).map_or_else(|| ListRow::gone(*row), |cells| ListRow::new(*row, cells)))
            .collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let Args { view } = args(of)?;
        let Some(row) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
        let at = (row as usize).checked_sub(1).ok_or_else(gone)?;
        let target = Shown::need(project, view)?.uses().into_iter().nth(at).ok_or_else(gone)?.target;
        navigate(project, view, &target)
    }
}
