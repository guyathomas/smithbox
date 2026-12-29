//! The in-memory API for C# parity uses the same writer as desktop exports.
pub use crate::extraction::wavefront::sanitize;
use crate::extraction::wavefront::Obj;
use sb_assets::flver::flver2::{FaceSet, Flver2, Mesh};
use sb_assets::flver::{compute_bone_world_matrix, LayoutSemantic, LayoutType, Vertex};
use sb_io::{Matrix4x4, Vector3};
use std::collections::HashMap;

pub struct ObjText {
    pub text: String,
    pub materials: Vec<UsedMaterial>,
    writer: Obj<Vec<u8>, (usize, i32)>,
}

/// A material of the MTL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsedMaterial {
    pub name: String,
    /// The number of the model that was given to [`ObjText::add`].
    pub model: usize,
    /// Of the FLVER, which need not have it.
    pub index: i32,
}

/// A model to write.
#[derive(Debug, Clone, Copy)]
pub struct Placed<'a> {
    /// What the object is called.
    pub name: &'a str,
    /// The name and number of its model.
    pub model: (&'a str, usize),
    pub flver: &'a Flver2,
    /// From the model's space to that of the file.
    pub transform: Matrix4x4,
}

impl ObjText {
    pub fn new(mtl: &str, flip_uvs: bool, has_node_in_color: bool) -> Self {
        let mut writer =
            Obj::writer(Vec::new(), mtl, flip_uvs, has_node_in_color, None).expect("Writing an OBJ header to memory");
        Self { text: writer.take_text(), materials: Vec::new(), writer }
    }

    pub fn add(&mut self, placed: &Placed) -> sb_contract::Result<()> {
        self.writer.part(placed.name, placed.model.0, placed.transform, placed.flver, |i| {
            (placed.model.1, placed.flver.meshes[i].material_index)
        })?;
        self.text.push_str(&self.writer.take_text());
        for (name, &(model, index)) in self.writer.materials.iter().skip(self.materials.len()) {
            self.materials.push(UsedMaterial { name: name.clone(), model, index });
        }
        Ok(())
    }
}

/// Where the vertices of a placed model are, as they are exported.
pub fn positions(flver: &Flver2, transform: &Matrix4x4, has_node_in_color: bool) -> Vec<Vector3> {
    let nodes = node_matrices(flver);
    let of_mesh = |mesh| {
        let transforms = MeshTransforms::new(flver, mesh, &nodes, transform, has_node_in_color);
        mesh.vertices.iter().map(move |vertex| vertex.position.transform(&transforms.of(vertex).place))
    };
    flver.meshes.iter().filter(|mesh| shown_faces(mesh).is_some()).flat_map(of_mesh).collect()
}

/// Those of the highest detail.
pub(crate) fn shown_faces(mesh: &Mesh) -> Option<&FaceSet> {
    mesh.face_sets.iter().find(|faces| faces.flags == 0).or(mesh.face_sets.first())
}

pub(crate) fn node_matrices(flver: &Flver2) -> Vec<Matrix4x4> {
    let matrix = |index| compute_bone_world_matrix(&flver.nodes, index).unwrap_or(Matrix4x4::IDENTITY);
    (0..flver.nodes.len()).map(matrix).collect()
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Transform {
    pub place: Matrix4x4,
    pub normal: Matrix4x4,
    pub is_mirrored: bool,
}

impl Transform {
    fn new(place: Matrix4x4) -> Self {
        let mut turn = place;
        turn.set_translation(Vector3::ZERO);
        let normal = turn.invert().map_or(turn, |inverse| inverse.transpose());
        Self { place, normal, is_mirrored: place.determinant() < 0.0 }
    }
}

/// Meshes that aren't skinned are placed by their node, or each vertex by the one in its normal, as the viewport draws them.
pub(crate) struct MeshTransforms {
    mesh: Transform,
    by_node: Option<HashMap<i32, Transform>>,
}

impl MeshTransforms {
    pub(crate) fn new(
        flver: &Flver2,
        mesh: &Mesh,
        nodes: &[Matrix4x4],
        placed: &Matrix4x4,
        has_node_in_color: bool,
    ) -> Self {
        if mesh.use_bone_weights {
            return Self { mesh: Transform::new(*placed), by_node: None };
        }
        let layouts =
            mesh.vertex_buffers.iter().filter_map(|buffer| flver.buffer_layouts.get(buffer.layout_index as usize));
        let has_node = layouts.flat_map(|layout| layout.0.iter()).any(|member| {
            member.semantic == LayoutSemantic::Normal
                && match member.r#type {
                    LayoutType::UByte4 | LayoutType::Byte4E => true,
                    LayoutType::Color => has_node_in_color,
                    _ => false,
                }
        });
        if !has_node {
            let node = usize::try_from(mesh.node_index).ok().and_then(|node| nodes.get(node));
            return Self { mesh: Transform::new(node.map_or(*placed, |node| *node * *placed)), by_node: None };
        }
        let mut by_node = HashMap::new();
        for vertex in &mesh.vertices {
            let node = vertex.normal_w & 0xFF;
            if let Some(matrix) = nodes.get(node as usize) {
                by_node.entry(node).or_insert_with(|| Transform::new(*matrix * *placed));
            }
        }
        Self { mesh: Transform::new(*placed), by_node: Some(by_node) }
    }

    pub(crate) fn of(&self, vertex: &Vertex) -> &Transform {
        let by_node = self.by_node.as_ref().and_then(|nodes| nodes.get(&(vertex.normal_w & 0xFF)));
        by_node.unwrap_or(&self.mesh)
    }
}
