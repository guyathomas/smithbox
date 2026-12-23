//! What is done with whole groups. Each is one step.

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, Reveal};
use sb_edit::Edit;
use sb_params::param_util::convert_default_value;
use sb_params::Value;
use sb_settings::{Localization, Settings};

use super::group;
use super::groups::{first_row, rows_of, shown_group};
use super::names::ChangeNames;
use crate::bank::ParamDoc;
use crate::edit_core::{DeleteRows, FieldEdit, IfTaken, InsertRows, NewNames, ParamField, ParamViews};
use crate::edit_core::{Place, SetFields, HISTORY};

/// How many offsets are tried before none is suggested.
const MOST_TRIES: i64 = 1_000_000;

pub fn is_used(doc: &ParamDoc, id: i32) -> bool {
    doc.rows_with_id(id).len() > 0
}

/// The first ID from this one on that no row has.
pub fn next_free(doc: &ParamDoc, from: i32) -> i32 {
    (from..=i32::MAX).find(|id| !is_used(doc, *id)).unwrap_or(i32::MAX)
}

/// Two groups with one ID would be one.
fn refuse_used(project: &Project, doc: &ParamDoc, id: i32) -> Result<()> {
    let words = project.shared.get::<Localization>();
    match is_used(doc, id) {
        true => {
            Err(AppError::refused(words.format("PARAM_TableWindow_Change_ID_Error_Used", &[&id, &next_free(doc, id)])))
        }
        false => Ok(()),
    }
}

/// Selects rows once a step is done, and others once it is undone, in the view it came from. It touches no document.
struct Select {
    view: u32,
    doc: DocId,
    after: Vec<u32>,
    before: Vec<u32>,
}

impl Select {
    fn reveal(&self, project: &Project, rows: &[u32]) -> Changes {
        let view = project.parts.get::<ParamViews>().and_then(|views| views.get(self.view));
        let is_shown = view.is_ok_and(|view| view.param() == Some(self.doc)) && !rows.is_empty();
        let reveal = is_shown.then(|| Reveal { editor: HISTORY.editor, view: self.view, objects: rows.to_vec() });
        Changes { reveal, ..Changes::default() }
    }
}

impl Action for Select {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        Ok(self.reveal(project, &self.after))
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        Ok(self.reveal(project, &self.before))
    }

    fn describe(&self) -> Description {
        Description::default()
    }
}

/// In the order for [`Select`], which makes the first row the active one.
fn active_first(active: Option<u32>, rows: &[u32]) -> Vec<u32> {
    let others = rows.iter().copied().filter(|row| Some(*row) != active);
    active.into_iter().chain(others).collect()
}

/// What selects a group: its rows that are selected already, or else its first one.
fn selected_of(project: &Project, view: u32, doc: &ParamDoc, id: i32) -> Result<Vec<u32>> {
    let is_shown = shown_group(project, view, doc)? == Some(id);
    let view = project.parts.get::<ParamViews>()?.get(view)?;
    let selected = active_first(view.active_row(), view.rows());
    Ok(if is_shown && !selected.is_empty() { selected } else { first_row(doc, id).into_iter().collect() })
}

/// Gives all rows of a group another ID. They keep their places, and the group its name.
pub fn set_id(project: &mut Project, view: u32, row: u32, id: i32) -> Result<Option<Changes>> {
    let (doc, old) = group(project, row)?;
    if old == id {
        return Ok(None);
    }
    refuse_used(project, doc, id)?;
    let edit = |row| FieldEdit { row, field: ParamField::Id, value: Value::I32(id) };
    let Some(ids) = SetFields::new(project, rows_of(doc, old).map(edit).collect())? else { return Ok(None) };
    let rows = selected_of(project, view, doc, old)?;
    let select = Select { view, doc: doc.id, after: rows.clone(), before: rows };
    let param = doc.name.clone();
    let words = project.shared.get::<Localization>();
    let name = words.format("PARAM_TableWindow_Action_Change_ID", &[&old, &id]);
    let (_, changes) = project.group(HISTORY, Description::new(name), |project| {
        project.execute(HISTORY, Box::new(ids))?;
        if let Some(names) = ChangeNames::moved(project, &param, old, id)? {
            project.execute(HISTORY, Box::new(names))?;
        }
        project.execute(HISTORY, Box::new(select))
    })?;
    Ok(Some(changes))
}

/// A group with one row, which has the values that the paramdef gives for one.
pub fn add(project: &mut Project, view: u32, id: i32) -> Result<Option<Changes>> {
    let shown = project.parts.get::<ParamViews>()?.get(view)?;
    let Some(param) = shown.param().filter(|_| shown.stay().is_none()) else { return Ok(None) };
    let doc = super::param(project, param)?;
    refuse_used(project, doc, id)?;
    let mut row = doc.param().new_row(id, None);
    for column in doc.param().columns() {
        let default = doc.param().field(column).and_then(|field| convert_default_value(field).ok());
        if let Some(default) = default {
            // One that doesn't fit leaves 0
            let _ = column.write(&mut row.data, doc.param().big_endian, &default);
        }
    }
    let words = project.shared.get::<Localization>();
    let name = words.format("PARAM_TableWindow_Action_New_Group", &[&id]);
    let before = match shown_group(project, view, doc)? {
        Some(shown) => selected_of(project, view, doc, shown)?,
        None => Vec::new(),
    };
    let action = InsertRows::new(param, vec![row], Place::ById(IfTaken::Next(1)), NewNames::Keep);
    insert(project, view, param, action, name, before).map(Some)
}

/// Puts rows into a param and selects the first of them. An undo selects what was there before.
fn insert(
    project: &mut Project,
    view: u32,
    doc: DocId,
    action: InsertRows,
    name: impl Into<String>,
    before: Vec<u32>,
) -> Result<Changes> {
    let (_, changes) = project.group(HISTORY, Description::new(name), |project| {
        let ChangedIds::These(rows) = project.execute(HISTORY, Box::new(action))?.ids else {
            return Err(AppError::internal("New rows have no ids"));
        };
        let after = rows.into_iter().take(1).collect();
        project.execute(HISTORY, Box::new(Select { view, doc, after, before }))
    })?;
    Ok(changes)
}

/// Copies a group as often as the settings say, each copy with an ID that is further on by the offset. The copies go behind
/// its last row. The first one is selected then.
pub fn duplicate(project: &mut Project, view: u32, row: u32) -> Result<Option<Changes>> {
    let (doc, id) = group(project, row)?;
    let (settings, words) = (project.shared.get::<Settings>(), project.shared.get::<Localization>());
    let settings = &settings.param_editor;
    let offset = settings.Param_Toolbar_Duplicate_Offset;
    let amount = usize::try_from(settings.Param_Toolbar_Duplicate_Amount).unwrap_or(0);
    if amount == 0 {
        return Ok(None);
    }
    let rows: Vec<_> = doc.rows_with_id(id).collect();
    // Before anything is copied: a wrong amount could need more memory than there is
    let (count, most) = (rows.len().saturating_mul(amount).saturating_add(doc.rows().len()), usize::from(u16::MAX));
    if count > most {
        return Err(AppError::refused(words.format("PARAM_Edit_Too_Many_Rows", &[&doc.name, &count, &most])));
    }
    let copies: Option<Vec<_>> = (1..=amount).map(|copy| copy_id(id, offset, copy)).collect();
    let copies = copies.ok_or_else(|| AppError::invalid(words.get("PARAM_PasteMenu_ID_Out_Of_Range")))?;
    let used = copies.iter().find(|copy| is_used(doc, **copy));
    if let Some(used) = used.filter(|_| !settings.Param_TableGroupView_AllowDuplicateInject) {
        return Err(AppError::refused(match free_offset(doc, id, offset, amount) {
            Some(free) => words.format("PARAM_TableWindow_Duplicate_Error_Abort_Suggest", &[used, &free]),
            None => words.get("PARAM_TableWindow_Duplicate_Error_Abort").to_owned(),
        }));
    }
    let mut new = Vec::with_capacity(copies.len() * rows.len());
    for copy in copies {
        for index in &rows {
            new.push(sb_params::DetachedRow { id: copy, ..doc.param().copy_row(*index)? });
        }
    }
    let last = rows.last().map_or(0, |last| last + 1);
    let before = selected_of(project, view, doc, id)?;
    let doc = doc.id;
    let action = InsertRows::new(doc, new, Place::At(last), NewNames::Keep);
    insert(project, view, doc, action, words.get("PARAM_Action_Name_Add_Rows"), before).map(Some)
}

/// `None` when no ID is that far on.
fn copy_id(id: i32, offset: i32, copy: usize) -> Option<i32> {
    i32::try_from(i64::from(id) + copy as i64 * i64::from(offset)).ok()
}

/// The nearest offset, further on in the same direction, with which every copy gets an ID that is free.
fn free_offset(doc: &ParamDoc, id: i32, offset: i32, amount: usize) -> Option<i32> {
    let step = if offset < 0 { -1 } else { 1 };
    let from = i64::from(if offset == 0 { 1 } else { offset });
    let offsets = (0..MOST_TRIES).map_while(|tried| i32::try_from(from + tried * step).ok());
    // Once the last copy is out of range it stays so
    let mut offsets = offsets.take_while(|offset| copy_id(id, *offset, amount).is_some());
    let is_free = |copy: Option<i32>| copy.is_some_and(|copy| !is_used(doc, copy));
    offsets.find(|offset| (1..=amount).all(|copy| is_free(copy_id(id, *offset, copy))))
}

/// Deletes all rows of a group. No other is chosen then, or the next Delete would be for that.
pub fn delete(project: &mut Project, view: u32, row: u32) -> Result<Option<Changes>> {
    let (doc, id) = group(project, row)?;
    let rows: Vec<_> = rows_of(doc, id).collect();
    let count = rows.len();
    let changes = remove(project, view, doc.id, rows, Vec::new())?;
    let words = project.shared.get::<Localization>();
    tracing::info!("{}", words.format("PARAM_TableWindow_Delete_Log", &[&id, &count]));
    Ok(Some(changes))
}

/// Deletes the selected rows, also pinned ones of other groups, and selects the one that takes their place in the group that
/// the view shows. When none is left, no group is chosen.
pub fn delete_rows(project: &mut Project, view: u32) -> Result<Option<Changes>> {
    let shown = project.parts.get::<ParamViews>()?.get(view)?;
    let Some(param) = shown.param().filter(|_| shown.stay().is_none()) else { return Ok(None) };
    let doc = super::param(project, param)?;
    let rows = shown.rows().to_vec();
    if rows.is_empty() {
        return Ok(None);
    }
    let group = shown_group(project, view, doc)?.into_iter().flat_map(|id| rows_of(doc, id));
    let group: Vec<_> = group.collect();
    let last = group.iter().rposition(|row| shown.is_selected(*row));
    let is_left = |row: &&u32| !shown.is_selected(**row);
    // When none of them is in the group, the active row stays
    let next = last.and_then(|last| group[last..].iter().find(is_left).or(group.iter().rfind(is_left)));
    let next = next.copied().into_iter().collect();
    remove(project, view, param, rows, next).map(Some)
}

fn remove(project: &mut Project, view: u32, doc: DocId, rows: Vec<u32>, after: Vec<u32>) -> Result<Changes> {
    let active = project.parts.get::<ParamViews>()?.get(view)?.active_row().filter(|row| rows.contains(row));
    let before = active_first(active, &rows);
    let action = DeleteRows::new(project, doc, rows, None);
    let description = action.describe();
    let (_, changes) = project.group(HISTORY, description, |project| {
        project.execute(HISTORY, Box::new(action))?;
        project.execute(HISTORY, Box::new(Select { view, doc, after, before }))
    })?;
    Ok(changes)
}
