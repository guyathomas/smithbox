//! `havok/binders`: the binders of a category (`HavokBinderView.cs`).

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection, SelectMode};
use sb_contract::{HistoryId, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::Candidate;
use sb_edit::Edit;
use sb_project::project_model::{FileEntry, ProjectModel};
use sb_project::vfs::ProjectFiles;
use sb_settings::Settings;
use serde::Deserialize;
use serde_json::Value as Json;

use super::names::binder_alias;
use super::show::{ask, is_of_type, ShowHavok};
use super::views::{HavokEditorId, HavokViews};
use super::{args, flag, Search};
use crate::bank::{binder_status, Category, HavokBank, HavokBinder, HAVOK};

pub(super) fn register(r: &mut Registry) {
    r.list("havok/binders", Arc::new(Binders));
}

/// `{ view, text, exact }`, for the category of a view of the Havok Editor. Cells: the name or the path, the alias if the
/// settings show it, whether something in the binder isn't saved, and the path.
struct Binders;

#[derive(Deserialize)]
struct Args {
    view: u32,
    #[serde(flatten)]
    search: Search,
}

fn listed(project: &Project, view: u32) -> Result<(Option<Category>, &[FileEntry])> {
    let category = project.parts.get::<HavokViews>()?.get(HistoryId { editor: HAVOK, view })?.category;
    let locator = &project.parts.get::<ProjectModel>()?.locator;
    Ok((category, category.map_or(&[], |category| category.binders(locator))))
}

/// Whether anything in a binder isn't saved: its list of files or a file.
pub(super) fn is_unsaved(project: &Project, binder: &HavokBinder) -> bool {
    let documents = project.documents();
    let is_open = |file: u32| binder.doc(file).is_some_and(|doc| documents.is_unsaved(doc));
    documents.is_unsaved(binder.id) || binder.all_files().any(|file| is_open(file.uid))
}

impl ListSource for Binders {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let Args { view, search } = args(of)?;
        let (category, binders) = listed(project, view)?;
        let Some(category) = category else { return Ok(ListContent::default()) };
        let settings = &project.shared.get::<Settings>().havok_editor;
        let aliases = &project.parts.get::<ProjectModel>()?.aliases;
        let files = project.parts.get::<ProjectFiles>()?;
        let ids = &project.parts.get::<HavokViews>()?.binder_rows;
        let filter = search.filter();
        let is_shown = |binder: &&FileEntry| {
            let kind = settings.HavokEditor_FileList_Collision_Type_Filter;
            if category == Category::Map_Collision && !is_of_type(&binder.name, kind) {
                return false;
            }
            if filter.is_empty() {
                return true;
            }
            let name =
                if settings.HavokEditor_BinderList_Display_Full_Path { binder.path.as_str() } else { &binder.name };
            let alias = match settings.HavokEditor_BinderList_Display_Aliases {
                true => binder_alias(aliases, category, &binder.name),
                false => "",
            };
            let status = || binder_status(files, &binder.path);
            filter.matches(&Candidate::new(name).alias(alias).status(&status))
        };
        let rows = binders.iter().filter(is_shown).map(|binder| ids.id(project, &binder.path)).collect();
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, of: &Json, rows: &[u32]) -> Result<Vec<ListRow>> {
        let view = args::<Args>(of)?.view;
        let views = project.parts.get::<HavokViews>()?;
        let state = views.get(HistoryId { editor: HAVOK, view })?;
        let model = project.parts.get::<ProjectModel>()?;
        let (bank, files) = (project.parts.get::<HavokBank>()?, project.parts.get::<ProjectFiles>()?);
        let settings = &project.shared.get::<Settings>().havok_editor;
        let row = |row: &u32| {
            let path = views.binder_rows.of(*row);
            let entry = path.as_ref().and_then(|path| model.locator.find(path));
            let (Some(path), Some(entry), Some(category)) = (path, entry, state.category) else {
                return ListRow::gone(*row);
            };
            let is_path = settings.HavokEditor_BinderList_Display_Full_Path;
            let alias = match settings.HavokEditor_BinderList_Display_Aliases {
                true => binder_alias(&model.aliases, category, &entry.name),
                false => "",
            };
            let cells = vec![
                if is_path { path.to_string() } else { entry.name.clone() },
                alias.to_owned(),
                flag(bank.binder(&path).is_some_and(|binder| is_unsaved(project, binder))),
                path.to_string(),
            ];
            let selected = state.binder.as_ref() == Some(&path);
            let vanilla = binder_status(files, &path);
            ListRow { vanilla, selected, active: selected, ..ListRow::new(*row, cells) }
        };
        Ok(rows.iter().map(row).collect())
    }

    /// The page starts `havok/view/show` for it.
    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let view = args::<Args>(of)?.view;
        if selection.mode != SelectMode::Replace {
            return Ok(());
        }
        let history = HistoryId { editor: HAVOK, view };
        let views = project.parts.get::<HavokViews>()?;
        let row = selection.active.or(selection.ids.first().copied());
        let Some(binder) = row.and_then(|row| views.binder_rows.of(row)) else { return Ok(()) };
        let Some(category) = views.get(history)?.category else { return Ok(()) };
        let binder = binder.to_string();
        ask(project, history, ShowHavok { editor: HavokEditorId::Havok, view, category, binder, file: None })
    }
}
