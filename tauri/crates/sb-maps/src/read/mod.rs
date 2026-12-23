//! The map files of a project, and what is particular to those of each game.

mod file;
mod list;

pub use file::{entries, MapFile};
pub use list::{find_map, map_alias, maps, read_map, read_vanilla_map, MapInfo};
