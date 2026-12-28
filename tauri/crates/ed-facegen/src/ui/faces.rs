//! The list of the faces and what is done with its rows (`FaceListView.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ed_param::bank::{ParamBanks, ParamDoc};
use ed_param::edit_core::{duplicate, Clipboard, DeleteRows, InsertRows, PastePlace, HISTORY};
use ed_param::ui_shell_lists::{rows_text, RowText};
use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{AppError, ChangedIds, Changes, DocId, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use serde::Deserialize;
use serde_json::Value as Json;
use ts_rs::TS;

use super::panel::{doc_of, is_referenced};
use super::{parsed, words};
use crate::facegen_core::{docs_of_users, FaceParams, FaceView};

pub fn register(r: &mut Registry) {
    r.list("facegen/faces", Arc::new(FaceList));
    r.edit("facegen/rows/select-all", |project, args: FacesShown| {
        check_param(project, args.param)?;
        let rows = found(project, &args)?;
        project.parts.get::<FaceView>()?.select(project, &rows, SelectMode::Add, None)
    });
    r.edit("facegen/rows/new", new_face);
    r.edit("facegen/rows/duplicate", |project, (): ()| {
        project.take_back()?;
        let params = FaceParams::of(project)?;
        let view = project.parts.get::<FaceView>()?;
        let rows = view.selected(&params);
        let Some((doc, _)) = rows.first().map(|row| params.find(*row)).transpose()? else { return Ok(None) };
        let action = duplicate(project, doc, &rows)?;
        add(project, action, true)
    });
    r.edit("facegen/rows/delete", delete);
    r.edit("facegen/rows/paste", |project, args: PasteFaces| {
        project.take_back()?;
        let params = FaceParams::of(project)?;
        let view = project.parts.get::<FaceView>()?;
        let selected = view.selected(&params);
        let action = Clipboard::paste_into(project, view.param(&params).map(|doc| doc.id), &selected, &args.place)?;
        add(project, Some(action), args.select)
    });
    r.query("facegen/rows/text", |project, args: TextOfFaces| {
        let params = FaceParams::of(project)?;
        let rows = project.parts.get::<FaceView>()?.selected(&params);
        let doc = rows.first().map(|row| params.find(*row)).transpose()?;
        Ok(doc.map_or_else(String::new, |(doc, _)| rows_text(doc, &rows, args.text)))
    });
}

/// What the list `facegen/faces` shows.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct FacesShown {
    pub param: DocId,
    pub text: String,
    /// Whether a term has to be the whole ID or name.
    pub exact: bool,
    /// It counts only for the param that characters point at.
    pub usage: FaceUsageFilter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum FaceUsageFilter {
    All,
    /// Those that a character has.
    Used,
    Unused,
}

/// Pastes the rows that the Param Editor or this one copied into the listed param.
#[derive(Debug, Clone, Deserialize, TS)]
pub struct PasteFaces {
    pub place: PastePlace,
    /// Whether the new rows are selected then.
    pub select: bool,
}

/// The selected faces as text, one in each line.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub struct TextOfFaces {
    pub text: RowText,
}

/// The faces of a param. Cells: the ID, the name, and how many characters have it, which is empty for none.
struct FaceList;

/// A link can change the shown param before a command from its previous list arrives.
fn check_param(project: &Project, expected: DocId) -> Result<()> {
    let params = FaceParams::of(project)?;
    let view = project.parts.get::<FaceView>()?;
    if view.param(&params).is_none_or(|doc| doc.id != expected) {
        return Err(AppError::conflict(words(project).get("PROPS_Gone")));
    }
    Ok(())
}

/// How many characters have each face, by its ID. Empty for a param that they don't point at.
fn counts(params: &FaceParams, doc: &ParamDoc) -> HashMap<i32, usize> {
    match is_referenced(params, doc) {
        true => params.users().counts().into_iter().collect(),
        false => HashMap::new(),
    }
}

/// The rows that pass the filters, in their order.
fn found(project: &Project, args: &FacesShown) -> Result<Vec<u32>> {
    let params = FaceParams::of(project)?;
    let banks = project.parts.get::<ParamBanks>()?;
    let doc = doc_of(&params, args.param)?;
    let usage = if is_referenced(&params, doc) { args.usage } else { FaceUsageFilter::All };
    let counts = if usage == FaceUsageFilter::All { HashMap::new() } else { counts(&params, doc) };
    let filter = Filter::parse(args.text.trim(), args.exact);
    let passes = |(index, row): (usize, &sb_params::Row)| {
        let uid = doc.row_uid(index);
        let is_used = counts.contains_key(&row.id);
        let id = row.id.to_string();
        let status = || banks.status(uid);
        let candidate = Candidate::new(&id).alias(row.name.as_deref().unwrap_or_default()).status(&status);
        let is_shown = match usage {
            FaceUsageFilter::All => true,
            FaceUsageFilter::Used => is_used,
            FaceUsageFilter::Unused => !is_used,
        };
        (is_shown && filter.matches(&candidate)).then_some(uid)
    };
    Ok(doc.param().rows().iter().enumerate().filter_map(passes).collect())
}

impl ListSource for FaceList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let rows = found(project, &parsed(args)?)?;
        Ok(ListContent { rows, docs: docs_of_users(&FaceParams::of(project)?) })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let params = FaceParams::of(project)?;
        let banks = project.parts.get::<ParamBanks>()?;
        let args: FacesShown = parsed(args)?;
        let doc = doc_of(&params, args.param)?;
        let counts = counts(&params, doc);
        let view = project.parts.get::<FaceView>()?;
        let active = view.shown(&params).map(|face| face.row);
        let selected: HashSet<_> = view.selected(&params).into_iter().collect();
        let row = |id: &u32| {
            let Some(index) = doc.index(*id) else { return ListRow::gone(*id) };
            let row = &doc.param().rows()[index];
            let count = counts.get(&row.id).map_or_else(String::new, usize::to_string);
            let cells = vec![row.id.to_string(), row.name.clone().unwrap_or_default(), count];
            let is_active = active == Some(*id);
            ListRow {
                vanilla: banks.status(*id),
                selected: selected.contains(id),
                active: is_active,
                ..ListRow::new(*id, cells)
            }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        check_param(project, parsed::<FacesShown>(args)?.param)?;
        project.parts.get::<FaceView>()?.select(project, &selection.ids, selection.mode, selection.active)
    }
}

/// Adds rows, and shows the first one with all of them selected, if they are to be.
fn add(project: &mut Project, action: Option<InsertRows>, select: bool) -> Result<Option<Changes>> {
    let Some(action) = action else { return Ok(None) };
    let changes = project.execute(HISTORY, Box::new(action))?;
    if let (true, ChangedIds::These(rows)) = (select, &changes.ids) {
        project.parts.get::<FaceView>()?.show_with(project, rows.first().copied(), rows.clone())?;
    }
    Ok(Some(changes))
}

/// A copy of the shown face, or without one of the first, where the options for Duplicate say. Null when the param is empty.
fn new_face(project: &mut Project, (): ()) -> Result<Option<Changes>> {
    project.take_back()?;
    let params = FaceParams::of(project)?;
    let view = project.parts.get::<FaceView>()?;
    let shown = view.shown(&params).map(|face| face.row);
    let Some(doc) = view.param(&params) else { return Ok(None) };
    let Some(source) = shown.or_else(|| doc.rows().first().copied()) else { return Ok(None) };
    let action = duplicate(project, doc, &[source])?;
    let changes = add(project, action, true)?;
    // With an amount above 1 there are more copies, but one is shown
    if let Some(ChangedIds::These(rows)) = changes.as_ref().map(|changes| &changes.ids) {
        project.parts.get::<FaceView>()?.show(project, rows.first().copied())?;
    }
    Ok(changes)
}

/// Deletes the selected faces and shows the next one of the list, or else the one before them.
fn delete(project: &mut Project, args: FacesShown) -> Result<Option<Changes>> {
    check_param(project, args.param)?;
    project.take_back()?;
    let params = FaceParams::of(project)?;
    let rows = project.parts.get::<FaceView>()?.selected(&params);
    let Some((doc, _)) = rows.first().map(|row| params.find(*row)).transpose()? else { return Ok(None) };
    let listed = found(project, &args)?;
    let gone: HashSet<_> = rows.iter().copied().collect();
    let first = listed.iter().position(|row| gone.contains(row));
    let last = listed.iter().rposition(|row| gone.contains(row));
    let next = first.zip(last).and_then(|(first, last)| listed.get(last + 1).or_else(|| listed[..first].last()));
    let next = next.copied();
    let action = DeleteRows::new(project, doc.id, rows, None);
    let changes = project.execute(HISTORY, Box::new(action))?;
    project.parts.get::<FaceView>()?.show(project, next)?;
    Ok(Some(changes))
}
