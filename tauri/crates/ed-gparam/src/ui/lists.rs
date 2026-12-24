//! The four lists. Their one argument is the view; what they show and search is in [`GparamView`].

use sb_contract::list::{ListContent, ListSelection};
use sb_contract::{AppError, ListRow, ListSource, Project, ProjectType, Result};
use sb_core::filter::Candidate;
use sb_core::props;
use sb_edit::Edit;
use sb_fields::Value as FieldValue;
use sb_project::project_model::{FileEntry, ProjectModel};
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use serde_json::Value as Json;

use super::values::Style;
use super::views::{is_listed, GparamView, GparamViews, Searched, Shown};
use crate::gparam_core::{list, Field, GparamAnnotations, GparamDoc, GparamFiles, Group};

#[derive(Deserialize)]
struct Args {
    view: u32,
}

fn view_of(args: &Json) -> Result<u32> {
    let args: Args = serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))?;
    Ok(args.view)
}

fn view<'a>(project: &'a Project, args: &Json) -> Result<&'a GparamView> {
    project.parts.get::<GparamViews>()?.get(view_of(args)?)
}

/// The names that the user sees for groups and fields.
struct Names<'a> {
    annotations: &'a GparamAnnotations,
    language: String,
}

impl<'a> Names<'a> {
    fn new(project: &'a Project) -> Result<Self> {
        let language = project.shared.get::<Settings>().gparam_editor.GparamEditor_Annotation_Language.clone();
        Ok(Self { annotations: project.parts.get()?, language })
    }

    fn group<'b>(&'b self, group: &'b Group) -> &'b str {
        self.annotations.group_name(&self.language, &group.key)
    }

    fn field<'b>(&'b self, group: &Group, field: &'b Field) -> &'b str {
        self.annotations.field_name(&self.language, &group.key, &field.key)
    }
}

fn doc_of(project: &Project, id: u32) -> Result<Option<&GparamDoc>> {
    Ok(project.parts.get::<GparamFiles>()?.doc_of(id))
}

fn docs(shown: &Shown) -> Vec<sb_contract::DocId> {
    shown.doc.iter().map(|doc| doc.id).collect()
}

/// `gparam/files` (`GparamFileList.cs`). Cells: what is shown, the alias, the name and the path.
pub(super) struct FileList;

struct Aliases<'a> {
    model: &'a ProjectModel,
    game: ProjectType,
}

impl<'a> Aliases<'a> {
    fn new(project: &'a Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?;
        Ok(Self { model, game: model.descriptor.project_type })
    }

    fn of(&self, file: &FileEntry) -> &'a str {
        self.model.aliases.gparam(self.game, &file.name).unwrap_or_default()
    }
}

impl ListSource for FileList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let views = project.parts.get::<GparamViews>()?;
        let filter = views.get(view_of(args)?)?.filter(Searched::Files);
        let aliases = Aliases::new(project)?;
        let found = |file: &&FileEntry| {
            let status = || aliases.model.files.status(&file.path);
            let entry = Candidate::new(&file.name).alias(aliases.of(file)).status(&status);
            is_listed(project, file) && filter.matches(&entry)
        };
        let rows = list(project)?.iter().filter(found).map(|file| views.file_id(project, &file.path)).collect();
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let views = project.parts.get::<GparamViews>()?;
        let shown = view(project, args)?.file();
        let aliases = Aliases::new(project)?;
        let files = project.parts.get::<GparamFiles>()?;
        let settings = project.shared.get::<Settings>();
        let with_alias = settings.gparam_editor.GparamEditor_File_List_Display_Aliases;
        let row = |id: &u32| {
            let Some(file) = views.file_by_id(project, *id) else { return ListRow::gone(*id) };
            let is_open = |doc: &&GparamDoc| doc.file.path == file.path;
            let is_unsaved = files.docs().find(is_open).is_some_and(|doc| project.documents().is_unsaved(doc.id));
            let mut label = file.name.to_string();
            if &*file.extension == "gparambnd" {
                label.push_str(" [BND]");
            }
            if is_unsaved {
                label.push('*');
            }
            let alias = if with_alias { aliases.of(file).to_owned() } else { String::new() };
            let selected = shown == Some(&file.path);
            let cells = vec![label, alias, file.name.to_string(), file.path.as_str().to_owned()];
            let vanilla = aliases.model.files.status(&file.path);
            ListRow { vanilla, selected, active: selected, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let views = project.parts.get::<GparamViews>()?;
        let file = one(&selection).and_then(|id| views.file_by_id(project, id));
        match file.map(|file| file.path.clone()) {
            Some(path) => GparamViews::select_file(project, view_of(args)?, path),
            None => Ok(()),
        }
    }
}

/// One thing at a time can be selected in all but the list of values.
fn one(selection: &ListSelection) -> Option<u32> {
    selection.active.or(selection.ids.last().copied())
}

/// `gparam/groups` (`GparamGroupList.cs`). Cells: the name, the key and the description.
pub(super) struct GroupList;

impl ListSource for GroupList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let view = view(project, args)?;
        let shown = view.shown(project)?;
        let Some(doc) = shown.doc else { return Ok(ListContent::default()) };
        let filter = view.filter(Searched::Groups);
        let names = Names::new(project)?;
        let has_empty = project.shared.get::<Settings>().gparam_editor.GparamEditor_Group_List_Display_Empty_Group;
        let found = |id: &u32| {
            let Some(group) = doc.group(*id) else { return false };
            let status = || doc.status(*id);
            let entry = Candidate::new(&group.name).alias(names.group(group)).status(&status);
            (has_empty || has_values(doc, group)) && filter.matches(&entry)
        };
        Ok(ListContent { rows: doc.groups().iter().copied().filter(found).collect(), docs: docs(&shown) })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let shown = view(project, args)?.shown(project)?.group.map(|(id, _)| id);
        let names = Names::new(project)?;
        let row = |id: &u32| {
            let Some(doc) = doc_of(project, *id)? else { return Ok(ListRow::gone(*id)) };
            let Some(group) = doc.group(*id) else { return Ok(ListRow::gone(*id)) };
            let note = names.annotations.group(&names.language, &group.key).map(|note| note.description.clone());
            let cells = vec![names.group(group).to_owned(), group.key.clone(), note.unwrap_or_default()];
            let selected = shown == Some(*id);
            Ok(ListRow { vanilla: doc.status(*id), selected, active: selected, ..ListRow::new(*id, cells) })
        };
        ids.iter().map(row).collect()
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        match one(&selection) {
            Some(group) => GparamViews::select_group(project, view_of(args)?, group),
            None => Ok(()),
        }
    }
}

/// A group is empty when none of its fields has a value.
fn has_values(doc: &GparamDoc, group: &Group) -> bool {
    group.fields.iter().any(|field| doc.field(*field).is_some_and(|field| !field.rows.is_empty()))
}

/// `gparam/fields` (`GparamFieldList.cs`). Cells: the name with its number, the key, the description and the name alone.
pub(super) struct FieldList;

impl ListSource for FieldList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let view = view(project, args)?;
        let shown = view.shown(project)?;
        let (Some(doc), Some((_, group))) = (shown.doc, shown.group) else {
            return Ok(ListContent { rows: Vec::new(), docs: docs(&shown) });
        };
        let filter = view.filter(Searched::Fields);
        let names = Names::new(project)?;
        let found = |id: &u32| {
            let Some(field) = doc.field(*id) else { return false };
            let status = || doc.status(*id);
            filter.matches(&Candidate::new(&field.name).alias(names.field(group, field)).status(&status))
        };
        Ok(ListContent { rows: group.fields.iter().copied().filter(found).collect(), docs: docs(&shown) })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let shown = view(project, args)?.shown(project)?.field.map(|(id, _)| id);
        let names = Names::new(project)?;
        let row = |id: &u32| {
            let found = doc_of(project, *id)?.and_then(|doc| {
                let field = doc.field(*id)?;
                Some((doc, doc.group(field.group)?, field))
            });
            let Some((doc, group, field)) = found else { return Ok(ListRow::gone(*id)) };
            let note = names.annotations.field(&names.language, &group.key, &field.key);
            let note = note.map(|note| note.description.clone()).unwrap_or_default();
            let index = group.fields.iter().position(|field| field == id).unwrap_or_default();
            let name = names.field(group, field).to_owned();
            let cells = vec![format!("[{index}] {name}"), field.key.clone(), note, name];
            let selected = shown == Some(*id);
            Ok(ListRow { vanilla: doc.status(*id), selected, active: selected, ..ListRow::new(*id, cells) })
        };
        ids.iter().map(row).collect()
    }

    /// Typing finds the name, not its number.
    fn text(&self, project: &Project, args: &Json, id: u32) -> Result<String> {
        let row = self.rows(project, args, &[id])?.pop();
        Ok(row.and_then(|mut row| row.cells.pop()).unwrap_or_default())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        match one(&selection) {
            Some(field) => GparamViews::select_field(project, view_of(args)?, field),
            None => Ok(()),
        }
    }
}

/// `gparam/values` (`GparamValueList.cs`). Cells: `Row 0`, the ID, the time of day (empty in files without one), and then the
/// parts of the value.
pub(super) struct ValueList;

impl ListSource for ValueList {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let view = view(project, args)?;
        let shown = view.shown(project)?;
        let (Some(doc), Some((field, _))) = (shown.doc, shown.field) else {
            return Ok(ListContent { rows: Vec::new(), docs: docs(&shown) });
        };
        let filter = view.filter(Searched::Values);
        let rows = doc.rows(field).filter(|(_, row)| filter.matches(&Candidate::new(&row.id.to_string())));
        Ok(ListContent { rows: rows.map(|(id, _)| id).collect(), docs: docs(&shown) })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let view = view(project, args)?;
        let shown = view.shown(project)?;
        let (Some(doc), Some((_, group)), Some((_, field))) = (shown.doc, shown.group, shown.field) else {
            return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect());
        };
        let words = project.shared.get::<Localization>();
        let style = Style::of(project, group, field)?;
        let selected = view.rows(&shown);
        let active = view.active(&shown);
        let row = |id: &u32| {
            let index = field.rows.iter().position(|row| row == id);
            let Some((index, row)) = index.zip(doc.row(*id)) else { return ListRow::gone(*id) };
            let time = match doc.has_time_of_day() {
                true => props::format(&FieldValue::F32(row.time_of_day)),
                false => String::new(),
            };
            let mut cells = vec![words.format("GPARAM_ValueList_Row_Selectable", &[&index]), row.id.to_string(), time];
            cells.extend(style.texts(&row.value));
            ListRow { selected: selected.contains(id), active: active == Some(*id), ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    /// Typing finds the ID.
    fn text(&self, project: &Project, _args: &Json, id: u32) -> Result<String> {
        let row = doc_of(project, id)?.and_then(|doc| doc.row(id));
        Ok(row.map(|row| row.id.to_string()).unwrap_or_default())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        GparamViews::select_rows(project, view_of(args)?, &selection)
    }
}
