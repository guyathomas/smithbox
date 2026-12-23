use std::collections::HashMap;

use sb_contract::list::{ListContent, ListRow, ListSelection, SelectMode};
use sb_contract::{AppError, DocId, ListSource, Project, Result};
use sb_core::filter::{Candidate, Filter};
use sb_edit::Edit;
use serde::Deserialize;
use serde_json::Value;
use ts_rs::TS;

use super::model::{language, text, Entry, EntryList, ListKind, Metadata, Page};

/// The types of aliases, or the enums. A row is a list, with its name, the number of entries, and a text when it is unsaved.
/// Selecting one shows it.
pub struct Lists;

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ListsArgs {
    pub page: Page,
    /// In the syntax of the search boxes.
    #[serde(default)]
    pub filter: String,
}

/// The entries of one list: id, name and tags of an alias; value, name and description of an option.
pub struct Entries;

#[derive(Debug, Clone, Deserialize, TS)]
pub struct EntriesArgs {
    pub list: DocId,
    #[serde(default)]
    pub filter: String,
}

/// Whether the search box above the entries lets this one through.
pub fn is_shown(filter: &Filter, entry: &Entry) -> bool {
    match entry {
        _ if filter.is_empty() => true,
        Entry::Alias(alias) => {
            filter.matches(&Candidate::new(&alias.id).alias(&alias.name).secondary(&alias.tags.join(", ")))
        }
        Entry::Option(option) => {
            let names: Vec<_> = option.names.iter().map(|name| name.text.as_str()).collect();
            filter.matches(&Candidate::new(&option.key).alias(&names.join("\n")))
        }
    }
}

impl ListSource for Lists {
    fn build(&self, project: &Project, args: &Value) -> Result<ListContent> {
        let args = ListsArgs::deserialize(args)?;
        let filter = Filter::parse(&args.filter, false);
        let metadata = Metadata::of(project)?;
        let matches = |list: &&EntryList| {
            let key = match &list.kind {
                ListKind::Aliases(alias_type) => alias_type.name(),
                ListKind::Enum { key, .. } => key,
            };
            filter.is_empty() || filter.matches(&Candidate::new(key).alias(&list.name(project)))
        };
        Ok(ListContent {
            rows: metadata.lists(args.page).filter(matches).map(|list| list.doc.0).collect(),
            docs: metadata.lists(args.page).map(|list| list.doc).collect(),
        })
    }

    fn rows(&self, project: &Project, args: &Value, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args = ListsArgs::deserialize(args)?;
        let metadata = Metadata::of(project)?;
        let shown = metadata.shown(args.page).map(|list| list.doc);
        let row = |id: &u32| {
            let Ok(list) = metadata.list(DocId(*id)) else { return ListRow::gone(*id) };
            let is_unsaved = project.documents().is_unsaved(list.doc);
            let unsaved = if is_unsaved { text(project, "KIT_Unsaved") } else { String::new() };
            let is_shown = shown == Some(list.doc);
            let cells = vec![list.name(project), list.items.len().to_string(), unsaved];
            ListRow { selected: is_shown, active: is_shown, ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, _args: &Value, selection: ListSelection) -> Result<()> {
        // Something stays shown when the user clicks beside the rows
        let Some(id) = selection.active.or_else(|| selection.ids.first().copied()) else { return Ok(()) };
        let doc = DocId(id);
        let metadata = Metadata::of(project)?;
        let page = metadata.list(doc)?.page();
        let shown = metadata.shown(page).map(|list| list.doc);
        if shown != Some(doc) {
            // As in C#. Delete works from here too, and would be for entries that were selected long before. One that comes
            // right now may still name the other list
            for doc in shown.into_iter().chain([doc]) {
                let nothing = ListSelection { ids: Vec::new(), active: None, mode: SelectMode::Replace };
                Metadata::select(project, doc, &nothing)?;
            }
        }
        Metadata::show(project, doc)
    }
}

impl ListSource for Entries {
    fn build(&self, project: &Project, args: &Value) -> Result<ListContent> {
        let args = EntriesArgs::deserialize(args)?;
        let filter = Filter::parse(&args.filter, false);
        let list = Metadata::of(project)?.list(args.list)?;
        let shown = list.items.iter().filter(|item| is_shown(&filter, &item.entry));
        Ok(ListContent { rows: shown.map(|item| item.id).collect(), docs: vec![list.doc] })
    }

    fn rows(&self, project: &Project, args: &Value, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args = EntriesArgs::deserialize(args)?;
        let list = Metadata::of(project)?.list(args.list)?;
        let language = language(project);
        let mut places: HashMap<_, _> = ids.iter().enumerate().map(|(at, id)| (*id, at)).collect();
        let mut rows: Vec<_> = ids.iter().map(|id| ListRow::gone(*id)).collect();
        for item in &list.items {
            if places.is_empty() {
                break;
            }
            let Some(at) = places.remove(&item.id) else { continue };
            let cells = match &*item.entry {
                Entry::Alias(alias) => vec![alias.id.clone(), alias.name.clone(), alias.tags.join(", ")],
                Entry::Option(option) => vec![
                    option.key.clone(),
                    option.name(&language).to_owned(),
                    option.description(&language).to_owned(),
                    // For an option without a name in this language, unlike one with an empty name
                    if option.names.iter().any(|name| name.language == language) {
                        String::new()
                    } else {
                        language.clone()
                    },
                ],
            };
            rows[at] = ListRow {
                selected: list.is_selected(item.id),
                active: list.active() == Some(item.id),
                ..ListRow::new(item.id, cells)
            };
        }
        Ok(rows)
    }

    fn select(&self, project: &mut Project, args: &Value, selection: ListSelection) -> Result<()> {
        let args = EntriesArgs::deserialize(args)?;
        Metadata::select(project, args.list, &selection)
    }
}

/// The ids and names of a list for the clipboard.
pub fn as_text(project: &Project, list: DocId, line: impl Fn(&str, &str) -> Option<String>) -> Result<String> {
    let list = Metadata::of(project)?.list(list)?;
    if list.page() != Page::Aliases {
        return Err(AppError::unsupported("Only aliases can be copied"));
    }
    let lines: Vec<_> = list.items.iter().filter_map(|item| line(item.entry.id(), item.entry.name(""))).collect();
    Ok(lines.join("\n"))
}
