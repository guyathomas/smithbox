//! The model format used since Dark Souls. Extension: .flv, .flver

mod edge;
mod face_set;
mod gx_list;
mod material;
mod mesh;
mod skeleton_set;
mod vertex_buffer;

pub use edge::EdgeGeomSpuConfigInfo;
pub use face_set::FaceSet;
pub use gx_list::{GxItem, GxList};
pub use material::{Material, Texture, TilingType};
pub use mesh::{BoundingBoxes, Mesh};
pub use skeleton_set::{SkeletonBone, SkeletonSet};
pub use vertex_buffer::VertexBuffer;

use super::{BufferLayout, Dummy, Flver, FlverMaterial, FlverMesh, LayoutMember, Node};
use crate::util::{assert_zeros, count, fill_position, len32, pos32, to_i32};
use sb_io::{Error, Reader, Result, SoulsFile, Vector3, Writer};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A model format used since Dark Souls 1.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Flver2 {
    pub header: Header,
    pub dummies: Vec<Dummy>,
    /// Usually one per mesh.
    pub materials: Vec<Material>,
    /// Lists of GX elements referenced by materials in DS2 and beyond.
    pub gx_lists: Vec<GxList>,
    pub nodes: Vec<Node>,
    pub meshes: Vec<Mesh>,
    /// How the vertices of each buffer are stored.
    pub buffer_layouts: Vec<BufferLayout>,
    /// Required from version 0x2001A.
    pub skeletons: Option<SkeletonSet>,
}

/// General metadata about a FLVER.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Header {
    pub big_endian: bool,
    /// Version of the format, which decides the features present.
    pub version: i32,
    pub bounding_box_min: Vector3,
    pub bounding_box_max: Vector3,
    /// Whether strings are UTF-16 or Shift JIS.
    pub unicode: bool,
    pub unk4a: bool,
    pub unk4b: bool,
    /// Possibly the primitive restart constant.
    pub unk4c: i32,
    pub unk5c: u8,
    pub unk5d: u8,
    pub unk68: i32,
    /// [`LayoutMember::NOT_STORED`] in Speedtree models.
    pub special_modifier: i16,
    pub unk74: i32,
}

impl Default for Header {
    fn default() -> Self {
        Self {
            big_endian: false,
            version: 0x20014,
            bounding_box_min: Vector3::default(),
            bounding_box_max: Vector3::default(),
            unicode: true,
            unk4a: false,
            unk4b: false,
            unk4c: 0,
            unk5c: 0,
            unk5d: 0,
            unk68: 0,
            special_modifier: 0,
            unk74: 0,
        }
    }
}

// Gundam Unicorn: 0x20005, 0x2000E
// DS1: 2000B (PS3 o0700/1), 2000C, 2000D
// ACVD: 2000F
// DS2 NT: 2000F, 20010
// DS2: 20010, 20009 (armor 9320)
// SFS: 20010
// BB:  20013, 20014
// DS3: 20013, 20014
// SDT: 2001A, 20016 (test chr)
// AC6: 20017, 2001B
// Nightreign: 20021
// Duskbloods: 20022
const VERSIONS: [i32; 17] = [
    0x20005, 0x20007, 0x20009, 0x2000B, 0x2000C, 0x2000D, 0x2000E, 0x2000F, 0x20010, 0x20013, 0x20014, 0x20016,
    0x20017, 0x2001A, 0x2001B, 0x20021, 0x20022,
];

impl SoulsFile for Flver2 {
    fn matches(br: &mut Reader) -> Result<bool> {
        if br.length() < 0xC {
            return Ok(false);
        }
        let magic = br.get_ascii_len(0, 6)?;
        br.big_endian = br.get_ascii_len(6, 2)? == "B\0";
        Ok(magic == "FLVER\0" && br.get_i32(8)? >= 0x20000)
    }

    fn read_from(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_ascii(&["FLVER\0"])?;
        let mut header = Header { big_endian: br.assert_ascii(&["L\0", "B\0"])? == "B\0", ..Header::default() };
        br.big_endian = header.big_endian;
        header.version = br.assert_i32(&VERSIONS)?;

        let data_offset = br.read_i32()?;
        br.read_i32()?; // Data length
        let dummy_count = count(br.read_i32()?)?;
        let material_count = count(br.read_i32()?)?;
        let bone_count = count(br.read_i32()?)?;
        let mesh_count = count(br.read_i32()?)?;
        let vertex_buffer_count = count(br.read_i32()?)?;

        header.bounding_box_min = br.read_vector3()?;
        header.bounding_box_max = br.read_vector3()?;

        br.read_i32()?; // Face count not including motion blur meshes or degenerate faces
        br.read_i32()?; // Total face count

        let vertex_indices_size = br.assert_u8(&[0, 8, 16, 32])?;
        header.unicode = br.read_bool()?;
        header.unk4a = br.read_bool()?;
        header.unk4b = br.read_bool()?;
        header.unk4c = br.read_i32()?;

        let face_set_count = count(br.read_i32()?)?;
        let buffer_layout_count = count(br.read_i32()?)?;
        let texture_count = count(br.read_i32()?)?;

        header.unk5c = br.read_u8()?;
        header.unk5d = br.read_u8()?;
        br.assert_u8(&[0])?;
        br.assert_u8(&[0])?;

        // SoulsFormats drops this value of the Duskbloods version and writes 0
        if header.version == 0x20022 {
            br.read_i32()?;
        } else {
            br.assert_i32(&[0])?;
        }
        br.assert_i32(&[0])?;

        if header.version >= 0x20014 {
            header.unk68 = br.assert_i16(&[0, 1, 2, 3, 4, 5])?.into();
            header.special_modifier = br.assert_i16(&[0, LayoutMember::NOT_STORED])?;
        } else {
            header.unk68 = br.assert_i32(&[0, 1, 2, 3, 4, 5])?;
        }

        assert_zeros(br, 2)?;
        header.unk74 = br.assert_i32(&[0, 0x10])?;
        assert_zeros(br, 2)?;

        let is_speedtree = header.special_modifier == LayoutMember::NOT_STORED;
        let dummies = (0..dummy_count).map(|_| Dummy::read(br, header.version)).collect::<Result<_>>()?;

        let mut gx_lists = Vec::new();
        let mut gx_list_indices = HashMap::new();
        let mut materials = (0..material_count)
            .map(|_| Material::read(br, &header, &mut gx_lists, &mut gx_list_indices))
            .collect::<Result<Vec<_>>>()?;
        let nodes = (0..bone_count).map(|_| Node::read(br, header.unicode)).collect::<Result<_>>()?;
        let mut meshes = (0..mesh_count).map(|_| Mesh::read(br, &header)).collect::<Result<Vec<_>>>()?;
        let face_sets = (0..face_set_count)
            .map(|_| FaceSet::read(br, &header, vertex_indices_size.into(), data_offset))
            .collect::<Result<Vec<_>>>()?;
        let vertex_buffers =
            (0..vertex_buffer_count).map(|_| vertex_buffer::RawBuffer::read(br)).collect::<Result<Vec<_>>>()?;
        let mut buffer_layouts = (0..buffer_layout_count)
            .map(|_| vertex_buffer::read_layout(br, is_speedtree))
            .collect::<Result<Vec<_>>>()?;
        let mut textures =
            (0..texture_count).map(|_| Texture::read(br, &header).map(Some)).collect::<Result<Vec<_>>>()?;
        let skeletons = if header.version >= 0x2001A { Some(SkeletonSet::read(br)?) } else { None };

        for (material, range) in &mut materials {
            material.take_textures(range, &mut textures)?;
        }
        if textures.iter().any(Option::is_some) {
            return Err(Error::unsupported("Orphaned textures found."));
        }

        // Meshes may share face sets and vertex buffers
        for (mesh, indices) in &mut meshes {
            mesh.read_geometry(br, indices, &face_sets, &vertex_buffers, &mut buffer_layouts, data_offset, &header)?;
        }

        Ok(Self {
            header,
            dummies,
            materials: materials.into_iter().map(|(material, _)| material).collect(),
            gx_lists,
            nodes,
            meshes: meshes.into_iter().map(|(mesh, _)| mesh).collect(),
            buffer_layouts,
            skeletons,
        })
    }

    fn write_to(&self, bw: &mut Writer) -> Result<()> {
        let header = &self.header;
        bw.big_endian = header.big_endian;
        bw.write_ascii("FLVER\0", false);
        bw.write_ascii(if header.big_endian { "B\0" } else { "L\0" }, false);
        bw.write_i32(header.version);

        bw.reserve_i32("DataOffset")?;
        bw.reserve_i32("DataSize")?;
        bw.write_i32(len32(&self.dummies)?);
        bw.write_i32(len32(&self.materials)?);
        bw.write_i32(len32(&self.nodes)?);
        bw.write_i32(len32(&self.meshes)?);
        bw.write_i32(self.meshes.iter().map(|m| m.vertex_buffers.len() as i32).sum());
        bw.write_vector3(header.bounding_box_min);
        bw.write_vector3(header.bounding_box_max);

        let (mut true_face_count, mut total_face_count) = (0, 0);
        for mesh in &self.meshes {
            for face_set in &mesh.face_sets {
                let (true_faces, total_faces) = face_set.count_faces(mesh.allows_primitive_restarts());
                true_face_count += true_faces;
                total_face_count += total_faces;
            }
        }
        bw.write_i32(to_i32(true_face_count)?);
        bw.write_i32(to_i32(total_face_count)?);

        // From 0x20013 each face set has its own size, and the header's is 0
        let vertex_indices_size = if header.version < 0x20013 {
            let sizes = self.meshes.iter().flat_map(|m| &m.face_sets).map(FaceSet::vertex_index_size);
            Some(sizes.max().unwrap_or(16))
        } else {
            None
        };
        let index_size = |face_set: &FaceSet| vertex_indices_size.unwrap_or_else(|| face_set.vertex_index_size());

        bw.write_u8(vertex_indices_size.unwrap_or(0));
        bw.write_bool(header.unicode);
        bw.write_bool(header.unk4a);
        bw.write_bool(header.unk4b);
        bw.write_i32(header.unk4c);
        bw.write_i32(self.meshes.iter().map(|m| m.face_sets.len() as i32).sum());
        bw.write_i32(len32(&self.buffer_layouts)?);
        bw.write_i32(self.materials.iter().map(|m| m.textures.len() as i32).sum());
        bw.write_u8(header.unk5c);
        bw.write_u8(header.unk5d);
        bw.write_u8(0);
        bw.write_u8(0);
        bw.write_i32s(&[0, 0]);

        let is_speedtree = self.is_speedtree();
        if is_speedtree {
            bw.write_i16(header.unk68 as i16);
            bw.write_i16(header.special_modifier);
        } else {
            // Also from 0x20014, where the read takes two Int16s, so SoulsFormats can't save such a big-endian model
            // with a value here. None are known
            bw.write_i32(header.unk68);
        }
        bw.write_i32s(&[0, 0, header.unk74, 0, 0]);

        for dummy in &self.dummies {
            dummy.write(bw, header.version);
        }
        for (i, material) in self.materials.iter().enumerate() {
            material.write(bw, i)?;
        }
        for (i, node) in self.nodes.iter().enumerate() {
            node.write(bw, i)?;
        }
        for (i, mesh) in self.meshes.iter().enumerate() {
            mesh.write(bw, i)?;
        }

        let face_sets = || self.meshes.iter().flat_map(|m| &m.face_sets).enumerate();
        for (i, face_set) in face_sets() {
            face_set.write(bw, header.version, index_size(face_set), i)?;
        }

        let mut vertex_buffer_index = 0;
        for mesh in &self.meshes {
            for (i, buffer) in mesh.vertex_buffers.iter().enumerate() {
                buffer.write(
                    bw,
                    header.version,
                    vertex_buffer_index,
                    i as i32,
                    &self.buffer_layouts,
                    mesh.vertices.len(),
                )?;
                vertex_buffer_index += 1;
            }
        }

        for (i, layout) in self.buffer_layouts.iter().enumerate() {
            bw.write_i32(len32(&layout.0)?);
            bw.write_i32s(&[0, 0]);
            bw.reserve_i32(format!("VertexStructLayout{i}"))?;
        }

        let mut texture_index = 0;
        for (i, material) in self.materials.iter().enumerate() {
            bw.fill_i32(format!("TextureIndex{i}"), texture_index as i32)?;
            for texture in &material.textures {
                texture.write(bw, texture_index)?;
                texture_index += 1;
            }
        }

        if header.version >= 0x2001A {
            let skeletons = self.skeletons.as_ref();
            skeletons
                .ok_or_else(|| Error::invalid_operation("This version of FLVER needs a skeleton set"))?
                .write(bw)?;
        }

        bw.pad(0x10)?;
        for (i, layout) in self.buffer_layouts.iter().enumerate() {
            fill_position(bw, format!("VertexStructLayout{i}"))?;
            layout.write_members(bw, is_speedtree);
        }

        bw.pad(0x10)?;
        for (i, mesh) in self.meshes.iter().enumerate() {
            let position = if mesh.bounding_box.is_some() { pos32(bw)? } else { 0 };
            bw.fill_i32(format!("MeshBoundingBox{i}"), position)?;
            if let Some(bounding_box) = &mesh.bounding_box {
                bounding_box.write(bw, header.version);
            }
        }

        bw.pad(0x10)?;
        let bone_indices_start = pos32(bw)?;
        for (i, mesh) in self.meshes.iter().enumerate() {
            // Just a weird case for byte-perfect writing
            let position = if mesh.bone_indices.is_empty() { bone_indices_start } else { pos32(bw)? };
            bw.fill_i32(format!("MeshBoneIndices{i}"), position)?;
            bw.write_i32s(&mesh.bone_indices);
        }

        bw.pad(0x10)?;
        write_index_lists(bw, "MeshFaceSetIndices", self.meshes.iter().map(|m| m.face_sets.len()))?;
        bw.pad(0x10)?;
        write_index_lists(bw, "MeshVertexBufferIndices", self.meshes.iter().map(|m| m.vertex_buffers.len()))?;

        bw.pad(0x10)?;
        let mut gx_offsets = Vec::with_capacity(self.gx_lists.len());
        for gx_list in &self.gx_lists {
            gx_offsets.push(pos32(bw)?);
            gx_list.write(bw, header)?;
        }
        for (i, material) in self.materials.iter().enumerate() {
            material.fill_gx_offset(bw, i, &gx_offsets)?;
        }

        bw.pad(0x10)?;
        texture_index = 0;
        for (i, material) in self.materials.iter().enumerate() {
            material.write_strings(bw, header.unicode, i)?;
            for texture in &material.textures {
                texture.write_strings(bw, header.unicode, texture_index)?;
                texture_index += 1;
            }
        }

        bw.pad(0x10)?;
        for (i, node) in self.nodes.iter().enumerate() {
            node.write_strings(bw, header.unicode, i)?;
        }

        let alignment = if header.version <= 0x2000E { 0x20 } else { 0x10 };
        let is_dark_souls_2 = matches!(header.version, 0x2000F | 0x20010);
        bw.pad(alignment)?;
        if is_dark_souls_2 {
            bw.pad(0x20)?;
        }

        let data_start = pos32(bw)?;
        bw.fill_i32("DataOffset", data_start)?;

        let (mut face_set_index, mut vertex_buffer_index) = (0, 0);
        for mesh in &self.meshes {
            for face_set in &mesh.face_sets {
                bw.pad(alignment)?;
                face_set.write_vertices(bw, index_size(face_set), face_set_index, data_start)?;
                face_set_index += 1;
            }
            let mut queue = super::WriteQueue::default();
            for buffer in &mesh.vertex_buffers {
                bw.pad(alignment)?;
                let position = pos32(bw)? - data_start;
                bw.fill_i32(format!("VertexBufferOffset{vertex_buffer_index}"), position)?;
                queue = buffer.write_vertices(bw, &self.buffer_layouts, &mesh.vertices, header.version, queue)?;
                vertex_buffer_index += 1;
            }
        }

        bw.pad(alignment)?;
        let data_size = pos32(bw)? - data_start;
        bw.fill_i32("DataSize", data_size)?;
        if is_dark_souls_2 {
            bw.pad(0x20)?;
        }
        Ok(())
    }
}

/// Writes the indices of each mesh's items, which are numbered through all meshes.
fn write_index_lists(bw: &mut Writer, name: &str, counts: impl Iterator<Item = usize>) -> Result<()> {
    let mut index = 0;
    for (i, count) in counts.enumerate() {
        fill_position(bw, format!("{name}{i}"))?;
        for _ in 0..count {
            bw.write_i32(index);
            index += 1;
        }
    }
    Ok(())
}

impl Flver for Flver2 {
    fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    fn dummies(&self) -> &[Dummy] {
        &self.dummies
    }

    fn materials(&self) -> Vec<&dyn FlverMaterial> {
        self.materials.iter().map(|m| m as _).collect()
    }

    fn meshes(&self) -> Vec<&dyn FlverMesh> {
        self.meshes.iter().map(|m| m as _).collect()
    }

    fn is_speedtree(&self) -> bool {
        self.header.special_modifier == LayoutMember::NOT_STORED
    }
}
