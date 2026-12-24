//! What the page can do with files, groups, fields and values.

use sb_contract::{AppError, Changes, Project, Registry, Result, TaskContext};
use sb_core::props;
use sb_edit::Edit;
use sb_fields::{FieldType, Value as FieldValue};
use sb_project::vfs::VfsPath;
use sb_settings::{Localization, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::history;
use super::panels::OfView;
use super::views::{open_file, GparamViews, Search, Searched, Shown};
use crate::gparam_core::{
    self as core, CopyTo, FieldAnnotation, GparamAnnotations, GparamDoc, GparamEdit, GroupAnnotation, ValueRow,
};

pub fn register(r: &mut Registry) {
    r.edit("gparam/view/open", |project, (): ()| GparamViews::open(project));
    r.edit("gparam/view/close", |project, args: OfView| GparamViews::close(project, args.view));
    r.edit("gparam/view/activate", |project, args: OfView| GparamViews::activate(project, args.view));
    r.edit("gparam/view/search", |project, args: SearchInView| {
        GparamViews::search(project, args.view, args.list, args.search)
    });
    r.edit("gparam/view/duplicate-offset", |project, args: DuplicateOffset| {
        GparamViews::set_duplicate_offset(project, args.view, args.offset)
    });
    r.task("gparam/view/open-file", |cx, args: OfView| open_file(&cx, args.view));
    r.task("gparam/file/copy-as", copy_as);
    r.task("gparam/file/delete", delete_file);
    r.query("gparam/groups/missing", |project, args: OfView| {
        Ok(missing_groups(project, args.view)?
            .into_iter()
            .map(|note| Missing::new(&note.id, &note.name))
            .collect::<Vec<_>>())
    });
    r.query("gparam/fields/missing", |project, args: OfView| {
        Ok(missing_fields(project, args.view)?
            .into_iter()
            .map(|note| Missing::new(&note.id, &note.name))
            .collect::<Vec<_>>())
    });
    r.edit("gparam/groups/add", |project, args: AddMissing| {
        let edit = {
            let groups = missing_groups(project, args.view)?;
            let groups: Vec<_> = groups.into_iter().filter(|note| args.adds(&note.id)).collect();
            let shown = shown(project, args.view)?;
            shown.doc.map(|doc| GparamEdit::add_groups(project, doc.id, &groups)).transpose()?.flatten()
        };
        execute(project, args.view, edit)
    });
    r.edit("gparam/fields/add", |project, args: AddMissing| {
        let edit = {
            let fields = missing_fields(project, args.view)?;
            let fields: Vec<_> = fields.into_iter().filter(|note| args.adds(&note.id)).collect();
            let shown = shown(project, args.view)?;
            shown.group.map(|(group, _)| GparamEdit::add_fields(project, group, &fields)).transpose()?.flatten()
        };
        execute(project, args.view, edit)
    });
    r.edit("gparam/groups/delete", |project, args: OfView| {
        let group = shown(project, args.view)?.group.map(|(group, _)| group);
        let edit = group.map(|group| GparamEdit::delete_groups(project, &[group])).transpose()?.flatten();
        execute(project, args.view, edit)
    });
    r.edit("gparam/fields/delete", |project, args: OfView| {
        let field = shown(project, args.view)?.field.map(|(field, _)| field);
        let edit = field.map(|field| GparamEdit::delete_fields(project, &[field])).transpose()?.flatten();
        execute(project, args.view, edit)
    });
    r.edit("gparam/values/delete", |project, args: OfView| {
        let rows = selected(project, args.view)?;
        let edit = GparamEdit::delete_rows(project, &rows)?;
        execute(project, args.view, edit)
    });
    r.edit("gparam/values/add-first", add_first);
    r.edit("gparam/values/duplicate", duplicate);
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "SearchInGparamView")]
pub struct SearchInView {
    pub view: u32,
    pub list: Searched,
    pub search: Search,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "GparamDuplicateOffset")]
pub struct DuplicateOffset {
    pub view: u32,
    pub offset: i32,
}

/// Takes back a live value and runs the edit in the history of the view. Null when there is nothing to do.
fn execute(project: &mut Project, view: u32, edit: Option<GparamEdit>) -> Result<Option<Changes>> {
    edit.map(|edit| project.execute(history(view), Box::new(edit))).transpose()
}

fn shown(project: &Project, view: u32) -> Result<Shown<'_>> {
    project.parts.get::<GparamViews>()?.get(view)?.shown(project)
}

fn selected(project: &Project, view: u32) -> Result<Vec<u32>> {
    let view = project.parts.get::<GparamViews>()?.get(view)?;
    Ok(view.rows(&view.shown(project)?))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "CopyGparamAs")]
pub struct CopyAs {
    pub view: u32,
    /// The file to copy, as `gparam/files` gives it.
    pub path: String,
    /// Without its extension.
    pub name: String,
}

/// The view shows the copy afterwards.
fn copy_as(cx: TaskContext, args: CopyAs) -> Result<String> {
    let path = core::copy_as(&cx, &path_of(&args.path)?, &args.name)?;
    cx.edit(|project| {
        GparamViews::files_changed(project, None)?;
        // The view can have been closed meanwhile
        let views = project.parts.get::<GparamViews>()?;
        if views.get(args.view).is_ok() {
            GparamViews::select_file(project, args.view, path.clone())?;
        }
        Ok(())
    })?;
    Ok(path.as_str().to_owned())
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "DeleteGparamFile")]
pub struct DeleteFile {
    pub path: String,
}

/// The answer is whether the game has the file, which is then shown instead.
fn delete_file(cx: TaskContext, args: DeleteFile) -> Result<bool> {
    let path = path_of(&args.path)?;
    let stays = core::delete_copy(&cx, &path)?;
    cx.edit(|project| GparamViews::files_changed(project, (!stays).then_some(&path)))?;
    Ok(stays)
}

fn path_of(path: &str) -> Result<VfsPath> {
    VfsPath::new(path).map_err(|error| AppError::invalid(error.to_string()))
}

/// A group or a field that the annotations know and the file doesn't have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MissingFromGparam")]
pub struct Missing {
    pub id: String,
    pub name: String,
}

impl Missing {
    fn new(id: &str, name: &str) -> Self {
        Self { id: id.to_owned(), name: name.to_owned() }
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AddMissingToGparam")]
pub struct AddMissing {
    pub view: u32,
    /// Null for all of them.
    pub ids: Option<Vec<String>>,
}

impl AddMissing {
    fn adds(&self, id: &str) -> bool {
        self.ids.as_ref().is_none_or(|ids| ids.iter().any(|known| known == id))
    }
}

fn notes(project: &Project) -> Result<&[GroupAnnotation]> {
    let settings = project.shared.get::<Settings>();
    Ok(project.parts.get::<GparamAnnotations>()?.groups(&settings.gparam_editor.GparamEditor_Annotation_Language))
}

fn missing_groups(project: &Project, view: u32) -> Result<Vec<&GroupAnnotation>> {
    let Some(doc) = shown(project, view)?.doc else { return Ok(Vec::new()) };
    let is_missing = |note: &&GroupAnnotation| !note.is_obsolete && doc.group_by_key(&note.id).is_none();
    Ok(notes(project)?.iter().filter(is_missing).collect())
}

fn missing_fields(project: &Project, view: u32) -> Result<Vec<&FieldAnnotation>> {
    let shown = shown(project, view)?;
    let (Some(doc), Some((id, group))) = (shown.doc, shown.group) else { return Ok(Vec::new()) };
    let known = notes(project)?.iter().filter(|note| note.id == group.key).flat_map(|note| &note.fields);
    Ok(known.filter(|note| doc.field_by_key(id, &note.id).is_none()).collect())
}

/// The first value of an empty field, with the lowest ID that the others of the group have.
fn add_first(project: &mut Project, args: OfView) -> Result<Option<Changes>> {
    let shown = shown(project, args.view)?;
    let Shown { doc: Some(doc), group: Some((_, group)), field: Some((id, field)) } = shown else { return Ok(None) };
    if !field.rows.is_empty() {
        return Ok(None);
    }
    let ids = group.fields.iter().flat_map(|other| doc.rows(*other)).map(|(_, row)| row.id);
    let row = ValueRow { id: ids.min().unwrap_or_default(), time_of_day: 0.0, value: field.value_type.default_value() };
    let edit = GparamEdit::add_rows(project, id, vec![row])?;
    execute(project, args.view, edit)
}

/// Copies the selected values.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "DuplicateGparamValues")]
pub struct Duplicate {
    pub view: u32,
    /// Null for the IDs that they have plus the offset of the view, as the shortcut does it.
    pub to: Option<DuplicateTo>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "DuplicateGparamTo")]
pub struct DuplicateTo {
    pub id: String,
    /// Null keeps the times.
    pub time_of_day: Option<String>,
}

fn duplicate(project: &mut Project, args: Duplicate) -> Result<Option<Changes>> {
    let words = project.shared.get::<Localization>();
    let view = project.parts.get::<GparamViews>()?.get(args.view)?;
    let to = match args.to {
        None => CopyTo::Offset(view.duplicate_offset),
        // Neither can be negative here, as in C#
        Some(to) => {
            let id = match props::parse(&FieldType::I32, &to.id, &words)? {
                FieldValue::I32(id) => id.max(0),
                _ => 0,
            };
            let is_timed = shown(project, args.view)?.doc.is_some_and(GparamDoc::has_time_of_day);
            let time = to.time_of_day.filter(|_| is_timed);
            let time = time.map(|time| props::parse(&FieldType::F32, &time, &words)).transpose()?;
            let time_of_day = match time {
                Some(FieldValue::F32(time)) => Some(time.max(0.0)),
                _ => None,
            };
            CopyTo::Id { id, time_of_day }
        }
    };
    let rows = selected(project, args.view)?;
    let Some((field, _)) = shown(project, args.view)?.field.filter(|_| !rows.is_empty()) else { return Ok(None) };
    let edit = GparamEdit::duplicate_rows(project, field, &rows, to)?;
    execute(project, args.view, edit)
}
