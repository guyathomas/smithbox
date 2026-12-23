use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ed_param::assets::{EnumOption, LanguageText, ParamAssets, ParamEnum};
use parking_lot::Mutex;
use sb_contract::event::{ViewChange, ViewChanged};
use sb_contract::list::{ListSelection, SelectMode};
use sb_contract::{AppError, DocId, Event, HistoryId, Part, Project, Result};
use sb_edit::{DocKey, Edit, Replaced, UnsavedRule};
use sb_project::project_model::{AliasEntry, AliasType, Aliases, ProjectModel};
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use serde_json::{Map, Value};
use ts_rs::TS;

use super::saving::Shipped;

pub const EDITOR: &str = "project";

/// Aliases and enums are two pages, each with a history of its own, as in C#.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum Page {
    Aliases,
    Enums,
}

impl Page {
    pub const ALL: [Self; 2] = [Self::Aliases, Self::Enums];

    /// The number of the page as a view of the editor.
    pub fn view(self) -> u32 {
        match self {
            Self::Aliases => 1,
            Self::Enums => 2,
        }
    }

    pub fn of_view(view: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.view() == view)
    }

    pub fn history(self) -> HistoryId {
        HistoryId { editor: EDITOR, view: self.view() }
    }
}

/// A row of either page.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Alias(AliasEntry),
    Option(EnumOption),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
pub enum EntryField {
    /// The value of an option.
    Id,
    Name,
    /// Only aliases have them. Typed with commas between them.
    Tags,
    /// Only for options.
    Description,
}

impl Entry {
    pub fn id(&self) -> &str {
        match self {
            Self::Alias(alias) => &alias.id,
            Self::Option(option) => &option.key,
        }
    }

    /// An option has texts in several languages. `language` is that of the param annotations.
    pub fn name(&self, language: &str) -> &str {
        match self {
            Self::Alias(alias) => &alias.name,
            Self::Option(option) => option.name(language),
        }
    }

    /// The same with what the user typed into one field.
    pub fn with(&self, field: EntryField, text: &str, language: &str) -> Result<Self> {
        let mut new = self.clone();
        match (&mut new, field) {
            (Self::Alias(alias), EntryField::Id) => text.clone_into(&mut alias.id),
            (Self::Alias(alias), EntryField::Name) => text.clone_into(&mut alias.name),
            (Self::Alias(alias), EntryField::Tags) => {
                alias.tags = text.split(',').map(str::trim).filter(|tag| !tag.is_empty()).map(str::to_owned).collect();
            }
            (Self::Option(option), EntryField::Id) => text.clone_into(&mut option.key),
            (Self::Option(option), EntryField::Name) => set_text(&mut option.names, language, text),
            (Self::Option(option), EntryField::Description) => {
                set_text(&mut option.descriptions, language, text);
                option.descriptions.retain(|entry| entry.language != language || !entry.text.is_empty());
            }
            _ => return Err(AppError::invalid(format!("There is no field {field:?}"))),
        }
        Ok(new)
    }

    /// What Duplicate makes of it.
    pub fn copy(&self, language: &str) -> Self {
        let name = format!("{}_1", self.name(language));
        self.with(EntryField::Name, &name, language).expect("every entry has a name")
    }
}

/// A language without a text gets one, unless that is empty.
fn set_text(texts: &mut Vec<LanguageText>, language: &str, text: &str) {
    match texts.iter_mut().find(|entry| entry.language == language) {
        Some(entry) => text.clone_into(&mut entry.text),
        None if text.is_empty() => {}
        None => texts.push(LanguageText { language: language.to_owned(), text: text.to_owned() }),
    }
}

/// An entry keeps its id while it is edited and moved, and when it comes back with an undo.
#[derive(Debug, Clone)]
pub struct Item {
    pub id: u32,
    pub entry: Arc<Entry>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ListKind {
    Aliases(AliasType),
    Enum { key: String, names: Vec<LanguageText> },
}

/// Where a list is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The user's project.
    Project,
    /// The source folder of the program, for its developers.
    Base,
}

/// The keys of entries that this program doesn't know, by the id of the entry.
pub type UnknownKeys = Arc<Mutex<HashMap<u32, Map<String, Value>>>>;

/// The aliases of one type or the options of one enum: one file, and one document.
pub struct EntryList {
    pub doc: DocId,
    pub kind: ListKind,
    /// In the order the user gave them. A file has them sorted.
    pub items: Vec<Item>,
    /// What this program knows to be in the files: the entries as they were loaded or last written. By [`Place`].
    pub written: [Arc<Vec<Item>>; 2],
    pub unknown: UnknownKeys,
    selected: HashSet<u32>,
    active: Option<u32>,
}

impl EntryList {
    fn new(doc: DocId, kind: ListKind, items: Vec<Item>) -> Self {
        let written = Arc::new(items.clone());
        Self {
            doc,
            kind,
            items,
            written: [written.clone(), written],
            unknown: UnknownKeys::default(),
            selected: HashSet::new(),
            active: None,
        }
    }

    pub fn page(&self) -> Page {
        match self.kind {
            ListKind::Aliases(_) => Page::Aliases,
            ListKind::Enum { .. } => Page::Enums,
        }
    }

    /// As the user knows it.
    pub fn name(&self, project: &Project) -> String {
        match &self.kind {
            ListKind::Aliases(alias_type) => text(project, alias_type.name_key()),
            ListKind::Enum { key, names } => {
                let language = language(project);
                let name = names.iter().find(|name| name.language == language && !name.text.is_empty());
                name.map_or(key, |name| &name.text).clone()
            }
        }
    }

    pub fn is_selected(&self, id: u32) -> bool {
        self.selected.contains(&id)
    }

    pub fn active(&self) -> Option<u32> {
        self.active
    }

    fn select(&mut self, ids: &[u32], active: Option<u32>) {
        self.selected = ids.iter().copied().collect();
        self.active = active;
    }

    fn drop_gone(&mut self) {
        if self.selected.is_empty() && self.active.is_none() {
            return;
        }
        let there: HashSet<_> = self.items.iter().map(|item| item.id).collect();
        self.selected.retain(|id| there.contains(id));
        self.active = self.active.filter(|id| there.contains(id));
    }
}

/// The lists of an open project. Those of the aliases are there from the start, those of the enums from when the page is
/// first shown: the params are loaded at the same time as this editor.
///
/// The program's other editors use [`Aliases`] and [`ParamAssets`], so every change goes there too.
#[derive(Default)]
pub struct Metadata {
    lists: Vec<EntryList>,
    /// By page.
    shown: [Option<DocId>; 2],
    keeps_view: bool,
    pub shipped: Shipped,
}

impl Part for Metadata {}

pub fn text(project: &Project, key: &str) -> String {
    project.shared.get::<Localization>().get(key).to_owned()
}

/// Of the names and descriptions in the enums.
pub fn language(project: &Project) -> String {
    project.shared.get::<Settings>().param_editor.ParamEditor_Annotation_Language.clone()
}

/// Entries of every type, also of those the game has no file for: they can be added.
pub fn alias_entries(aliases: &Aliases) -> Vec<(AliasType, Vec<Arc<Entry>>)> {
    let entries = |of: AliasType| aliases.list(of).iter().map(|alias| Arc::new(Entry::Alias(alias.clone()))).collect();
    AliasType::ALL.iter().map(|alias_type| (*alias_type, entries(*alias_type))).collect()
}

impl Metadata {
    pub fn of(project: &Project) -> Result<&Self> {
        project.parts.get()
    }

    pub fn lists(&self, page: Page) -> impl Iterator<Item = &EntryList> {
        self.lists.iter().filter(move |list| list.page() == page)
    }

    pub fn list(&self, doc: DocId) -> Result<&EntryList> {
        self.lists.iter().find(|list| list.doc == doc).ok_or_else(|| AppError::not_found("This list isn't open"))
    }

    pub fn list_mut(&mut self, doc: DocId) -> Result<&mut EntryList> {
        let list = self.lists.iter_mut().find(|list| list.doc == doc);
        list.ok_or_else(|| AppError::not_found("This list isn't open"))
    }

    pub fn shown(&self, page: Page) -> Option<&EntryList> {
        self.list(self.shown[page as usize]?).ok()
    }

    pub fn open(project: &mut Project, aliases: Vec<(AliasType, Vec<Arc<Entry>>)>, shipped: Shipped) -> Result<()> {
        let mut lists = Vec::with_capacity(aliases.len());
        for (alias_type, entries) in aliases {
            let doc = project
                .open_doc(DocKey::new(EDITOR, format!("Aliases/{}", alias_type.name())), UnsavedRule::Differs)?;
            lists.push(EntryList::new(doc, ListKind::Aliases(alias_type), items(project, entries)?));
        }
        project.parts.insert(Self { lists, shipped, ..Self::default() });
        Ok(())
    }

    pub fn close(project: &mut Project) -> Result<()> {
        let Ok(metadata) = Self::of(project) else { return Ok(()) };
        let docs: Vec<_> = metadata.lists.iter().map(|list| list.doc).collect();
        for doc in docs {
            project.close_doc(doc)?;
        }
        project.parts.remove::<Self>();
        Ok(())
    }

    /// Takes the aliases that were read again. Their edits and steps are lost.
    pub fn replace_aliases(
        project: &mut Project,
        aliases: Aliases,
        entries: Vec<(AliasType, Vec<Arc<Entry>>)>,
    ) -> Result<()> {
        let docs: Vec<_> = Self::of(project)?.lists(Page::Aliases).map(|list| list.doc).collect();
        project.replace(&docs, |project| {
            let entries = entries.into_iter().map(|(of, entries)| Ok((of, items(project, entries)?)));
            let entries: Vec<_> = entries.collect::<Result<_>>()?;
            project.parts.get_mut::<ProjectModel>()?.aliases = aliases;
            let lists = &mut project.parts.get_mut::<Self>()?.lists;
            for (alias_type, items) in entries {
                let kind = ListKind::Aliases(alias_type);
                if let Some(list) = lists.iter_mut().find(|list| list.kind == kind) {
                    *list = EntryList::new(list.doc, kind, items);
                }
            }
            Ok(Replaced::AsSaved)
        })
    }

    /// Makes the lists of the enums from those of the params, and makes them again when the params were loaded again since.
    /// An enum with unsaved edits keeps them. `false` when the project has no params.
    pub fn sync_enums(project: &mut Project) -> Result<bool> {
        let Ok(assets) = project.parts.get::<ParamAssets>() else { return Ok(false) };
        let ours: HashMap<_, _> = Self::of(project)?
            .lists(Page::Enums)
            .filter_map(|list| match &list.kind {
                ListKind::Enum { key, .. } => Some((key.as_str(), list)),
                ListKind::Aliases(_) => None,
            })
            .collect();
        let is_same = |list: &EntryList, new: &ParamEnum| {
            let mut pairs = list.items.iter().zip(&new.options);
            list.items.len() == new.options.len()
                && pairs.all(|(ours, new)| matches!(&*ours.entry, Entry::Option(ours) if ours == new))
        };
        let changed = assets.enums.values().filter(|new| !ours.get(&*new.key).is_some_and(|list| is_same(list, new)));
        let changed: Vec<ParamEnum> = changed.cloned().collect();
        let gone = ours.iter().filter(|(key, _)| !assets.enums.contains_key(**key)).map(|(_, list)| list.doc);
        let gone: Vec<_> = gone.collect();
        let docs: HashMap<String, DocId> = ours.into_iter().map(|(key, list)| (key.to_owned(), list.doc)).collect();
        if changed.is_empty() && gone.is_empty() {
            return Ok(true);
        }

        for doc in gone {
            if project.documents().is_unsaved(doc) {
                publish(project, doc)?;
                continue;
            }
            project.close_doc(doc)?;
            project.parts.get_mut::<Self>()?.lists.retain(|list| list.doc != doc);
        }
        for ParamEnum { key, names, options } in changed {
            let options = options.into_iter().map(|option| Arc::new(Entry::Option(option))).collect();
            let Some(doc) = docs.get(&key).copied() else {
                match project.open_doc(DocKey::new(EDITOR, format!("Enums/{key}")), UnsavedRule::Differs) {
                    Ok(doc) => {
                        let items = items(project, options)?;
                        let list = EntryList::new(doc, ListKind::Enum { key, names }, items);
                        project.parts.get_mut::<Self>()?.lists.push(list);
                    }
                    // On Windows both would be the same file
                    Err(_) => tracing::warn!("There is another enum with the name {key} in other letters"),
                }
                continue;
            };
            if project.documents().is_unsaved(doc) {
                publish(project, doc)?;
                continue;
            }
            project.replace(&[doc], |project| {
                let items = items(project, options)?;
                *project.parts.get_mut::<Self>()?.list_mut(doc)? =
                    EntryList::new(doc, ListKind::Enum { key, names }, items);
                Ok(Replaced::AsSaved)
            })?;
        }
        Ok(true)
    }

    /// Changes the entries of a list, here and where the other editors have them. For actions. `change` must check
    /// everything before it changes something.
    pub fn change<R>(project: &mut Project, doc: DocId, change: impl FnOnce(&mut Vec<Item>) -> Result<R>) -> Result<R> {
        let list = project.parts.get_mut::<Self>()?.list_mut(doc)?;
        let result = change(&mut list.items)?;
        list.drop_gone();
        publish(project, doc)?;
        Ok(result)
    }

    /// Shows a list on its page.
    pub fn show(project: &mut Project, doc: DocId) -> Result<()> {
        let metadata = project.parts.get_mut::<Self>()?;
        let page = metadata.list(doc)?.page();
        if metadata.shown[page as usize].replace(doc) != Some(doc) {
            emit(project, page, ViewChange::Active);
        }
        Ok(())
    }

    pub fn select(project: &mut Project, doc: DocId, selection: &ListSelection) -> Result<()> {
        let list = project.parts.get_mut::<Self>()?.list_mut(doc)?;
        let there: HashSet<_> = list.items.iter().map(|item| item.id).collect();
        let ids = selection.ids.iter().copied().filter(|id| there.contains(id));
        let before = (list.selected.clone(), list.active);
        match selection.mode {
            SelectMode::Replace => list.selected = ids.collect(),
            SelectMode::Add => list.selected.extend(ids),
            SelectMode::Toggle => {
                for id in ids {
                    if !list.selected.remove(&id) {
                        list.selected.insert(id);
                    }
                }
            }
        }
        list.active = selection.active.filter(|id| there.contains(id));
        if (&list.selected, list.active) != (&before.0, before.1) {
            let page = list.page();
            emit(project, page, ViewChange::Selection);
        }
        Ok(())
    }

    /// Runs an edit that shows and selects nothing: the user may have clicked another row or list before it came here.
    pub fn in_place<R>(project: &mut Project, edit: impl FnOnce(&mut Project) -> Result<R>) -> Result<R> {
        project.parts.get_mut::<Self>()?.keeps_view = true;
        let result = edit(project);
        project.parts.get_mut::<Self>()?.keeps_view = false;
        result
    }

    /// Shows what an edit or an undo changed. An object is an entry, or a list for no entry of it in particular.
    pub fn reveal(project: &mut Project, page: Page, objects: &[u32]) {
        let Ok(metadata) = project.parts.get_mut::<Self>() else { return };
        if metadata.keeps_view {
            return;
        }
        let Some(first) = objects.first() else { return };
        let has = |list: &&mut EntryList| {
            list.page() == page && (list.doc.0 == *first || list.items.iter().any(|item| item.id == *first))
        };
        let Some(list) = metadata.lists.iter_mut().find(has) else { return };
        let doc = list.doc;
        if doc.0 != *first {
            list.select(objects, Some(*first));
        }
        // It is open
        let _ = Self::show(project, doc);
    }

    /// The entries that an edit of the selection is for: the selected ones that `is_shown` finds in the list, in its order.
    pub fn selection(&self, doc: DocId, is_shown: impl Fn(&Entry) -> bool) -> Result<Vec<u32>> {
        let list = self.list(doc)?;
        let selected = list.items.iter().filter(|item| list.is_selected(item.id) && is_shown(&item.entry));
        Ok(selected.map(|item| item.id).collect())
    }

    /// Notes what a save has written.
    pub fn set_written(&mut self, doc: DocId, place: Place, items: Arc<Vec<Item>>) {
        if let Ok(list) = self.list_mut(doc) {
            list.written[place as usize] = items;
        }
    }
}

fn items(project: &Project, entries: Vec<Arc<Entry>>) -> Result<Vec<Item>> {
    let count = u32::try_from(entries.len()).map_err(|error| AppError::internal(error.to_string()))?;
    Ok(project.ids(count).zip(entries).map(|(id, entry)| Item { id, entry }).collect())
}

/// Puts the entries of a list where the other editors look them up.
fn publish(project: &mut Project, doc: DocId) -> Result<()> {
    let list = project.parts.get::<Metadata>()?.list(doc)?;
    match &list.kind {
        ListKind::Aliases(alias_type) => {
            let aliases = list.items.iter().filter_map(|item| match &*item.entry {
                Entry::Alias(alias) => Some(alias.clone()),
                Entry::Option(_) => None,
            });
            let (alias_type, aliases) = (*alias_type, aliases.collect());
            let model = project.parts.get_mut::<ProjectModel>()?;
            model.aliases = model.aliases.with(alias_type, aliases);
        }
        ListKind::Enum { key, names } => {
            let options = list.items.iter().filter_map(|item| match &*item.entry {
                Entry::Option(option) => Some(option.clone()),
                Entry::Alias(_) => None,
            });
            let new = ParamEnum { key: key.clone(), names: names.clone(), options: options.collect() };
            // Without the params nobody has them
            if let Ok(assets) = project.parts.get_mut::<ParamAssets>() {
                assets.enums.insert(new.key.clone(), new);
            }
        }
    }
    Ok(())
}

pub fn emit(project: &Project, page: Page, change: ViewChange) {
    let event = ViewChanged { project: project.id, editor: EDITOR.to_owned(), view: page.view(), change };
    project.emit(Event::ViewChanged(event));
}
