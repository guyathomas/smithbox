//! The map files of a project, and what is particular to those of each game.

mod entity_ids;
mod file;
mod list;
mod load;
mod models;
mod objects;

pub use entity_ids::{entity_id, entity_id_u32, set_entity_id, EntityIdField};
pub use file::{entries, MapFile};
pub use list::{find_map, map_alias, map_names, maps, read_options, MapInfo};
pub(crate) use load::write_reviewed_map;
pub use load::{open_map, read_map, read_vanilla_map, write_map, MapReader};
pub use objects::{MapEntries, MapEntry, MapObject};
