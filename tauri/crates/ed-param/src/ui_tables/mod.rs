//! The groups of a table param: rows with one ID, such as an item lot. Package `param-ui-tables` (`ParamTableWindow.cs`).
//!
//! The list `param/tables` has a row for each group, with the id of the group's first row. A command names a group by it too.
//! The group that a view shows is that of its active row, and choosing another makes its first row the active one. So the
//! groups follow a link, an undo, Back and a search, and nothing has to be kept beside the selection.
//!
//! The names of the groups aren't in the param but in `Param Table Names/<language>/<param>.json`. Those that the user changes
//! are a document of their own, one for each param: a rename leaves the param as it was, and the file is written with the next
//! save.
//!
//! Different from the C#:
//! - The row that was active stayed so after the user went to another group, although the list no longer had it, and Delete
//!   and Duplicate still meant it. After the last row of a group was deleted it was one of the next group.
//! - A param that is shown again has the group that it was left with. In C# it had none.
//! - An undo of Delete chooses the group again, as the other undos do.
//! - Renames were lost without a question when the program was closed. Every save wrote the names of all params; here it is
//!   those of the params in which the user changed one. The first rename of a param, once undone, left its file as the last
//!   save had made it.
//! - The names were written for the language that is set at the time of the save, also when they were read for another.
//! - Groups can be named in every game, not only in those for which names come with the app.
//! - An offset that led beyond the highest ID went on from the lowest.
//! - The keys that move a row up and down did nothing in a table param. Here they move it within its group.
//! - A group is chosen when its name is Alt+clicked, as with rows.
//! - The list is switched on and off in its own panel, which is there for every param. In C# that was an option of the list of
//!   params, and the window came and went with the param.
//!
//! Not there:
//! - The button that writes the names into the source code of the app, for its developers
//!   (`ParamDebugTools.DisplayQuickTableNameExport`).
//! - Widths of the columns that the user sets, and the lines between them (`ParamEditor_Enable_Table_Borders`), as in the
//!   other lists.

mod edits;
mod groups;
mod names;

use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::{AppError, DocId, Event, Part, Project, Registry, Result};
use sb_edit::Edit;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::assets::ParamAssets;
use crate::bank::{ParamBanks, ParamDoc};
use crate::edit_core::{is_table_param, parse_field, InputRules, ParamField, ParamViews, HISTORY};
use groups::Groups;

pub(crate) use groups::{only_shown_group, shown_group, Chances};
pub(crate) use names::{close, pending_files};

pub fn register(r: &mut Registry) {
    r.list("param/tables", Arc::new(groups::TableList::default()));
    r.query("param/table/panel", panel);
    r.edit("param/table/search", search);
    r.edit("param/table/rename", |project, args: RenameGroup| {
        project.take_back()?;
        let (doc, id) = group(project, args.group)?;
        let param = doc.name.clone();
        let action = names::ChangeNames::rename(project, &param, id, args.name)?;
        action.map(|action| project.execute(HISTORY, Box::new(action))).transpose()
    });
    r.edit("param/table/set-id", |project, args: SetGroupId| {
        project.take_back()?;
        edits::set_id(project, args.view, args.group, typed_id(project, &args.id)?)
    });
    r.edit("param/table/add", |project, args: AddGroup| {
        project.take_back()?;
        edits::add(project, args.view, typed_id(project, &args.id)?)
    });
    r.edit("param/table/duplicate", |project, args: OfGroup| {
        project.take_back()?;
        edits::duplicate(project, args.view, args.group)
    });
    r.edit("param/table/delete", |project, args: OfGroup| {
        project.take_back()?;
        edits::delete(project, args.view, args.group)
    });
    r.edit("param/table/delete-rows", |project, args: TablesOf| {
        project.take_back()?;
        edits::delete_rows(project, args.view)
    });
    r.query("param/table/free-id", free_id);
    r.query("param/table/check-id", check_id);
}

/// Whether the groups of a param are listed: it is a table param, and the user wants to see them.
pub(crate) fn has_groups(project: &Project, doc: &ParamDoc) -> Result<bool> {
    Ok(state(project, doc)? == TableState::Shown)
}

fn state(project: &Project, doc: &ParamDoc) -> Result<TableState> {
    let is_on = project.shared.get::<Settings>().param_editor.ParamEditor_Display_Table_List;
    Ok(match is_table_param(project.parts.get::<ParamAssets>()?, &doc.name) {
        true if is_on => TableState::Shown,
        true => TableState::Hidden,
        false => TableState::None,
    })
}

/// What the user searches for among the groups, by view. It stays when another param is shown.
#[derive(Default)]
struct Searches(HashMap<u32, String>);

impl Part for Searches {}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct TablesOf {
    pub view: u32,
}

/// What a param is to this panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
pub enum TableState {
    /// No table param, or none at all.
    #[default]
    None,
    /// The user switched the groups off, so the list of rows has all of them.
    Hidden,
    Shown,
}

/// What is shown beside the list of groups. It changes with every `view-changed` of the view, with any document and with the
/// settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TablePanel {
    /// Null when no param is shown, or a stay param is.
    pub param: Option<DocId>,
    pub param_name: String,
    pub state: TableState,
    /// The first row of the group that is shown.
    pub group: Option<u32>,
    pub search: String,
    /// Why the search for rows doesn't work. Then every group is shown.
    pub search_error: Option<String>,
    /// How many groups pass the search, and how many there are, as text.
    pub found: String,
    pub total: String,
    /// Whether the rows have a chance to be rolled.
    pub has_weights: bool,
    pub version: u32,
    pub docs: Vec<DocId>,
}

fn panel(project: &Project, args: TablesOf) -> Result<TablePanel> {
    let view = project.parts.get::<ParamViews>()?.get(args.view)?;
    let searches = project.parts.get::<Searches>().ok();
    let mut panel = TablePanel {
        search: searches.and_then(|searches| searches.0.get(&args.view)).cloned().unwrap_or_default(),
        version: project.version(),
        ..TablePanel::default()
    };
    let Some(param) = view.param().filter(|_| view.stay().is_none()) else { return Ok(panel) };
    let Some(doc) = project.parts.get::<ParamBanks>()?.doc(param) else { return Ok(panel) };
    panel.param = Some(param);
    panel.param_name = doc.name.clone();
    panel.state = state(project, doc)?;
    panel.docs = std::iter::once(param).chain(names::doc(project, &doc.name)).collect();
    if panel.state == TableState::Shown {
        let groups = Groups::find(project, args.view, doc, &panel.search)?;
        panel.group = shown_group(project, args.view, doc)?.and_then(|id| groups::first_row(doc, id));
        panel.search_error = groups.error;
        panel.found = groups::grouped(groups.rows.len() as i64);
        panel.total = groups::grouped(groups.total as i64);
        panel.has_weights = groups::weight_column(doc).is_some();
    }
    Ok(panel)
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SearchTables {
    pub view: u32,
    pub text: String,
}

fn search(project: &mut Project, args: SearchTables) -> Result<()> {
    project.parts.get::<ParamViews>()?.get(args.view)?;
    project.parts.get_or_default::<Searches>().0.insert(args.view, args.text);
    let (editor, view, change) = (HISTORY.editor.to_owned(), args.view, ViewChange::Filter);
    project.emit(Event::ViewChanged(ViewChanged { project: project.id, editor, view, change }));
    Ok(())
}

/// `group` is the group's first row.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct OfGroup {
    pub view: u32,
    pub group: u32,
}

/// An empty name takes the group's name away.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct RenameGroup {
    pub group: u32,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct SetGroupId {
    pub view: u32,
    pub group: u32,
    /// As it was typed.
    pub id: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct AddGroup {
    pub view: u32,
    /// As it was typed.
    pub id: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct FreeId {
    pub param: DocId,
    /// Null for the first free one from 0 on.
    pub after: Option<u32>,
}

/// The ID that a new group gets unless the user types another.
fn free_id(project: &Project, args: FreeId) -> Result<String> {
    let after = args.after.map(|row| group(project, row)).transpose()?;
    let from = after.map_or(0, |(_, id)| id.saturating_add(1));
    Ok(edits::next_free(param(project, args.param)?, from).to_string())
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct CheckId {
    pub param: DocId,
    /// As it was typed.
    pub id: String,
}

/// Why a group can't have an ID. Null when it can.
fn check_id(project: &Project, args: CheckId) -> Result<Option<String>> {
    let doc = param(project, args.param)?;
    Ok(match typed_id(project, &args.id) {
        Ok(id) if edits::is_used(doc, id) => {
            let words = project.shared.get::<Localization>();
            Some(words.format("PARAM_TableWindow_New_Group_ID_Used", &[&edits::next_free(doc, id)]))
        }
        Ok(_) => None,
        Err(error) => Some(error.message),
    })
}

fn typed_id(project: &Project, text: &str) -> Result<i32> {
    let words = project.shared.get::<Localization>();
    Ok(parse_field(&ParamField::Id, text, InputRules::default(), &words)?.to_i32()?)
}

/// A param of the project.
fn param(project: &Project, param: DocId) -> Result<&ParamDoc> {
    let doc = project.parts.get::<ParamBanks>()?.doc(param).filter(|doc| project.documents().is_open(doc.id));
    doc.ok_or_else(|| AppError::not_found("The param isn't open any more"))
}

/// The param and the ID of the group that a row is in.
fn group(project: &Project, row: u32) -> Result<(&ParamDoc, i32)> {
    let found = project.parts.get::<ParamBanks>()?.find(row).filter(|(doc, _)| project.documents().is_open(doc.id));
    let (doc, index) = found.ok_or_else(|| AppError::not_found("The group isn't there any more"))?;
    Ok((doc, doc.param().rows()[index].id))
}
