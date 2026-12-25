//! `behavior/names`: the events or the variables of a behavior (`HavokEventView.cs`, `HavokVariableView.cs`).

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{DocId, ListRow, ListSource, Project, Registry, Result, VanillaStatus};
use sb_core::filter::Candidate;
use serde::Deserialize;
use serde_json::Value as Json;

use super::state::pick;
use super::{index_of, BehaviorContents, Shown};
use crate::behavior_core::{Behavior, EventUse, FileChanges, Symbols};
use crate::doc_model::{gone, HavokMeta, IndexRole, Place};
use crate::editor_ui::{args, flag, text, Search};
use crate::scripts::is_named;

pub(super) fn register(r: &mut Registry) {
    r.list("behavior/names", Arc::new(Names));
}

/// Of which file, of which of its two lists, and where in it.
pub(crate) type NameRow = (DocId, IndexRole, u32);

/// Which events the list has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
enum EventFilter {
    #[default]
    All,
    Used,
    Unused,
    Duplicates,
    NamedByScript,
    NotNamedByScript,
}

/// `{ view, contents, text, exact, events }`. Cells: the index, the name, where an event leads or how often it is used, and `1` for
/// one whose name another has too, and `1` for one that a script names.
struct Names;

#[derive(Deserialize)]
struct Args {
    view: u32,
    contents: BehaviorContents,
    #[serde(flatten)]
    search: Search,
    #[serde(default)]
    events: EventFilter,
}

impl Shown<'_> {
    pub(super) fn event_uses(&self) -> Arc<Vec<Vec<EventUse>>> {
        Symbols::event_uses(self.doc, &HavokMeta::of(&self.project.shared))
    }
}

/// The names that more than one event has. Files of Dark Souls 3 have some.
struct Duplicates(HashSet<String>);

pub(super) fn duplicates(shown: &Shown) -> impl Fn(&str) -> bool {
    let found = shown.doc.by_changes(|_| {
        let names = shown.behavior().names(IndexRole::Event).unwrap_or_default();
        let mut seen = HashSet::new();
        Duplicates(names.iter().filter(|name| !seen.insert(*name)).map(str::to_owned).collect())
    });
    move |name| found.0.contains(name)
}

pub(super) fn has_duplicates(shown: &Shown) -> bool {
    let is_double = duplicates(shown);
    shown.behavior().names(IndexRole::Event).unwrap_or_default().iter().any(is_double)
}

/// The names of the states that the transitions of an event lead to.
fn leads_to(behavior: &Behavior, uses: &[EventUse]) -> String {
    let to = |event: &EventUse| behavior.state_name(event.machine.as_ref()?, event.to);
    uses.iter().filter(|event| event.is_transition()).filter_map(to).collect::<Vec<_>>().join(" ")
}

/// Where the only transition of an event leads, or how many uses there are.
fn suffix(project: &Project, behavior: &Behavior, uses: &[EventUse]) -> String {
    let count = uses.len().to_string();
    match uses {
        [] => String::new(),
        [event] if event.is_transition() => {
            let machine = event.machine.as_ref();
            let name = machine.map(|machine| behavior.text(machine, "name")).filter(|name| !name.is_empty());
            let to = machine.and_then(|machine| behavior.state_name(machine, event.to));
            format!("→ {} › {}", name.unwrap_or("?"), to.map_or_else(|| format!("#{}", event.to), str::to_owned))
        }
        _ if uses.iter().any(EventUse::is_transition) => text(project, "HAVOK_EventView_Suffix_Uses", &[&count]),
        _ => text(project, "HAVOK_EventView_Suffix_Notify", &[&count]),
    }
}

fn status(changes: &FileChanges, role: IndexRole, index: u32) -> VanillaStatus {
    match role {
        IndexRole::Event => changes.event(index as i32),
        _ => changes.variable(index as i32),
    }
}

/// The name that a row stands for.
fn place(shown: &Shown, row: u32) -> Option<Place> {
    let (doc, role, index) = shown.views.name_rows.of(row)?;
    let place = shown.names_of(role)?.item(index as usize);
    (doc == shown.doc.id && shown.is_there(&place)).then_some(place)
}

/// The row of a name in its list.
pub(super) fn row_of(shown: &Shown, role: IndexRole, name: &Place) -> Option<u32> {
    let index = u32::try_from(index_of(name)?).ok()?;
    Some(shown.views.name_rows.id(shown.project, &(shown.doc.id, role, index)))
}

impl ListSource for Names {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let Args { view, contents, search, events } = args(of)?;
        let role = contents.role().ok_or_else(gone)?;
        let Some(shown) = Shown::of(project, view)? else { return Ok(ListContent::default()) };
        let (behavior, changes) = (shown.behavior(), shown.changes()?);
        let uses = (role == IndexRole::Event).then(|| shown.event_uses());
        let is_double = duplicates(&shown);
        let is_named = is_named(project, shown.file);
        let filter = search.filter();
        let has = |index: u32, name: &str| {
            let uses = uses.as_ref().and_then(|uses| uses.get(index as usize)).map(Vec::as_slice).unwrap_or_default();
            let is_kept = match events {
                _ if role != IndexRole::Event => true,
                EventFilter::All => true,
                EventFilter::Used => !uses.is_empty(),
                EventFilter::Unused => uses.is_empty(),
                EventFilter::Duplicates => is_double(name),
                EventFilter::NamedByScript => is_named(name),
                EventFilter::NotNamedByScript => !is_named(name),
            };
            if !is_kept || filter.is_empty() {
                return is_kept;
            }
            let (number, states) = (index.to_string(), leads_to(&behavior, uses));
            let status = || status(&changes, role, index);
            filter.matches(&Candidate::new(name).alias(&number).secondary(&states).status(&status))
        };
        let names = behavior.names(role).unwrap_or_default();
        let found = (0..).zip(names.iter()).filter(|(index, name)| has(*index, name));
        let rows = found.map(|(index, _)| shown.views.name_rows.id(project, &(shown.doc.id, role, index))).collect();
        Ok(ListContent { rows, docs: vec![shown.doc.id] })
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let Args { view, contents, .. } = args(of)?;
        let role = contents.role().ok_or_else(gone)?;
        let Some(shown) = Shown::of(project, view)? else {
            return Ok(rows.iter().copied().map(ListRow::gone).collect());
        };
        let (behavior, changes) = (shown.behavior(), shown.changes()?);
        let uses = (role == IndexRole::Event).then(|| shown.event_uses());
        let (is_double, is_named) = (duplicates(&shown), is_named(project, shown.file));
        let picked: Vec<_> = shown.picked(contents).iter().filter_map(index_of).collect();
        let names = behavior.names(role).unwrap_or_default();
        let row = |id: &u32| {
            let index = shown.views.name_rows.of(*id).filter(|(doc, ..)| *doc == shown.doc.id).map(|(.., index)| index);
            let found = index.and_then(|index| Some((index, names.get(i32::try_from(index).ok()?)?)));
            let Some((index, name)) = found else { return ListRow::gone(*id) };
            let uses = uses.as_ref().and_then(|uses| uses.get(index as usize));
            let cells = vec![
                index.to_string(),
                name.to_owned(),
                uses.map(|uses| suffix(project, &behavior, uses)).unwrap_or_default(),
                flag(uses.is_some() && is_double(name)),
                flag(uses.is_some() && is_named(name)),
            ];
            ListRow {
                vanilla: status(&changes, role, index),
                selected: picked.contains(&(index as i32)),
                active: picked.last() == Some(&(index as i32)),
                ..ListRow::new(*id, cells)
            }
        };
        Ok(rows.iter().map(row).collect())
    }

    fn text(&self, project: &Project, of: &Json, row: u32) -> Result<String> {
        let row = self.rows(project, of, &[row])?.pop();
        // One that is gone has no cells
        Ok(row.and_then(|row| row.cells.into_iter().nth(1)).unwrap_or_default())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let Args { view, contents, .. } = args(of)?;
        contents.role().ok_or_else(gone)?;
        pick(project, view, contents, &selection, place)
    }
}
