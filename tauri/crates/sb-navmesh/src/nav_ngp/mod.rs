//! The navigation data of Dark Souls II: the one NGP file of a map, with a mesh for each navmesh part of its MSB, in the same
//! order. Two meshes meet at gates: runs of open edges at the same place.
//!
//! Faces are wound to look down (the normal's Y is below 0). An edit changes an [`Ngp`]. For undo keep a copy.

pub mod flags;
pub mod geometry;
pub mod models;
pub mod overlay;
pub mod rebuild;
pub mod strips;
pub mod validator;
mod work_mesh;

use sb_containers::{read_file_with, ReadOptions};
use sb_io::{Matrix4x4, Result, Vector3};
use sb_nav::ngp::{Mesh, NgpVersion};
use sb_nav::Ngp;

/// What differs between the games.
#[derive(Debug, PartialEq, Eq)]
pub struct NgpGameProfile {
    pub game: &'static str,
    pub version: NgpVersion,
}

pub static DS2: NgpGameProfile = NgpGameProfile { game: "DS2", version: NgpVersion::Vanilla };
pub static DS2S: NgpGameProfile = NgpGameProfile { game: "DS2S", version: NgpVersion::Scholar };

impl NgpGameProfile {
    /// `None` for games with other navmeshes.
    pub fn of_game(game: &str) -> Option<&'static Self> {
        [&DS2, &DS2S].into_iter().find(|profile| profile.game == game)
    }

    pub fn ngp_path(&self, map_id: &str) -> String {
        format!("/map/{map_id}/{map_id}.ngp")
    }

    pub fn msb_path(&self, map_id: &str) -> String {
        format!("/map/{map_id}/{map_id}.msb")
    }
}

/// A navmesh part of an MSB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NgpPart {
    pub name: String,
    pub model: String,
}

/// The navigation data of one map.
#[derive(Debug, Clone)]
pub struct NgpMap {
    pub map_id: String,
    pub profile: &'static NgpGameProfile,
    pub ngp: Ngp,
    /// The part at a position is that of the mesh there
    pub parts: Vec<NgpPart>,
    /// Where the map is in the world: at the first map offset of its MSB
    pub world: Matrix4x4,
}

impl NgpMap {
    /// What a mesh is called: as its part, or by its number if it has none.
    pub fn label(&self, mesh: usize) -> String {
        self.parts.get(mesh).map_or_else(|| format!("#{mesh}"), |part| part.name.clone())
    }

    pub fn place(&self, point: Vector3) -> Vector3 {
        point.transform(&self.world)
    }

    /// The meshes that `is_shown` allows.
    pub(crate) fn shown<'a>(&'a self, is_shown: &'a dyn Fn(usize) -> bool) -> impl Iterator<Item = (usize, &'a Mesh)> {
        self.ngp.meshes.iter().enumerate().filter(|&(m, _)| is_shown(m))
    }
}

/// Reads a map's NGP. `parts` and `offset` are the navmesh parts and the first map offset of its MSB, and `read` gives a file
/// of the game by its path, or `None` if it has none.
pub fn read(
    map_id: &str,
    profile: &'static NgpGameProfile,
    options: &ReadOptions,
    parts: Vec<NgpPart>,
    offset: Vector3,
    read: &dyn Fn(&str) -> Result<Option<Vec<u8>>>,
) -> Result<Option<NgpMap>> {
    let Some(data) = read(&profile.ngp_path(map_id))? else { return Ok(None) };
    let ngp = read_file_with::<Ngp>(&data, options)?.0;
    let world = Matrix4x4::from_translation(offset);
    Ok(Some(NgpMap { map_id: map_id.to_owned(), profile, ngp, parts, world }))
}
