//! What the open file adds, removes and changes against the game's copy (`HavokBehaviorChangesTool.cs`). The comparison is
//! that by which the lists are coloured.

use std::collections::HashSet;
use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, Description, ListRow, ListSource, Project, Registry, Result, VanillaStatus};
use sb_edit::Edit;
use sb_io::encoding::to_lower_invariant;
use sb_settings::Localization;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::{history, show};
use crate::behavior_core::{BehaviorChange, ChangeIndex, ChangeStatus, FieldChange, FileChanges, Revert, Subject};
use crate::behavior_ui::{show_name, BehaviorContents, OfBehaviorView, Shown};
use crate::doc_model::{gone, HavokAction};
use crate::editor_ui::{args, flag, text};

pub(super) fn register(r: &mut Registry) {
    r.query("behavior/changes", |project, args: OfBehaviorView| info(project, args.view));
    r.edit("behavior/changes/revert", revert);
    r.list("behavior/changes/rows", Arc::new(Rows));
}

/// What is known of the changes of a file. `behavior/changes/load` finds out more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
enum BehaviorChangesState {
    /// Not compared yet.
    Unknown,
    /// The game doesn't have the file.
    New,
    Unchanged,
    /// The game's copy can't be read.
    Unavailable,
    Compared,
    /// It was edited since, so that nothing can be put back until it is compared again.
    Outdated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
struct BehaviorChangesInfo {
    state: BehaviorChangesState,
    /// Of the comparison.
    added: usize,
    removed: usize,
    modified: usize,
    /// How often the file was edited. The list needs it to know that its rows are others.
    version: u32,
}

/// Which changes are listed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, TS)]
enum BehaviorChangesFilter {
    #[default]
    All,
    Events,
    Variables,
    Objects,
}

/// Puts a value back to the game's, or all of an object.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct RevertBehaviorChange {
    view: u32,
    /// Of `behavior/changes/rows`.
    row: u32,
    /// Those of the list with the row.
    version: u32,
}

fn compared(changes: &FileChanges) -> Option<&Arc<ChangeIndex>> {
    match changes {
        FileChanges::Compared(index) | FileChanges::Outdated(index) => Some(index),
        FileChanges::Unknown | FileChanges::New | FileChanges::Unchanged | FileChanges::Unavailable => None,
    }
}

/// `None` when no behavior is shown.
fn info(project: &Project, view: u32) -> Result<Option<BehaviorChangesInfo>> {
    let Some(shown) = Shown::of(project, view)? else { return Ok(None) };
    let changes = shown.changes()?;
    let state = match &changes {
        FileChanges::Unknown => BehaviorChangesState::Unknown,
        FileChanges::New => BehaviorChangesState::New,
        FileChanges::Unchanged => BehaviorChangesState::Unchanged,
        FileChanges::Unavailable => BehaviorChangesState::Unavailable,
        FileChanges::Compared(_) => BehaviorChangesState::Compared,
        FileChanges::Outdated(_) => BehaviorChangesState::Outdated,
    };
    let count = |status| {
        let changes = compared(&changes).into_iter().flat_map(|index| &index.changes);
        changes.filter(|change| change.status == status).count()
    };
    Ok(Some(BehaviorChangesInfo {
        state,
        added: count(ChangeStatus::Added),
        removed: count(ChangeStatus::Removed),
        modified: count(ChangeStatus::Modified),
        version: shown.doc.changes() as u32,
    }))
}

/// A row of the list: a change, or a field of one. The changes have the first ids, the fields of all of them those after.
enum Row<'a> {
    Change(&'a BehaviorChange),
    Field(&'a FieldChange),
}

fn row(changes: &[BehaviorChange], id: u32) -> Option<Row<'_>> {
    let id = id as usize;
    if let Some(change) = changes.get(id) {
        return Some(Row::Change(change));
    }
    changes.iter().flat_map(|change| &change.fields).nth(id - changes.len()).map(Row::Field)
}

fn can_revert(field: &FieldChange) -> bool {
    matches!(field.revert, Revert::To(..))
}

/// `{ view, filter, text, open, version }`, where `open` has the ids of the changes whose fields are listed. Cells of a change:
/// what it did, its class, its name, how many fields differ, and whether values can be put back. Of a field: its path, the
/// game's value, that of the project, and `To`, `Missing` or `Structure` for how it can be put back.
struct Rows;

#[derive(Debug, Clone, Deserialize)]
struct RowArgs {
    view: u32,
    #[serde(default)]
    filter: BehaviorChangesFilter,
    #[serde(default)]
    text: String,
    #[serde(default)]
    open: HashSet<u32>,
}

impl RowArgs {
    fn lists(&self, change: &BehaviorChange, text: &str) -> bool {
        let is_kind = match self.filter {
            BehaviorChangesFilter::All => true,
            BehaviorChangesFilter::Events => matches!(change.subject, Subject::Event(_)),
            BehaviorChangesFilter::Variables => matches!(change.subject, Subject::Variable(_)),
            BehaviorChangesFilter::Objects => matches!(change.subject, Subject::Object(_)),
        };
        is_kind && [&change.name, change.class].iter().any(|part| to_lower_invariant(part).contains(text))
    }
}

impl ListSource for Rows {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let of: RowArgs = args(of)?;
        let Some(shown) = Shown::of(project, of.view)? else { return Ok(ListContent::default()) };
        let changes = shown.changes()?;
        let changes = compared(&changes).map(|index| index.changes.as_slice()).unwrap_or_default();
        let text = to_lower_invariant(&of.text);
        let (mut rows, mut fields) = (Vec::new(), changes.len() as u32);
        for (id, change) in (0..).zip(changes) {
            let below = fields..fields + change.fields.len() as u32;
            fields = below.end;
            if of.lists(change, &text) {
                rows.push(id);
                if of.open.contains(&id) {
                    rows.extend(below);
                }
            }
        }
        Ok(ListContent { rows, docs: vec![shown.doc.id] })
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let of: RowArgs = args(of)?;
        let words = project.shared.get::<Localization>();
        let changes = Shown::of(project, of.view)?.map(|shown| shown.changes()).transpose()?;
        let changes = changes.as_ref().and_then(compared).map(|index| index.changes.as_slice()).unwrap_or_default();
        let line = |id: &u32| match row(changes, *id) {
            Some(Row::Change(change)) => {
                let (status, vanilla) = match change.status {
                    ChangeStatus::Added => ("Added", VanillaStatus::Added),
                    ChangeStatus::Removed => ("Removed", VanillaStatus::None),
                    ChangeStatus::Modified => ("Modified", VanillaStatus::Modified),
                };
                let cells = vec![
                    status.to_owned(),
                    change.class.to_owned(),
                    change.name.clone(),
                    change.fields.len().to_string(),
                    flag(change.fields.iter().any(can_revert)),
                ];
                let open = (!change.fields.is_empty()).then(|| of.open.contains(id));
                ListRow { open, vanilla, ..ListRow::new(*id, cells) }
            }
            Some(Row::Field(field)) => {
                let revert = match field.revert {
                    Revert::To(..) => "To",
                    Revert::Missing => "Missing",
                    Revert::Structure => "Structure",
                };
                let cells = vec![field.path.clone(), field.old.text(&words), field.new.text(&words), revert.to_owned()];
                ListRow { depth: 1, ..ListRow::new(*id, cells) }
            }
            None => ListRow::gone(*id),
        };
        Ok(rows.iter().map(line).collect())
    }

    /// Shows what the project has of it.
    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let of: RowArgs = args(of)?;
        let Some(id) = selection.active.or(selection.ids.first().copied()) else { return Ok(()) };
        let Some(shown) = Shown::of(project, of.view)? else { return Ok(()) };
        let changes = shown.changes()?;
        let Some(change) = compared(&changes).and_then(|index| index.changes.get(id as usize)) else { return Ok(()) };
        match &change.subject {
            Subject::Event(Some(index)) => show_name(project, of.view, BehaviorContents::Events, *index),
            Subject::Variable(Some(index)) => show_name(project, of.view, BehaviorContents::Variables, *index),
            // An edit since the comparison can have removed it
            Subject::Object(Some(object)) if shown.is_there(object) => show::show_object(project, of.view, object),
            Subject::Object(_) | Subject::Event(None) | Subject::Variable(None) => Ok(()),
        }
    }
}

fn revert(project: &mut Project, args: RevertBehaviorChange) -> Result<()> {
    project.take_back()?;
    let shown = Shown::need(project, args.view)?;
    let changes = match shown.changes()? {
        FileChanges::Compared(index) if shown.doc.changes() as u32 == args.version => index,
        _ => return Err(AppError::conflict(text(project, "HAVOK_Changes_Updating", &[]))),
    };
    let (fields, title) = match row(&changes.changes, args.row).ok_or_else(gone)? {
        Row::Change(change) => (change.fields.as_slice(), "HAVOK_Changes_Revert_Values"),
        Row::Field(field) => (std::slice::from_ref(field), "HAVOK_Changes_Revert"),
    };
    let mut draft = shown.doc.draft();
    fields.iter().try_for_each(|field| field.put_back(&mut draft))?;
    let edits = draft.finish()?;
    if edits.is_empty() {
        return Ok(());
    }
    let action = HavokAction::new(Description::new(text(project, title, &[])), shown.doc.id, edits);
    project.execute(history(args.view), Box::new(action)).map(drop)
}
