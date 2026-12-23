use super::face_set::RawFaceSet;
use super::vertex_buffer::RawBuffer;
use super::{FaceSet, Header, VertexBuffer};
use crate::flver::{BufferLayout, FlverMesh, LayoutSemantic, LayoutType, Vertex};
use crate::util::{assert_zeros, count, len32};
use sb_io::{Error, Reader, Result, Vector3, Writer};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// An individual chunk of a model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    /// If true, the mesh is in bind pose and skinned with the bone indices and weights of its vertices. If false,
    /// each vertex is transformed by the single node in its `normal_w`.
    pub use_bone_weights: bool,
    pub material_index: i32,
    /// Index of the node representing this mesh.
    pub node_index: i32,
    /// Bones which may be used by vertices in this mesh.
    pub bone_indices: Vec<i32>,
    pub face_sets: Vec<FaceSet>,
    pub vertex_buffers: Vec<VertexBuffer>,
    pub vertices: Vec<Vertex>,
    pub bounding_box: Option<BoundingBoxes>,
}

impl Default for Mesh {
    fn default() -> Self {
        Self {
            use_bone_weights: false,
            material_index: 0,
            node_index: -1,
            bone_indices: Vec::new(),
            face_sets: Vec::new(),
            vertex_buffers: Vec::new(),
            vertices: Vec::new(),
            bounding_box: None,
        }
    }
}

/// An optional bounding box for meshes added in DS2.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoundingBoxes {
    pub min: Vector3,
    pub max: Vector3,
    /// Only present since Sekiro.
    pub unk: Vector3,
}

impl Default for BoundingBoxes {
    fn default() -> Self {
        Self {
            min: Vector3::new(f32::MIN, f32::MIN, f32::MIN),
            max: Vector3::new(f32::MAX, f32::MAX, f32::MAX),
            unk: Vector3::default(),
        }
    }
}

/// Which of the model's face sets and vertex buffers a mesh has.
pub(super) struct MeshIndices {
    face_sets: Vec<i32>,
    vertex_buffers: Vec<i32>,
}

impl Mesh {
    pub(super) fn read(br: &mut Reader, header: &Header) -> Result<(Self, MeshIndices)> {
        let use_bone_weights = br.read_bool()?;
        for _ in 0..3 {
            br.assert_u8(&[0])?;
        }
        let material_index = br.read_i32()?;
        assert_zeros(br, 2)?;
        let node_index = br.read_i32()?;
        let bone_count = count(br.read_i32()?)?;
        let bounding_box_offset = br.read_i32()?;
        let bone_offset = br.read_i32()?;
        let face_set_count = count(br.read_i32()?)?;
        let face_set_offset = br.read_i32()?;
        let vertex_buffer_count = count(br.read_i32()?)?;
        let vertex_buffer_offset = br.read_i32()?;

        let bounding_box = match bounding_box_offset {
            0 => None,
            offset => Some(br.at(offset.into(), |br| BoundingBoxes::read(br, header.version))?),
        };
        let mesh = Self {
            use_bone_weights,
            material_index,
            node_index,
            bone_indices: br.get_i32s(bone_offset.into(), bone_count)?,
            bounding_box,
            ..Self::default()
        };
        let indices = MeshIndices {
            face_sets: br.get_i32s(face_set_offset.into(), face_set_count)?,
            vertex_buffers: br.get_i32s(vertex_buffer_offset.into(), vertex_buffer_count)?,
        };
        Ok((mesh, indices))
    }

    /// Fills the mesh with its face sets, vertex buffers and vertices.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn read_geometry(
        &mut self,
        br: &mut Reader,
        indices: &MeshIndices,
        face_sets: &[RawFaceSet],
        vertex_buffers: &[RawBuffer],
        layouts: &mut Vec<BufferLayout>,
        data_offset: i32,
        header: &Header,
    ) -> Result<()> {
        fn take<'a, T>(list: &'a [T], indices: &[i32], what: &str) -> Result<Vec<&'a T>> {
            let find = |&i: &i32| usize::try_from(i).ok().and_then(|index| list.get(index)).ok_or(i);
            indices
                .iter()
                .map(find)
                .collect::<Result<_, _>>()
                .map_err(|i| Error::unsupported(format!("{what} not found: {i}")))
        }
        let face_sets = take(face_sets, &indices.face_sets, "Face set")?;
        self.face_sets = face_sets.iter().map(|f| f.face_set.clone()).collect();
        let mut buffers: Vec<RawBuffer> =
            take(vertex_buffers, &indices.vertex_buffers, "Vertex buffer")?.into_iter().cloned().collect();

        // Make sure no semantics repeat that aren't known to
        let mut semantics = HashSet::new();
        for buffer in &buffers {
            for member in &crate::util::item(layouts, buffer.buffer.layout_index, "Buffer layout")?.0 {
                let is_single = matches!(
                    member.semantic,
                    LayoutSemantic::BoneWeights | LayoutSemantic::BoneIndices | LayoutSemantic::Bitangent
                );
                if is_single && !semantics.insert(member.semantic) {
                    return Err(Error::unsupported("Unexpected semantic list."));
                }
            }
        }

        // Of all layouts, whether or not this mesh uses them, as SoulsFormats does it
        let mut members = layouts.iter().flat_map(|l| &l.0);
        let has_plain_positions =
            members.any(|m| m.semantic == LayoutSemantic::Position && m.r#type != LayoutType::EdgeCompressed);

        let vertex_count = buffers.first().map_or(0, |b| b.vertex_count);
        // Even an edge-compressed vertex takes up some bytes
        if i64::from(vertex_count) > br.length() {
            return Err(Error::invalid_data(format!("The file is too short for {vertex_count} vertices")));
        }
        self.vertices = vec![Vertex::default(); count(vertex_count)?];

        // The other face sets repeat the edge data of the first
        let no_groups = [];
        let edge_index_groups =
            face_sets.first().map_or(Some(no_groups.as_slice()), |f| f.edge_index_groups.as_deref());
        for buffer in &mut buffers {
            buffer.read_vertices(
                br,
                layouts,
                &mut self.vertices,
                edge_index_groups,
                data_offset,
                header.version,
                has_plain_positions,
            )?;
        }
        self.vertex_buffers = buffers.into_iter().map(|b| b.buffer).collect();
        Ok(())
    }

    pub(super) fn write(&self, bw: &mut Writer, index: usize) -> Result<()> {
        bw.write_bytes(&[self.use_bone_weights.into(), 0, 0, 0]);
        bw.write_i32s(&[self.material_index, 0, 0, self.node_index, len32(&self.bone_indices)?]);
        bw.reserve_i32(format!("MeshBoundingBox{index}"))?;
        bw.reserve_i32(format!("MeshBoneIndices{index}"))?;
        bw.write_i32(len32(&self.face_sets)?);
        bw.reserve_i32(format!("MeshFaceSetIndices{index}"))?;
        bw.write_i32(len32(&self.vertex_buffers)?);
        bw.reserve_i32(format!("MeshVertexBufferIndices{index}"))
    }

    /// Whether 0xFFFF restarts a triangle strip rather than being a vertex.
    pub fn allows_primitive_restarts(&self) -> bool {
        self.vertices.len() < 0xFFFF
    }

    /// Indices of the mesh's triangles, from its first face set with the given flags (0 for the highest detail), or
    /// else its first.
    pub fn faces(&self, flags: u32) -> Vec<[i32; 3]> {
        let Some(face_set) = self.face_sets.iter().find(|f| f.flags == flags).or(self.face_sets.first()) else {
            return Vec::new();
        };
        let indices = face_set.triangulate(self.allows_primitive_restarts(), false);
        indices.as_chunks().0.to_vec()
    }
}

impl FlverMesh for Mesh {
    fn dynamic(&self) -> u8 {
        self.use_bone_weights.into()
    }

    fn material_index(&self) -> i32 {
        self.material_index
    }

    fn node_index(&self) -> i32 {
        self.node_index
    }

    fn vertices(&self) -> &[Vertex] {
        &self.vertices
    }
}

impl BoundingBoxes {
    fn read(br: &mut Reader, version: i32) -> Result<Self> {
        Ok(Self {
            min: br.read_vector3()?,
            max: br.read_vector3()?,
            unk: if version >= 0x2001A { br.read_vector3()? } else { Vector3::default() },
        })
    }

    pub(super) fn write(&self, bw: &mut Writer, version: i32) {
        bw.write_vector3(self.min);
        bw.write_vector3(self.max);
        if version >= 0x2001A {
            bw.write_vector3(self.unk);
        }
    }
}
