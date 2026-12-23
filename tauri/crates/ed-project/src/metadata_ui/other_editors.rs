//! For the editors that name what they show in the project's aliases, such as sounds, effects and models
//! (`SaveIndividualAlias` in `ProjectAliasMenu.cs`).

use std::cell::Cell;

use sb_contract::{DocId, Project, Result, SaveReport, TaskContext};
use sb_edit::Edit;
use sb_project::project_model::{AliasEntry, AliasType, ProjectModel};

use super::actions::{SetEntry, Splice};
use super::commands::{boxed, edit};
use super::model::{Entry, EntryField, ListKind, Metadata, Page};
use super::saving::pending_file;

/// The document of the aliases of a type. What shows their names has it among its `docs`, and so follows every edit, also
/// those on the Aliases page.
pub fn alias_doc(project: &Project, of: AliasType) -> Result<DocId> {
    let mut lists = Metadata::of(project)?.lists(Page::Aliases);
    let list = lists.find(|list| list.kind == ListKind::Aliases(of)).expect("every type has a list");
    Ok(list.doc)
}

/// Gives something a name, or takes it away when `name` is empty, and saves the aliases of its type in the project at once,
/// as C# does: also those that were edited on the Aliases page. `tags` are for a new alias.
///
/// It is a step in the history of the Aliases page. When the file can't be written, the report says so and the alias stays
/// unsaved; the same name again tries once more. Nothing is written when that is the name in the file.
pub fn save_alias(cx: &TaskContext, of: AliasType, id: &str, name: &str, tags: &[&str]) -> Result<SaveReport> {
    let name = name.trim();
    let is_new = Cell::new(false);
    let edit_alias = |project: &mut Project| {
        let doc = alias_doc(project, of)?;
        // The one that is shown for this id, also when there are more in other letters
        let shown = project.parts.get::<ProjectModel>()?.aliases.find(of, id).map(|alias| alias.id.clone());
        let changes = Metadata::in_place(project, |project| {
            edit(project, doc, |project, list| {
                let old = shown.and_then(|shown| list.items.iter().find(|item| item.entry.id() == shown));
                Ok(match old {
                    None if name.is_empty() => None,
                    Some(old) if name.is_empty() => Some(boxed(Splice::delete(project, list, &[old.id]))),
                    Some(old) => {
                        let new = old.entry.with(EntryField::Name, name, "")?;
                        SetEntry::new(project, list, old.id, new)?.map(boxed)
                    }
                    None => {
                        let tags = tags.iter().map(|tag| (*tag).to_owned()).collect();
                        let new =
                            AliasEntry { id: id.to_owned(), name: name.to_owned(), tags, ..AliasEntry::default() };
                        Some(boxed(Splice::add(project, list, Entry::Alias(new), false)))
                    }
                })
            })
        })?;
        is_new.set(changes.is_some());
        Ok(())
    };
    // In one turn: a reload between the edit and the save would put the old name back, and that would be saved
    sb_edit::edit_and_save(cx, edit_alias, |project| {
        let doc = alias_doc(project, of)?;
        if !is_new.get() && !project.documents().is_unsaved(doc) {
            return Ok(Vec::new());
        }
        Ok(vec![pending_file(project, Metadata::of(project)?.list(doc)?)?])
    })
}
