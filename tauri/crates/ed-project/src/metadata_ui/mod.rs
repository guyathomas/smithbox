//! The Aliases and Enums pages of the Project Editor (`ProjectAliasMenu.cs`, `ProjectEnumMenu.cs`). Package
//! `core-metadata-ui` (tauri/docs/packages.tsv).
//!
//! [`Metadata`] is a part of every open project. Each edit is one of the actions here and is at once in the
//! [`ProjectModel`]'s aliases or in the enums of [`ParamAssets`](ed_param::assets::ParamAssets), where the other editors
//! look them up.

mod actions;
mod commands;
mod lists;
mod model;
mod other_editors;
mod saving;

use std::cmp::Ordering;
use std::sync::Arc;

use sb_contract::{
    Availability, Descriptor, Editor, Project, Registry, Result, SaveReport, SaveScope, TaskContext, UnsavedFile,
};
use sb_edit::Edit;
use sb_project::project_model::names::{culture_order, natural_order};
use sb_project::project_model::ProjectModel;

pub use actions::{Reorder, SetEntry, Splice};
pub use commands::*;
pub use lists::{EntriesArgs, ListsArgs};
pub use model::{Entry, EntryField, EntryList, Item, ListKind, Metadata, Page, Place, EDITOR};
pub use other_editors::{alias_doc, save_alias};

pub fn register(r: &mut Registry) {
    r.editor(Arc::new(ProjectEditor));
    commands::register(r);
}

/// Sorts entries as C# does. Aliases: numbers inside an id count by their value. Options: numbers by their value, then the
/// others. Equal ones stay in their order.
///
/// `ParamEnumOption.CompareTo` compares a number with another text as two texts, which is no order at all for some lists
/// and nearly always this one for the rest.
pub fn sort<T>(items: &mut [T], entry: impl Fn(&T) -> &Entry) {
    let number = |entry: &Entry| entry.id().trim().parse::<i32>().ok();
    items.sort_by(|a, b| {
        let (a, b) = (entry(a), entry(b));
        match a {
            Entry::Alias(_) => natural_order(a.id(), b.id()),
            Entry::Option(_) => match (number(a), number(b)) {
                (Some(a), Some(b)) => a.cmp(&b),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => culture_order(a.id(), b.id()),
            },
        }
    });
}

/// The files of a project that no other editor has.
pub struct ProjectEditor;

impl Editor for ProjectEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, _descriptor: &Descriptor) -> Availability {
        Availability::Available
    }

    fn load(&self, cx: &TaskContext) -> Result<()> {
        // The entries are copied without a lock: some games have tens of thousands
        let model = cx.read(|project| Ok(project.parts.get::<ProjectModel>()?.clone()))?;
        let entries = model::alias_entries(&model.aliases);
        let shipped = saving::read_shipped(&model);
        cx.edit(|project| Metadata::open(project, entries, shipped))
    }

    fn unload(&self, project: &mut Project) {
        if let Err(error) = Metadata::close(project) {
            tracing::error!("The aliases and enums weren't closed: {error}");
        }
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(metadata) = Metadata::of(project) else { return Vec::new() };
        let lists = Page::ALL.into_iter().flat_map(|page| metadata.lists(page));
        let lists = lists.filter(|list| project.documents().is_unsaved(list.doc));
        let file = |list: &EntryList| {
            let group = match list.page() {
                Page::Aliases => "UNSAVED_Metadata_Aliases",
                Page::Enums => "UNSAVED_Metadata_Enums",
            };
            let name = format!("{}: {}", model::text(project, group), list.name(project));
            UnsavedFile { editor: EDITOR.to_owned(), name, doc: Some(list.doc) }
        };
        lists.map(file).collect()
    }

    fn save(&self, cx: &TaskContext, scope: SaveScope) -> Result<SaveReport> {
        sb_edit::save(cx, |project| saving::pending_files(project, scope))
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let Ok(metadata) = Metadata::of(project) else { return };
        let docs: Vec<_> = Page::ALL.into_iter().flat_map(|page| metadata.lists(page)).map(|list| list.doc).collect();
        docs.into_iter().for_each(|doc| project.mark_unsaved(doc));
    }

    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]) {
        if let Some(page) = Page::of_view(view) {
            Metadata::reveal(project, page, objects);
        }
    }
}
