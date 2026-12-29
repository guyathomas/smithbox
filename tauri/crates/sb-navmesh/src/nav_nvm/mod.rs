//! Legacy triangle meshes. Each MSB navmesh part is one room, which can share an NVM with other rooms.
//! MCP room indices include neighbours. MCG graph nodes sit on gate triangles in one or more rooms.

pub mod boxes;
mod edit;
mod gates;
pub(crate) mod model;
pub mod overlay;
mod reader;
mod validate;
pub use validate::validate;

pub use edit::*;
pub use gates::*;
pub use model::*;
pub use reader::*;

use indexmap::IndexMap;
use sb_io::{Matrix4x4, Quaternion, Result, Vector3};
use sb_nav::nvm::Triangle;
use sb_nav::{Mcg, Mcp, Nvm};

use crate::nav_model::packed_map_id;
use crate::nav_rules::vertex::VertexEdit;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Des,
    Ds1,
    Ds1r,
}

impl Profile {
    pub fn of_game(game: &str) -> Option<Self> {
        match game {
            "DES" => Some(Self::Des),
            "DS1" => Some(Self::Ds1),
            "DS1R" => Some(Self::Ds1r),
            _ => None,
        }
    }
    pub fn big_endian(self) -> bool {
        self == Self::Des
    }
    pub fn loose_files(self) -> bool {
        self == Self::Des
    }
    pub fn compressed(self) -> bool {
        self == Self::Ds1r
    }
    fn extension(self) -> &'static str {
        if self.compressed() {
            ".dcx"
        } else {
            ""
        }
    }
    pub fn binder_path(self, map: &str) -> String {
        format!("/map/{map}/{map}.nvmbnd{}", self.extension())
    }
    pub fn mcp_path(self, map: &str) -> String {
        format!("/map/{map}/{map}.mcp")
    }
    pub fn mcg_path(self, map: &str) -> String {
        format!("/map/{map}/{map}.mcg")
    }
    pub fn msb_path(self, map: &str) -> String {
        let folder = if self.big_endian() { "mapstudio" } else { "MapStudio" };
        format!("/map/{folder}/{map}.msb{}", self.extension())
    }
    pub fn loose_path(self, map: &str, file: &str) -> String {
        format!("/map/{map}/{file}.nvm")
    }
    pub fn binder_folder(self, map: &str) -> String {
        let root = match self {
            Self::Des => r"N:\DemonsSoul\data\DVDROOT",
            Self::Ds1 => r"N:\FRPG\data\INTERROOT_win32",
            Self::Ds1r => r"N:\FRPG\data\INTERROOT_x64",
        };
        format!(r"{root}\map\{map}\")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub name: String,
    pub model: String,
    /// ID of the part in the editor, if the MSB was read from an open session.
    pub object: Option<u32>,
    pub world: Matrix4x4,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Room {
    pub part: Part,
    /// Key of the NVM in the map. A missing file is diagnosed separately from a missing part.
    pub file: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NvmMap {
    pub map_id: String,
    pub profile: Profile,
    pub map_uid: u32,
    pub rooms: Vec<Room>,
    pub files: IndexMap<String, Nvm>,
    pub mcp: Option<Mcp>,
    pub mcg: Option<Mcg>,
}

impl NvmMap {
    pub fn build(
        map_id: &str,
        profile: Profile,
        files: impl IntoIterator<Item = (String, Nvm)>,
        parts: Vec<Part>,
        mcp: Option<Mcp>,
        mcg: Option<Mcg>,
    ) -> Self {
        let mut bank: IndexMap<String, Nvm> = IndexMap::new();
        for (name, nvm) in files {
            if let Some((_, old)) = bank.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(&name)) {
                *old = nvm;
            } else {
                bank.insert(name, nvm);
            }
        }
        let rooms = parts
            .into_iter()
            .map(|part| {
                let file = file_for(&part.model, bank.keys().map(String::as_str)).map(str::to_owned);
                Room { part, file }
            })
            .collect();
        Self {
            map_id: map_id.to_owned(),
            profile,
            map_uid: packed_map_id(map_id).unwrap_or_default(),
            rooms,
            files: bank,
            mcp,
            mcg,
        }
    }

    pub fn nvm(&self, room: usize) -> Option<&Nvm> {
        self.files.get(self.rooms.get(room)?.file.as_ref()?)
    }

    pub fn room_of_mcp(&self, mcp_room: usize) -> Option<usize> {
        let room = self.mcp.as_ref()?.rooms.get(mcp_room)?;
        let i = room.local_index as usize;
        (room.map_id == self.map_uid && i < self.rooms.len()).then_some(i)
    }

    pub fn mcp_index(&self, room: usize) -> Option<usize> {
        self.mcp.as_ref()?.rooms.iter().position(|r| r.map_id == self.map_uid && r.local_index == room as i32)
    }

    pub fn vertex_edit(&self, room: usize) -> Option<VertexEdit> {
        let nvm = self.nvm(room)?;
        let corners = nvm.triangles.iter().map(|t| indices(t).map(|i| i as usize));
        VertexEdit::triangles(&nvm.vertices, corners, self.rooms[room].part.world).ok()
    }
}

pub fn file_for<'a>(model: &str, names: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    if model.is_empty() {
        return None;
    }
    let mut prefixed = None;
    for name in names {
        if name.eq_ignore_ascii_case(model) {
            return Some(name);
        }
        if prefixed.is_none()
            && name.len() == model.len() + 3
            && name.get(..model.len()).is_some_and(|s| s.eq_ignore_ascii_case(model))
            && matches!(name.as_bytes()[model.len()], b'A' | b'a')
        {
            prefixed = Some(name)
        }
    }
    prefixed
}

pub fn part_world(position: Vector3, degrees: Vector3, scale: Vector3) -> Matrix4x4 {
    let r = degrees * (std::f32::consts::PI / 180.);
    let q = Quaternion::from_axis_angle(Vector3::UNIT_Y, r.y)
        * Quaternion::from_axis_angle(Vector3::UNIT_Z, r.z)
        * Quaternion::from_axis_angle(Vector3::UNIT_X, r.x);
    Matrix4x4::from_scale(if scale == Vector3::ZERO { Vector3::ONE } else { scale })
        * Matrix4x4::from_quaternion(q)
        * Matrix4x4::from_translation(position)
}

pub fn indices(triangle: &Triangle) -> [i32; 3] {
    [triangle.vertex_index1, triangle.vertex_index2, triangle.vertex_index3]
}
pub fn neighbours(triangle: &Triangle) -> [i32; 3] {
    [triangle.edge_index1, triangle.edge_index2, triangle.edge_index3]
}
pub fn edges(triangle: &Triangle) -> [(i32, i32); 3] {
    let [a, b, c] = indices(triangle);
    [(a, b), (b, c), (a, c)]
}

pub fn corners(nvm: &Nvm, index: usize) -> Result<[Vector3; 3]> {
    let invalid = || sb_io::Error::invalid_data("Triangle or vertex outside NVM");
    let [a, b, c] = indices(nvm.triangles.get(index).ok_or_else(invalid)?)
        .map(|i| nvm.vertices.get(i as usize).copied().ok_or_else(invalid));
    Ok([a?, b?, c?])
}

pub fn centre(nvm: &Nvm, index: usize) -> Result<Vector3> {
    let [a, b, c] = corners(nvm, index)?;
    Ok((a + b + c) / 3.)
}
