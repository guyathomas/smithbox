//! The navigation data of Demon's Souls and Dark Souls: a map's NVM files, the parts of its MSB that place them, the MCP with
//! a box for each part (a room), and the MCG, a graph of nodes on the gates between rooms.
//!
//! - Room r of the MCP's rooms of this map is the r-th navmesh part of the MSB. Its box is that of the placed NVM, with 1 m
//!   more below and above.
//! - An MCG edge leads through a room, and names the gate triangles of the room at both of its ends.
//! - Dark Souls names a file after its model and the area (n0000B0 has n0000B0A10.nvm), Demon's Souls after the model.
//!
//! An edit changes an [`NvmMap`]. For undo keep a copy: the NVM files in it are shared until they change.

pub mod boxes;
pub mod edit;
pub mod faces;
pub mod geometry;
pub mod models;
pub mod overlay;
pub mod validator;

use std::sync::Arc;

use sb_containers::binder::Bnd3;
use sb_containers::{read_file_with, ReadOptions};
use sb_io::{Matrix4x4, Quaternion, Result, Vector3};
use sb_nav::{Mcg, Mcp, Nvm};

pub use crate::nav_model::packed_map_id;
use crate::nav_model::reader::file_stem;

/// What differs between the games.
#[derive(Debug, PartialEq, Eq)]
pub struct NvmGameProfile {
    pub game: &'static str,
    pub big_endian: bool,
    /// The MSB and the binder are in DCX files
    pub is_compressed: bool,
    /// The NVM files are also beside the binder
    pub has_loose_files: bool,
    msb_folder: &'static str,
    binder_folder: &'static str,
}

pub static DES: NvmGameProfile = NvmGameProfile {
    game: "DES",
    big_endian: true,
    is_compressed: false,
    has_loose_files: true,
    msb_folder: "mapstudio",
    binder_folder: r"N:\DemonsSoul\data\DVDROOT\map\",
};
pub static DS1: NvmGameProfile = NvmGameProfile {
    game: "DS1",
    big_endian: false,
    is_compressed: false,
    has_loose_files: false,
    msb_folder: "MapStudio",
    binder_folder: r"N:\FRPG\data\INTERROOT_win32\map\",
};
pub static DS1R: NvmGameProfile = NvmGameProfile {
    game: "DS1R",
    big_endian: false,
    is_compressed: true,
    has_loose_files: false,
    msb_folder: "MapStudio",
    binder_folder: r"N:\FRPG\data\INTERROOT_x64\map\",
};

impl NvmGameProfile {
    /// `None` for games with other navmeshes.
    pub fn of_game(game: &str) -> Option<&'static Self> {
        [&DES, &DS1, &DS1R].into_iter().find(|profile| profile.game == game)
    }

    fn extension(&self) -> &str {
        if self.is_compressed {
            ".dcx"
        } else {
            ""
        }
    }

    pub fn binder_path(&self, map_id: &str) -> String {
        format!("/map/{map_id}/{map_id}.nvmbnd{}", self.extension())
    }

    pub fn msb_path(&self, map_id: &str) -> String {
        format!("/map/{}/{map_id}.msb{}", self.msb_folder, self.extension())
    }

    pub fn mcp_path(&self, map_id: &str) -> String {
        format!("/map/{map_id}/{map_id}.mcp")
    }

    pub fn mcg_path(&self, map_id: &str) -> String {
        format!("/map/{map_id}/{map_id}.mcg")
    }

    /// The path of an NVM file beside the binder.
    pub fn loose_path(&self, map_id: &str, file_name: &str) -> String {
        format!("/map/{map_id}/{file_name}.nvm")
    }

    /// The folder that the names in a map's binder begin with.
    pub fn binder_folder(&self, map_id: &str) -> String {
        format!(r"{}{map_id}\", self.binder_folder)
    }
}

/// A navmesh part of an MSB.
#[derive(Debug, Clone, PartialEq)]
pub struct NvmPart {
    pub name: String,
    pub model: String,
    pub position: Vector3,
    /// In degrees
    pub rotation: Vector3,
    pub scale: Vector3,
}

/// Where a part is: turned around Y, then Z, then X. A scale of 0 counts as 1.
pub fn part_world(position: Vector3, rotation: Vector3, scale: Vector3) -> Matrix4x4 {
    let r = rotation * (std::f32::consts::PI / 180.0);
    let turn = Quaternion::from_axis_angle(Vector3::UNIT_Y, r.y)
        * Quaternion::from_axis_angle(Vector3::UNIT_Z, r.z)
        * Quaternion::from_axis_angle(Vector3::UNIT_X, r.x);
    let scale = if scale == Vector3::ZERO { Vector3::ONE } else { scale };
    Matrix4x4::from_scale(scale) * Matrix4x4::from_quaternion(turn) * Matrix4x4::from_translation(position)
}

/// A navmesh part of the map, with its file.
#[derive(Debug, Clone, PartialEq)]
pub struct NvmRoom {
    pub part_name: String,
    pub model_name: String,
    /// The position of its file in [`NvmMap::files`]
    pub file: Option<usize>,
    pub world: Matrix4x4,
}

/// An NVM file of the binder.
#[derive(Debug, Clone, PartialEq)]
pub struct NvmFile {
    /// Without folder and extension
    pub name: String,
    pub nvm: Arc<Nvm>,
}

/// The navigation data of one map.
#[derive(Debug, Clone)]
pub struct NvmMap {
    pub map_id: String,
    pub profile: &'static NvmGameProfile,
    /// The map's number in the MCP and MCG
    pub map_uid: u32,
    /// In the order of the MSB's navmesh parts
    pub rooms: Vec<NvmRoom>,
    pub files: Vec<NvmFile>,
    pub mcp: Option<Mcp>,
    pub mcg: Option<Mcg>,
}

impl NvmMap {
    pub fn new(
        map_id: &str,
        profile: &'static NvmGameProfile,
        files: Vec<(String, Nvm)>,
        parts: &[NvmPart],
        mcp: Option<Mcp>,
        mcg: Option<Mcg>,
    ) -> Self {
        let mut map = Self {
            map_id: map_id.to_owned(),
            profile,
            map_uid: packed_map_id(map_id).unwrap_or(0),
            rooms: Vec::new(),
            files: Vec::new(),
            mcp,
            mcg,
        };
        for (name, nvm) in files {
            let nvm = Arc::new(nvm);
            match map.file_named(&name) {
                Some(file) => map.files[file].nvm = nvm,
                None => map.files.push(NvmFile { name, nvm }),
            }
        }
        map.rooms = parts.iter().map(|part| map.room(part)).collect();
        map
    }

    /// The room that a part of the MSB is.
    pub fn room(&self, part: &NvmPart) -> NvmRoom {
        NvmRoom {
            part_name: part.name.clone(),
            model_name: part.model.clone(),
            file: self.file_of_model(&part.model),
            world: part_world(part.position, part.rotation, part.scale),
        }
    }

    pub fn file_named(&self, name: &str) -> Option<usize> {
        self.files.iter().position(|file| file.name.eq_ignore_ascii_case(name))
    }

    /// The file that a model loads: that with its name, or its name and an area (A10).
    pub fn file_of_model(&self, model: &str) -> Option<usize> {
        let has_area = |file: &NvmFile| {
            file.name.len() == model.len() + 3
                && file.name.is_char_boundary(model.len())
                && file.name[..model.len()].eq_ignore_ascii_case(model)
                && matches!(file.name.as_bytes()[model.len()], b'A' | b'a')
        };
        if model.is_empty() {
            return None;
        }
        self.file_named(model).or_else(|| self.files.iter().position(has_area))
    }

    /// The navmesh of a room. `None` if its file is missing.
    pub fn nvm(&self, room: usize) -> Option<&Nvm> {
        Some(&self.files[self.rooms.get(room)?.file?].nvm)
    }

    /// The rooms with a navmesh.
    pub(crate) fn meshes(&self) -> impl Iterator<Item = (usize, &NvmRoom, &Nvm)> {
        self.rooms.iter().enumerate().filter_map(|(i, room)| Some((i, room, self.nvm(i)?)))
    }

    /// The room of the map that a room of the MCP is. `None` for rooms of other maps.
    pub fn room_of_mcp(&self, mcp_room: i32) -> Option<usize> {
        let room = self.mcp.as_ref()?.rooms.get(usize::try_from(mcp_room).ok()?)?;
        let local = usize::try_from(room.local_index).ok()?;
        (room.map_id == self.map_uid && local < self.rooms.len()).then_some(local)
    }

    /// The room of the MCP that a room of the map is.
    pub fn mcp_room_of(&self, room: usize) -> Option<usize> {
        let is_room = |mcp: &sb_nav::mcp::Room| mcp.map_id == self.map_uid && mcp.local_index == room as i32;
        self.mcp.as_ref()?.rooms.iter().position(is_room)
    }
}

/// The NVM files of a binder, with their names.
pub fn read_binder(data: &[u8], options: &ReadOptions) -> Result<Vec<(String, Nvm)>> {
    let mut files = Vec::new();
    for file in read_file_with::<Bnd3>(data, options)?.0.files {
        let name = file.name.as_deref().unwrap_or_default();
        if name.to_ascii_lowercase().ends_with(".nvm") {
            files.push((file_stem(name).to_owned(), read_file_with::<Nvm>(&file.bytes, options)?.0));
        }
    }
    Ok(files)
}

/// Reads a map's binder, MCP and MCG. `parts` are the navmesh parts of its MSB, and `read` gives a file of the game by its
/// path, or `None` if it has none. The result is `None` if the map has no binder.
pub fn read(
    map_id: &str,
    profile: &'static NvmGameProfile,
    options: &ReadOptions,
    parts: &[NvmPart],
    read: &dyn Fn(&str) -> Result<Option<Vec<u8>>>,
) -> Result<Option<NvmMap>> {
    let path = profile.binder_path(map_id);
    let mut binder = read(&path)?;
    if let (None, Some(path)) = (&binder, path.strip_suffix(".dcx")) {
        binder = read(path)?;
    }
    let Some(binder) = binder else { return Ok(None) };
    let mcp = read(&profile.mcp_path(map_id))?.map(|data| read_file_with::<Mcp>(&data, options)).transpose()?;
    let mcg = read(&profile.mcg_path(map_id))?.map(|data| read_file_with::<Mcg>(&data, options)).transpose()?;
    let files = read_binder(&binder, options)?;
    Ok(Some(NvmMap::new(map_id, profile, files, parts, mcp.map(|(mcp, _)| mcp), mcg.map(|(mcg, _)| mcg))))
}
