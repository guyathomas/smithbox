//! The open maps for the rest of the program: as bytes for those that only read, and as entries for searches and mass
//! edits.

use std::sync::Arc;

use sb_contract::services::open_maps::MapSnapshot;
use sb_contract::services::OpenMaps;
use sb_contract::{Project, TaskContext};
use sb_edit::Edit;
use sb_maps::query_core::{Category, EditorMaps, OpenEntry, OpenState};
use sb_maps::read::MapInfo;

use super::snapshot::Contents;
use super::{EntityKind, MapSession, OpenMap};

/// [`OpenMaps`] of the Map Editor.
pub(super) struct Snapshots;

impl OpenMaps for Snapshots {
    fn read(&self, project: &Project, map: &str) -> Option<Arc<MapSnapshot>> {
        let session = project.parts.get::<MapSession>().ok()?;
        let map = session.find(map)?;
        let version = project.documents().version(map.id())?;
        // Kept locked while the bytes are made, so that whoever asks meanwhile gets the same
        let mut snapshots = session.snapshots.lock();
        let known = snapshots.get(&map.id());
        // An edit that broke off changes objects without a new version
        let known = known.filter(|(changes, known)| known.version == version && *changes == map.changes());
        if let Some((_, known)) = known {
            return Some(known.clone());
        }
        match Contents::new(map).to_readable_bytes() {
            Ok(bytes) => {
                let snapshot = Arc::new(MapSnapshot { map: map.name().to_owned(), version, bytes });
                snapshots.insert(map.id(), (map.changes(), snapshot.clone()));
                Some(snapshot)
            }
            Err(error) => {
                tracing::error!("{} can only be read as it is saved: {error}", map.name());
                None
            }
        }
    }
}

/// The open maps for a search or a mass edit in a view, or in no view in particular. A task uses [`TaskMaps`].
pub struct HeldMaps<'a> {
    session: &'a MapSession,
    view: Option<u32>,
}

/// Like [`HeldMaps`], for a task: takes the lock of the project for each question.
pub struct TaskMaps {
    cx: TaskContext,
    view: Option<u32>,
}

impl<'a> HeldMaps<'a> {
    pub fn new(session: &'a MapSession, view: Option<u32>) -> Self {
        Self { session, view }
    }

    fn is_here(&self, map: &OpenMap) -> bool {
        self.view.is_none_or(|view| view == map.view())
    }
}

impl TaskMaps {
    pub fn new(cx: &TaskContext, view: Option<u32>) -> Self {
        Self { cx: cx.clone(), view }
    }

    /// `None` when the editor or the project was closed.
    fn ask<R>(&self, ask: impl FnOnce(&HeldMaps) -> R) -> Option<R> {
        self.cx.read(|project| Ok(ask(&HeldMaps::new(project.parts.get::<MapSession>()?, self.view)))).ok()
    }
}

impl EditorMaps for HeldMaps<'_> {
    fn open_maps(&self) -> Vec<MapInfo> {
        self.session.maps().iter().filter(|map| self.is_here(map)).map(|map| map.info().clone()).collect()
    }

    fn state(&self, map: &str) -> OpenState {
        match self.session.find(map) {
            None => OpenState::Closed,
            Some(map) if self.is_here(map) => OpenState::Here,
            Some(_) => OpenState::Elsewhere,
        }
    }

    fn with_entries(&self, map: &str, read: &mut dyn FnMut(&[OpenEntry])) -> bool {
        let Some(map) = self.session.find(map).filter(|map| self.is_here(map)) else { return false };
        let lists = [
            (EntityKind::Part, Category::Part),
            (EntityKind::Region, Category::Region),
            (EntityKind::Event, Category::Event),
        ];
        let entries = lists.into_iter().flat_map(|(kind, category)| {
            map.of_kind(kind).filter_map(move |(id, entity)| Some(OpenEntry { category, id, object: entity.entry()? }))
        });
        read(&entries.collect::<Vec<_>>());
        true
    }
}

impl EditorMaps for TaskMaps {
    fn open_maps(&self) -> Vec<MapInfo> {
        self.ask(|maps| maps.open_maps()).unwrap_or_default()
    }

    fn state(&self, map: &str) -> OpenState {
        self.ask(|maps| maps.state(map)).unwrap_or(OpenState::Closed)
    }

    fn with_entries(&self, map: &str, read: &mut dyn FnMut(&[OpenEntry])) -> bool {
        self.ask(|maps| maps.with_entries(map, read)).unwrap_or(false)
    }
}
