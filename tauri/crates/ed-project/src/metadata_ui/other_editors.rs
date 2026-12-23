//! For the editors that name what they show in the project's aliases, such as sounds, effects and models
//! (`SaveIndividualAlias` in `ProjectAliasMenu.cs`).

use sb_contract::{DocId, Project, Result, SaveReport, TaskContext};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{AliasEntry, AliasType};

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
/// unsaved. Nothing is written when the name is that already.
pub fn save_alias(cx: &TaskContext, of: AliasType, id: &str, name: &str, tags: &[&str]) -> Result<SaveReport> {
    let name = name.trim();
    let wanted = to_lower_invariant(id);
    let changed = cx.edit(|project| {
        let doc = alias_doc(project, of)?;
        let changes = Metadata::in_place(project, |project| {
            edit(project, doc, |project, list| {
                // In any case, as they are looked up
                let old = list.items.iter().find(|item| to_lower_invariant(item.entry.id()) == wanted);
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
        Ok(changes.map(|_| doc))
    })?;
    let Some(doc) = changed else { return Ok(SaveReport::default()) };
    sb_edit::save(cx, |project| Ok(vec![pending_file(project, Metadata::of(project)?.list(doc)?)?]))
}
