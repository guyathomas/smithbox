use crate::Project;

/// Display names of what is in a map. Implemented by map-entities.
pub trait EntityNames: Send + Sync {
    /// An NPC's name, or what a treasure holds. `map` is the file's name (`m10_00_00_00`), `entity` the name in the
    /// file. `None` when there is nothing better to show than that.
    fn name(&self, project: &Project, map: &str, entity: &str) -> Option<String>;
}
