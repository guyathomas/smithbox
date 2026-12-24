use super::edge::{self, EdgeIndexGroup};
use super::Header;
use crate::util::{assert_zeros, count, len32, pos32, to_i32};
use sb_io::{Error, Reader, Result, Writer};
use serde::{Deserialize, Serialize};

/// Determines how vertices in a mesh are connected to form triangles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceSet {
    /// A combination of the constants below, mostly just used to determine the LOD level.
    pub flags: u32,
    /// Whether vertices are defined as a triangle strip or individual triangles.
    pub triangle_strip: bool,
    /// Whether triangles can be seen through from behind.
    pub cull_backfaces: bool,
    pub unk06: i16,
    /// Indices to vertices in a mesh.
    pub indices: Vec<i32>,
}

impl Default for FaceSet {
    fn default() -> Self {
        Self { flags: 0, triangle_strip: false, cull_backfaces: true, unk06: 0, indices: Vec::new() }
    }
}

/// A face set without its indices, and where they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceSetEntry {
    /// See [`FaceSet::flags`].
    pub flags: u32,
    pub triangle_strip: bool,
    pub cull_backfaces: bool,
    pub unk06: i16,
    /// The number of indices, or of bytes if they are edge-compressed.
    pub index_count: i32,
    /// From the start of the file.
    pub indices_offset: i64,
    /// The bits of an index: 16 or 32, or 8 if they are edge-compressed.
    pub index_size: i32,
}

/// A face set with the edge data that decompressing vertices needs.
pub(super) struct RawFaceSet {
    pub face_set: FaceSet,
    pub edge_index_groups: Option<Vec<EdgeIndexGroup>>,
}

impl FaceSet {
    /// Low detail mesh.
    pub const LOD_LEVEL1: u32 = 0x0100_0000;
    /// Really low detail mesh.
    pub const LOD_LEVEL2: u32 = 0x0200_0000;
    /// Extremely low detail mesh.
    pub const LOD_LEVEL_EX: u32 = 0x0400_0000;
    /// Indexes are edge-compressed.
    pub const EDGE_COMPRESSED: u32 = 0x4000_0000;
    /// Many meshes have a copy of each face set with and without this flag. Without them, motion blur stops working.
    pub const MOTION_BLUR: u32 = 0x8000_0000;

    pub(super) fn write(&self, bw: &mut Writer, version: i32, index_size: u8, index: usize) -> Result<()> {
        bw.write_u32(self.flags);
        bw.write_bool(self.triangle_strip);
        bw.write_bool(self.cull_backfaces);
        bw.write_i16(self.unk06);
        bw.write_i32(len32(&self.indices)?);
        bw.reserve_i32(format!("FaceSetVertices{index}"))?;

        if version > 0x20007 {
            bw.write_i32(to_i32(self.indices.len() as i64 * i64::from(index_size / 8))?);
            bw.write_i32(0);
            bw.write_i32(if version >= 0x20013 { index_size.into() } else { 0 });
            bw.write_i32(0);
        }
        Ok(())
    }

    pub(super) fn write_vertices(&self, bw: &mut Writer, index_size: u8, index: usize, data_start: i32) -> Result<()> {
        let position = pos32(bw)? - data_start;
        bw.fill_i32(format!("FaceSetVertices{index}"), position)?;
        match index_size {
            16 => self.indices.iter().for_each(|&i| bw.write_u16(i as u16)),
            32 => bw.write_i32s(&self.indices),
            _ => return Err(unsupported_size(index_size.into())),
        }
        Ok(())
    }

    /// The bits an index is written with. SoulsFormats takes 0x10000 to fit in 16 bits (where it turns into 0), which
    /// only matters to a mesh of exactly 65537 vertices.
    pub(super) fn vertex_index_size(&self) -> u8 {
        if self.indices.iter().any(|&i| i > 0x10000) {
            32
        } else {
            16
        }
    }

    /// Counts the faces without motion blur and degenerate ones, and all of them, as the header has them.
    pub(super) fn count_faces(&self, allow_primitive_restarts: bool) -> (i64, i64) {
        if !self.triangle_strip {
            let faces = self.indices.len() as i64 / 3;
            return (faces, faces);
        }
        let (mut true_faces, mut total_faces) = (0, 0);
        for face in self.indices.windows(3) {
            if !allow_primitive_restarts || !face.contains(&0xFFFF) {
                total_faces += 1;
                if self.flags & Self::MOTION_BLUR == 0 && !is_degenerate(face) {
                    true_faces += 1;
                }
            }
        }
        (true_faces, total_faces)
    }

    /// The indices as a list of triangles. Indices of 0xFFFF restart a strip if allowed, which they are in meshes of
    /// fewer vertices than that.
    pub fn triangulate(&self, allow_primitive_restarts: bool, include_degenerate_faces: bool) -> Vec<i32> {
        if !self.triangle_strip {
            return self.indices.clone();
        }
        let mut triangles = Vec::new();
        let mut flip = false;
        for face in self.indices.windows(3) {
            if allow_primitive_restarts && face.contains(&0xFFFF) {
                flip = false;
                continue;
            }
            if include_degenerate_faces || !is_degenerate(face) {
                triangles.extend(if flip { [face[2], face[1], face[0]] } else { [face[0], face[1], face[2]] });
            }
            flip = !flip;
        }
        triangles
    }
}

fn is_degenerate(face: &[i32]) -> bool {
    face[0] == face[1] || face[1] == face[2] || face[2] == face[0]
}

fn unsupported_size(index_size: i32) -> Error {
    Error::unsupported(format!("Unsupported index size: {index_size}"))
}

impl FaceSetEntry {
    pub(super) fn read(br: &mut Reader, header: &Header, header_index_size: i32, data_offset: i64) -> Result<Self> {
        let flags = br.read_u32()?;
        let triangle_strip = br.read_bool()?;
        let cull_backfaces = br.read_bool()?;
        let unk06 = br.read_i16()?;
        let index_count = br.read_i32()?;
        let indices_offset = i64::from(br.read_i32()?) + data_offset;

        let mut index_size = 0;
        if header.version > 0x20007 {
            br.read_i32()?; // Indices length
            assert_zeros(br, 1)?;
            index_size = br.assert_i32(&[0, 16, 32])?;
            assert_zeros(br, 1)?;
        }
        if index_size == 0 {
            index_size = header_index_size;
        }
        Ok(Self { flags, triangle_strip, cull_backfaces, unk06, index_count, indices_offset, index_size })
    }

    /// Reads the indices from the file the entry is from.
    pub fn read_indices(&self, br: &mut Reader) -> Result<Vec<i32>> {
        self.read_edge_data(br).map(|(_, indices)| indices)
    }

    pub(super) fn read_face_set(&self, br: &mut Reader) -> Result<RawFaceSet> {
        let (edge_index_groups, indices) = self.read_edge_data(br)?;
        let Self { flags, triangle_strip, cull_backfaces, unk06, .. } = *self;
        Ok(RawFaceSet {
            face_set: FaceSet { flags, triangle_strip, cull_backfaces, unk06, indices },
            edge_index_groups,
        })
    }

    fn read_edge_data(&self, br: &mut Reader) -> Result<(Option<Vec<EdgeIndexGroup>>, Vec<i32>)> {
        let offset = self.indices_offset;
        let indices = match self.index_size {
            8 if self.flags & FaceSet::EDGE_COMPRESSED != 0 => {
                let (groups, indices) = br.at(offset, |br| edge::read_indices(br, self.index_count))?;
                return Ok((Some(groups), indices));
            }
            8 => return Err(Error::unsupported("An index size of 8 is only supported when edge-compressed.")),
            16 => br.get_u16s(offset, count(self.index_count)?)?.into_iter().map(i32::from).collect(),
            32 => br.get_i32s(offset, count(self.index_count)?)?,
            size => return Err(unsupported_size(size)),
        };
        Ok((None, indices))
    }
}
