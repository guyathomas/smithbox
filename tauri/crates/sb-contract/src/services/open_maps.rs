use std::sync::Arc;

use crate::Project;

/// The maps that are open in the Map Editor, with their unsaved edits. Everything else reads the saved file.
/// Implemented by map-session.
pub trait OpenMaps: Send + Sync {
    /// `None` when the map isn't open. `map` is the file's name, such as `m10_00_00_00`.
    fn read(&self, project: &Project, map: &str) -> Option<Arc<MapSnapshot>>;
}

/// A map as it would be saved now.
#[derive(Debug, Clone)]
pub struct MapSnapshot {
    pub map: String,
    /// The version of the map's document: read the bytes again only when it changes.
    pub version: u32,
    /// The decompressed MSB, for the same reader as the saved file.
    pub bytes: Vec<u8>,
}
