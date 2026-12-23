//! The designs of an open project, and the action that changes them.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Part, Project, Result};
use sb_settings::Localization;

use super::design::{Design, DesignError, AC_NAME, DATA_NAME, ROOM};

/// All designs of the binder. There once the tool has loaded them, as long as the params are.
#[derive(Debug)]
pub struct Designs {
    pub doc: DocId,
    pub(super) entries: Entries,
}

/// By their IDs.
pub(super) type Entries = BTreeMap<i32, Entry>;

impl Part for Designs {}

#[derive(Debug)]
pub(super) struct Entry {
    /// The name in the binder, without the folder.
    name: String,
    versions: Result<Versions, DesignError>,
}

/// A design in the file and as it is now. They are the same object while there is nothing to save.
#[derive(Debug, Default)]
struct Versions {
    saved: Option<Arc<Stored>>,
    current: Option<Arc<Stored>>,
}

/// One state of a design.
#[derive(Debug)]
pub struct Stored {
    pub design: Design,
    /// The entry, when it was read from the binder.
    read: Option<Vec<u8>>,
}

impl Stored {
    pub fn bytes(&self) -> Result<Cow<'_, [u8]>> {
        Ok(match &self.read {
            Some(bytes) => bytes.into(),
            None => self.design.to_bytes()?.into(),
        })
    }
}

/// What a save has to do for one design.
pub(super) struct Change {
    pub id: i32,
    /// Of its entry, without the folder.
    pub name: String,
    /// `None` to take it out of the binder.
    pub new: Option<Arc<Stored>>,
    /// Whether the binder doesn't have it yet.
    pub is_added: bool,
}

/// Of entries with the same ID the first one counts.
pub(super) fn read_all(files: impl Iterator<Item = (i32, String, Vec<u8>)>) -> Entries {
    let mut entries = BTreeMap::new();
    let mut room = ROOM;
    for (id, name, bytes) in files {
        entries.entry(id).or_insert_with(|| {
            let versions = Design::read(&bytes, &mut room).map(|design| {
                let stored = Arc::new(Stored { design, read: Some(bytes) });
                Versions { saved: Some(stored.clone()), current: Some(stored) }
            });
            Entry { name, versions }
        });
    }
    entries
}

impl Designs {
    pub fn has(&self, id: i32) -> bool {
        self.entries.get(&id).is_some_and(Entry::is_there)
    }

    pub fn ids(&self) -> impl Iterator<Item = i32> + '_ {
        self.entries.iter().filter(|(_, entry)| entry.is_there()).map(|(id, _)| *id)
    }

    /// The name of the entry, without its folder: `09990004.design`.
    pub fn name(&self, id: i32) -> &str {
        self.entries.get(&id).map_or("", |entry| &entry.name)
    }

    /// `NotFound` when there is none with this ID, `Refused` when it can't be read.
    pub fn get(&self, id: i32, words: &Localization) -> Result<&Arc<Stored>> {
        let missing = || AppError::not_found(words.format("PARAM_AcAssembly_No_Design", &[&id]));
        let entry = self.entries.get(&id).ok_or_else(missing)?;
        match &entry.versions {
            Ok(versions) => versions.current.as_ref().ok_or_else(missing),
            Err(error) => {
                let reason = error.text(words);
                Err(AppError::refused(words.format("PARAM_AcAssembly_Error_Read_Design", &[&entry.name, &reason])))
            }
        }
    }

    /// The design that a new one is a copy of: the wanted one, or else the first. `None` when there is no design at all.
    pub fn template(&self, wanted: i32) -> Option<i32> {
        Some(wanted).filter(|id| self.has(*id)).or_else(|| self.ids().next())
    }

    /// The ID if no design has it, or the next free one.
    pub fn free_id(&self, id: i32) -> i32 {
        let first = id.max(1);
        (first..i32::MAX).find(|id| !self.has(*id)).unwrap_or(i32::MAX)
    }

    /// The names in a design, as far as it has some: `LOADER 4 / Rookie`.
    pub fn names(&self, id: i32) -> String {
        let versions = self.entries.get(&id).and_then(|entry| entry.versions.as_ref().ok());
        let Some(stored) = versions.and_then(|versions| versions.current.as_ref()) else { return String::new() };
        let names = [AC_NAME, DATA_NAME].into_iter().filter_map(|name| stored.design.text(name));
        names.filter(|name| !name.is_empty()).collect::<Vec<_>>().join(" / ")
    }

    /// How a design is listed: `1200: LOADER 4 / Rookie`.
    pub fn label(&self, id: i32) -> String {
        label(id, &self.names(id))
    }

    /// What the binder doesn't have yet.
    pub(super) fn changes(&self) -> Vec<Change> {
        let change = |(id, entry): (&i32, &Entry)| {
            let versions = entry.versions.as_ref().ok()?;
            let change = Change {
                id: *id,
                name: entry.name.clone(),
                new: versions.current.clone(),
                is_added: versions.saved.is_none(),
            };
            (!is_same(&versions.saved, &versions.current)).then_some(change)
        };
        self.entries.iter().filter_map(change).collect()
    }

    /// Notes what a save wrote. There can be newer versions by now.
    pub(super) fn end_save(&mut self, written: Vec<(i32, Option<Arc<Stored>>)>) {
        for (id, stored) in written {
            // One that was new and undone during the save
            let entry = self.entries.entry(id).or_insert_with(|| Entry::new(id));
            if let Ok(versions) = &mut entry.versions {
                versions.saved = stored;
            }
        }
        self.drop_empty();
    }

    fn swap(&mut self, id: i32, stored: &mut Option<Arc<Stored>>) -> Result<()> {
        let entry = self.entries.entry(id).or_insert_with(|| Entry::new(id));
        let versions = entry.versions.as_mut();
        let versions = versions.map_err(|_| AppError::internal("A design that can't be read can't be changed"))?;
        std::mem::swap(&mut versions.current, stored);
        self.drop_empty();
        Ok(())
    }

    fn drop_empty(&mut self) {
        let is_empty = |versions: &Versions| versions.saved.is_none() && versions.current.is_none();
        self.entries.retain(|_, entry| !entry.versions.as_ref().is_ok_and(is_empty));
    }
}

pub(super) fn label(id: i32, name: &str) -> String {
    if name.is_empty() {
        id.to_string()
    } else {
        format!("{id}: {name}")
    }
}

fn is_same(a: &Option<Arc<Stored>>, b: &Option<Arc<Stored>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => a.is_none() && b.is_none(),
    }
}

impl Entry {
    fn new(id: i32) -> Self {
        Self { name: format!("{id}.design"), versions: Ok(Versions::default()) }
    }

    fn is_there(&self) -> bool {
        self.versions.as_ref().map_or(true, |versions| versions.current.is_some())
    }
}

/// Changes, adds or removes a design (`AcDesignEditAction`). It holds the state that isn't there now.
pub(super) struct SetDesign {
    id: i32,
    other: Option<Arc<Stored>>,
    description: Description,
}

impl SetDesign {
    pub fn new(id: i32, design: Design, description: Description) -> Self {
        Self { id, other: Some(Arc::new(Stored { design, read: None })), description }
    }

    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let designs = project.parts.get_mut::<Designs>()?;
        designs.swap(self.id, &mut self.other)?;
        Ok(Changes { docs: vec![designs.doc], ids: ChangedIds::All, reveal: None })
    }
}

impl Action for SetDesign {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
