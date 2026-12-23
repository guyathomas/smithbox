use std::sync::Arc;

use sb_contract::services::open_maps::MapSnapshot;
use sb_project::project_model::names::culture_key;
use sb_project::project_model::ProjectModel;

use super::entry::OpenEntry;
use crate::read::{maps, MapInfo};

/// Whether a map is open in the Map Editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenState {
    Closed,
    /// In the view that the search or edit is for, or in no view in particular.
    Here,
    /// Its entries belong to another view, so an edit leaves it alone and a search reads its file.
    Elsewhere,
}

/// The maps that are open in the Map Editor, for one of its views. The Map Editor implements it.
///
/// It is asked from the threads of a search.
pub trait EditorMaps: Send + Sync {
    /// The maps that are [`OpenState::Here`], in any order.
    fn open_maps(&self) -> Vec<MapInfo>;

    fn state(&self, map: &str) -> OpenState;

    /// Lends the parts, regions and events of a map that is [`OpenState::Here`], in the order of its lists. Gives false
    /// without a call if it isn't any more. The document can stay locked for the call: it is short, and takes no other
    /// lock of the editor.
    fn with_entries(&self, map: &str, read: &mut dyn FnMut(&[OpenEntry])) -> bool;
}

/// A map to search, and where its entries come from (`MsbQuerySource`).
#[derive(Debug, Clone)]
pub struct Source {
    pub map: Arc<MapInfo>,
    pub from: SourceData,
}

#[derive(Debug, Clone)]
pub enum SourceData {
    /// The file, of the project or else the game.
    Saved,
    /// The Map Editor's copy with its unsaved edits.
    Open,
    /// The same as bytes, for those that can only look: `sb_contract::OpenMaps`.
    Snapshot(Arc<MapSnapshot>),
}

impl Source {
    /// A map as the user sees it: the copy in the editor if it is open in the view, and else its file.
    pub fn new(map: MapInfo, editor: Option<&dyn EditorMaps>) -> Self {
        let is_open = editor.is_some_and(|editor| editor.state(&map.name) == OpenState::Here);
        Self { map: map.into(), from: if is_open { SourceData::Open } else { SourceData::Saved } }
    }

    pub fn snapshot(map: MapInfo, snapshot: Arc<MapSnapshot>) -> Self {
        Self { map: map.into(), from: SourceData::Snapshot(snapshot) }
    }
}

/// Every map of a project in the order of their names (`MsbQueryRunner.GetGlobalSources`).
pub fn all_sources(project: &ProjectModel, editor: Option<&dyn EditorMaps>) -> Vec<Source> {
    in_order(maps(project), editor)
}

/// The maps that are open in the view, in the order of their names (`MsbQueryRunner.GetLoadedSources`).
pub fn open_sources(editor: &dyn EditorMaps) -> Vec<Source> {
    in_order(editor.open_maps(), Some(editor))
}

fn in_order(mut maps: Vec<MapInfo>, editor: Option<&dyn EditorMaps>) -> Vec<Source> {
    maps.sort_by_cached_key(|map| culture_key(&map.name));
    maps.into_iter().map(|map| Source::new(map, editor)).collect()
}
