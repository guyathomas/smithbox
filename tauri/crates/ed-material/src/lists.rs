//! The lists of the page. Those of a view have it as their one argument; what they show and search is in [`MaterialView`].

use std::sync::Arc;

use sb_contract::list::{ListContent, ListSelection, VanillaStatus};
use sb_contract::{AppError, DocId, ListRow, ListSource, Project, Registry, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use sb_settings::Settings;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value as Json;

use crate::bank::{Binder, MaterialBank, MaterialFile, VanillaMaterials};
use crate::edit::{MaterialView, MaterialViews, SearchedList};
use crate::material::{short_name, MaterialKinds};
use crate::scans::TextureIndex;

pub fn register(r: &mut Registry) {
    r.list("material/containers", Arc::new(Containers));
    r.list("material/files", Arc::new(Files));
    r.list("material/texture-names", Arc::new(TextureNames));
}

#[derive(Deserialize)]
struct OfView {
    view: u32,
}

fn args<T: DeserializeOwned>(args: &Json) -> Result<T> {
    T::deserialize(args).map_err(|error| AppError::invalid(error.to_string()))
}

fn view_of<'a>(project: &'a Project, of: &Json) -> Result<&'a MaterialView> {
    project.parts.get::<MaterialViews>()?.get(args::<OfView>(of)?.view)
}

fn one(selection: &ListSelection) -> Option<u32> {
    selection.active.or(selection.ids.last().copied())
}

fn flag(is_it: bool) -> String {
    if is_it { "1" } else { "" }.to_owned()
}

/// `material/containers` (`MaterialContainerList.cs`): the binders of the kind that the view shows, by name. Cells: the name, the path,
/// and whether something in it isn't saved. The id is the document.
struct Containers;

impl ListSource for Containers {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let (view, bank) = (view_of(project, args)?, project.parts.get::<MaterialBank>()?);
        let search = view.list_search(SearchedList::Containers);
        let filter = Filter::parse(&search.text, search.exact);
        let is_shown = |binder: &&Binder| {
            binder.source == view.source() && (filter.is_empty() || filter.matches(&Candidate::new(&binder.name)))
        };
        let mut binders: Vec<_> = bank.binders().iter().filter(is_shown).collect();
        binders.sort_by_cached_key(|binder| binder.name.to_lowercase());
        // Of all, so that the marks of each are kept up to date
        let docs = bank.binders().iter().map(|binder| binder.doc).collect();
        Ok(ListContent { rows: binders.into_iter().map(|binder| binder.doc.0).collect(), docs })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let (view, bank) = (view_of(project, args)?, project.parts.get::<MaterialBank>()?);
        let row = |id: &u32| {
            let Some(binder) = bank.binder(DocId(*id)) else { return ListRow::gone(*id) };
            let is_unsaved = project.documents().is_unsaved(binder.doc);
            let selected = view.selection().binder == Some(binder.doc);
            let cells = vec![binder.name.clone(), binder.path.as_str().to_owned(), flag(is_unsaved)];
            ListRow { selected, active: selected, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let bank = project.parts.get::<MaterialBank>()?;
        let Some(binder) = one(&selection).and_then(|id| bank.binder(DocId(id))) else { return Ok(()) };
        let (source, doc) = (binder.source, binder.doc);
        MaterialViews::update(project, args::<OfView>(of)?.view, |view| {
            // The list says so again when it gets the focus, and that must not lose the file
            if view.source() != source || view.selection().binder != Some(doc) {
                view.select_binder(source, doc);
            }
        })
    }
}

/// `material/files` (`MaterialFileList.cs`): the materials of the binder in its order, also those that can't be read. Cells: the
/// name or, with the setting, the path; whether it isn't saved; and whether it can't be read.
struct Files;

impl ListSource for Files {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let (view, bank) = (view_of(project, args)?, project.parts.get::<MaterialBank>()?);
        let Some(binder) = view.selection().binder.and_then(|doc| bank.binder(doc)) else {
            return Ok(ListContent::default());
        };
        let vanilla = project.parts.get::<VanillaMaterials>()?;
        let modified_only = project.shared.get::<Settings>().material_editor.MaterialEditor_FileList_Modified_Only;
        let search = view.list_search(SearchedList::Files);
        let (filter, kinds) = (Filter::parse(&search.text, search.exact), view.kinds());
        let is_shown = |file: &&MaterialFile| {
            let status = || vanilla.status(binder, file);
            let is_kind =
                || file.material().is_some_and(|material| MaterialKinds::of(&file.key, material).has_all(kinds));
            (filter.is_empty() || filter.matches(&Candidate::new(&file.key).status(&status)))
                && (!modified_only || matches!(status(), VanillaStatus::Added | VanillaStatus::Modified))
                && (kinds == MaterialKinds::default() || is_kind())
        };
        let rows = binder.files().iter().filter(is_shown).map(|file| file.id).collect();
        Ok(ListContent { rows, docs: vec![binder.doc] })
    }

    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let (view, bank) = (view_of(project, args)?, project.parts.get::<MaterialBank>()?);
        let vanilla = project.parts.get::<VanillaMaterials>()?;
        let is_full = project.shared.get::<Settings>().material_editor.MaterialEditor_FileList_DisplayFullPath;
        let row = |id: &u32| {
            let Some((binder, _, file)) = bank.find(*id) else { return ListRow::gone(*id) };
            let name = if is_full { &*file.key } else { short_name(&file.key) };
            let selected = view.selection().file == Some(*id);
            let cells = vec![name.to_owned(), flag(file.is_modified()), flag(file.material().is_none())];
            let vanilla = vanilla.status(binder, file);
            ListRow { vanilla, selected, active: selected, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    /// Typing finds the name, whatever is shown.
    fn text(&self, project: &Project, _: &Json, id: u32) -> Result<String> {
        let found = project.parts.get::<MaterialBank>()?.find(id);
        Ok(found.map(|(.., file)| short_name(&file.key).to_owned()).unwrap_or_default())
    }

    fn select(&self, project: &mut Project, of: &Json, selection: ListSelection) -> Result<()> {
        let Some(id) = one(&selection) else { return Ok(()) };
        // One that can't be read is shown, but can't be selected
        let Ok((binder, ..)) = project.parts.get::<MaterialBank>()?.material(id) else { return Ok(()) };
        let (source, doc) = (binder.source, binder.doc);
        MaterialViews::update(project, args::<OfView>(of)?.view, |view| view.select_file(source, doc, id))
    }
}

#[derive(Deserialize)]
struct Search {
    text: String,
}

/// `material/texture-names` with a text: the names of the last texture scan with that text in them, to pick one. Cells: the name, and
/// the first containers that have it.
struct TextureNames;

const CONTAINERS_SHOWN: usize = 5;

impl ListSource for TextureNames {
    fn build(&self, project: &Project, of: &Json) -> Result<ListContent> {
        let rows = project.parts.get::<TextureIndex>()?.find(&args::<Search>(of)?.text);
        Ok(ListContent { rows, docs: Vec::new() })
    }

    fn rows(&self, project: &Project, _: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let index = project.parts.get::<TextureIndex>()?;
        let row = |id: &u32| {
            let Some(name) = index.name(*id) else { return ListRow::gone(*id) };
            let containers: Vec<_> = index.containers(name).take(CONTAINERS_SHOWN).collect();
            ListRow::new(*id, vec![name.to_owned(), containers.join("\n")])
        };
        Ok(ids.iter().map(row).collect())
    }
}
