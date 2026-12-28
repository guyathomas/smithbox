use std::collections::BTreeMap;
use std::sync::Arc;

use sb_mapfiles::Edge;

/// The edges of the collisions of a Sekiro map, that the player hangs on, and where the grappling hook goes (`EdgeBank`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EdgeFiles {
    /// By [`edge_file_name`], in lower case.
    pub(super) files: BTreeMap<String, Arc<Edge>>,
}

/// What the file of a collision model is called, without extension: `m10_00_00_00_000500` for `h000500`. `None` for a
/// name that is too short to be one.
pub fn edge_file_name(map: &str, model: &str) -> Option<String> {
    let number = model.get(1..).filter(|number| !number.is_empty())?;
    Some(format!("{map}_{number}").to_ascii_lowercase())
}

impl EdgeFiles {
    pub fn find(&self, map: &str, model: &str) -> Option<&Arc<Edge>> {
        self.files.get(&edge_file_name(map, model)?)
    }

    /// Replaces the file of a collision, or with `None` removes it.
    pub fn set(&mut self, map: &str, model: &str, edge: Option<Arc<Edge>>) {
        let Some(name) = edge_file_name(map, model) else { return };
        match edge {
            Some(edge) => drop(self.files.insert(name, edge)),
            None => drop(self.files.remove(&name)),
        }
    }
}
