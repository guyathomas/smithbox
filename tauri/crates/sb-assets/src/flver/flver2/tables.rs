use super::{
    vertex_buffer, BufferEntry, FaceSetEntry, GxList, Header, Material, Mesh, MeshIndices, SkeletonSet, Texture,
};
use crate::flver::{BufferLayout, Dummy, LayoutMember, Node};
use crate::util::{assert_zeros, count};
use sb_io::{Error, Reader, Result};
use std::collections::HashMap;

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

/// All of a model but its indices and vertices, and where those are. For programs that make something else of them than
/// the lists of a [`Flver2`](super::Flver2), which take much more time and memory.
pub struct Tables {
    pub header: Header,
    pub dummies: Vec<Dummy>,
    pub materials: Vec<Material>,
    pub gx_lists: Vec<GxList>,
    pub nodes: Vec<Node>,
    /// The meshes, still without face sets, buffers and vertices, and which of those they have.
    pub meshes: Vec<(Mesh, MeshIndices)>,
    pub face_sets: Vec<FaceSetEntry>,
    pub vertex_buffers: Vec<BufferEntry>,
    pub buffer_layouts: Vec<BufferLayout>,
    pub skeletons: Option<SkeletonSet>,
}

impl Tables {
    pub fn is_speedtree(&self) -> bool {
        self.header.special_modifier == LayoutMember::NOT_STORED
    }

    /// Reads from the start of an uncompressed file. The reader then has its byte order.
    pub fn read(br: &mut Reader) -> Result<Self> {
        br.big_endian = false;
        br.assert_ascii(&["FLVER\0"])?;
        let mut header = Header { big_endian: br.assert_ascii(&["L\0", "B\0"])? == "B\0", ..Header::default() };
        br.big_endian = header.big_endian;
        header.version = br.assert_i32(&VERSIONS)?;

        let data_offset = i64::from(br.read_i32()?);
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
        let meshes = (0..mesh_count).map(|_| Mesh::read(br, &header)).collect::<Result<Vec<_>>>()?;
        let face_sets = (0..face_set_count)
            .map(|_| FaceSetEntry::read(br, &header, vertex_indices_size.into(), data_offset))
            .collect::<Result<Vec<_>>>()?;
        let vertex_buffers =
            (0..vertex_buffer_count).map(|_| BufferEntry::read(br, data_offset)).collect::<Result<Vec<_>>>()?;
        let buffer_layouts = (0..buffer_layout_count)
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

        Ok(Self {
            header,
            dummies,
            materials: materials.into_iter().map(|(material, _)| material).collect(),
            gx_lists,
            nodes,
            meshes,
            face_sets,
            vertex_buffers,
            buffer_layouts,
            skeletons,
        })
    }
}
