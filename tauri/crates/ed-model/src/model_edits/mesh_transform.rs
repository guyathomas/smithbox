//! Moves, turns and scales meshes. A mesh has no transform of its own, so the move is written into its vertices, its
//! bounding box and that of the model (`MeshTransformAction.cs`).
//!
//! A move is in model space. Skinned meshes have their vertices there too. Those of rigid meshes are in the space of a
//! bone, which the game places them with, so the move is carried into the space of that bone.

use std::collections::HashMap;
use std::mem::swap;

use sb_assets::flver::flver2::{BoundingBoxes, FaceSet, Flver2, Mesh, VertexBuffer};
use sb_assets::flver::{LayoutSemantic, LayoutType, Vertex};
use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector3, Vector4};

use super::remapper::{layout_members, uses_bone_indices, uses_mesh_bone_table};
use crate::model_core::pose::{bone_world_matrices, invert};

/// What a move changed, from before or after it.
#[derive(Debug, Clone, Default)]
pub struct MovedMeshes {
    meshes: Vec<MeshState>,
    bounding_box_min: Vector3,
    bounding_box_max: Vector3,
}

#[derive(Debug, Clone)]
struct MeshState {
    mesh: usize,
    /// Position, normal and bitangent of each vertex.
    vertices: Vec<(Vector3, Vector3, Vector4)>,
    /// Of all vertices together.
    tangents: Vec<Vector4>,
    bounding_box: Option<BoundingBoxes>,
}

impl MovedMeshes {
    fn new(flver: &Flver2) -> Self {
        let (bounding_box_min, bounding_box_max) = (flver.header.bounding_box_min, flver.header.bounding_box_max);
        Self { meshes: Vec::new(), bounding_box_min, bounding_box_max }
    }

    /// Exchanges the values held here with those in the model: undoes the move, the next time redoes it, and so on.
    pub fn swap(&mut self, flver: &mut Flver2) {
        for state in &mut self.meshes {
            let Some(mesh) = flver.meshes.get_mut(state.mesh) else { continue };
            for (vertex, (position, normal, bitangent)) in mesh.vertices.iter_mut().zip(&mut state.vertices) {
                swap(&mut vertex.position, position);
                swap(&mut vertex.normal, normal);
                swap(&mut vertex.bitangent, bitangent);
            }
            let tangents = mesh.vertices.iter_mut().flat_map(|v| &mut v.tangents);
            tangents.zip(&mut state.tangents).for_each(|(tangent, other)| swap(tangent, other));
            swap(&mut mesh.bounding_box, &mut state.bounding_box);
        }
        swap(&mut flver.header.bounding_box_min, &mut self.bounding_box_min);
        swap(&mut flver.header.bounding_box_max, &mut self.bounding_box_max);
    }
}

impl MeshState {
    fn new(index: usize, mesh: &Mesh) -> Self {
        Self {
            mesh: index,
            vertices: mesh.vertices.iter().map(|v| (v.position, v.normal, v.bitangent)).collect(),
            tangents: mesh.vertices.iter().flat_map(|v| v.tangents.iter().copied()).collect(),
            bounding_box: mesh.bounding_box.clone(),
        }
    }
}

/// The parts of a mesh that are exchanged when its geometry is put back to that of the unmodified game
/// (`MeshGeometryRevertAction.cs`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeshGeometry {
    pub bone_indices: Vec<i32>,
    pub vertices: Vec<Vertex>,
    pub face_sets: Vec<FaceSet>,
    pub vertex_buffers: Vec<VertexBuffer>,
    pub bounding_box: Option<BoundingBoxes>,
}

impl MeshGeometry {
    /// Puts this geometry into the mesh and takes out what was there, so that the next call undoes it.
    pub fn swap(&mut self, mesh: &mut Mesh) {
        swap(&mut mesh.bone_indices, &mut self.bone_indices);
        swap(&mut mesh.vertices, &mut self.vertices);
        swap(&mut mesh.face_sets, &mut self.face_sets);
        swap(&mut mesh.vertex_buffers, &mut self.vertex_buffers);
        swap(&mut mesh.bounding_box, &mut self.bounding_box);
    }
}

/// Which node places each vertex of a mesh. Follows the rules of the viewport, so that vertices end up where they were
/// seen to be moved to.
pub struct VertexPlacement {
    rule: PlacementRule,
    bone_table: Vec<i32>,
    node_count: usize,
}

#[derive(Clone, Copy)]
enum PlacementRule {
    ModelSpace,
    /// The node of the mesh places all vertices.
    Node(i32),
    /// The first bone index, through the bone table of the mesh.
    FirstBone,
    /// The W of the normal names a node.
    NormalW,
    /// The W of the normal, through the bone table as far as that reaches.
    NormalWInTable,
}

impl VertexPlacement {
    pub fn new(flver: &Flver2, mesh: &Mesh, game: ProjectType) -> Self {
        let has_normal_w = || {
            layout_members(flver, mesh).any(|m| {
                m.semantic == LayoutSemantic::Normal && matches!(m.r#type, LayoutType::UByte4 | LayoutType::Byte4E)
            })
        };
        let rule = if mesh.use_bone_weights {
            PlacementRule::ModelSpace
        } else if game == ProjectType::DES {
            if uses_bone_indices(flver, mesh) {
                PlacementRule::FirstBone
            } else {
                PlacementRule::Node(mesh.node_index)
            }
        } else if !has_normal_w() {
            PlacementRule::Node(mesh.node_index)
        } else if uses_mesh_bone_table(flver) {
            PlacementRule::NormalWInTable
        } else {
            PlacementRule::NormalW
        };
        Self { rule, bone_table: mesh.bone_indices.clone(), node_count: flver.nodes.len() }
    }

    /// `None` for a vertex in model space, as are those whose node doesn't exist.
    pub fn node(&self, vertex: &Vertex) -> Option<usize> {
        let in_table = |bone: i32| usize::try_from(bone).ok().and_then(|bone| self.bone_table.get(bone)).copied();
        let node = match self.rule {
            PlacementRule::ModelSpace => return None,
            PlacementRule::Node(node) => node,
            PlacementRule::FirstBone => in_table(vertex.bone_indices[0])?,
            PlacementRule::NormalW => vertex.normal_w,
            PlacementRule::NormalWInTable => in_table(vertex.normal_w).unwrap_or(vertex.normal_w),
        };
        usize::try_from(node).ok().filter(|&node| node < self.node_count)
    }
}

/// The middle of the box around a mesh's vertices where they are drawn, in model space. `None` without vertices. `worlds` is
/// from [`bone_world_matrices`].
pub fn drawn_center(flver: &Flver2, worlds: &[Matrix4x4], mesh: usize, game: ProjectType) -> Option<Vector3> {
    let mesh = flver.meshes.get(mesh).filter(|mesh| !mesh.vertices.is_empty())?;
    let placement = VertexPlacement::new(flver, mesh, game);
    let (min, max) = bounds(mesh.vertices.iter().map(|v| match placement.node(v) {
        Some(node) => v.position.transform(&worlds[node]),
        None => v.position,
    }));
    Some((min + max) / 2.0)
}

/// Moves meshes. One that doesn't exist or has no vertices is left out, and one that is named twice moves once.
pub fn apply(flver: &mut Flver2, meshes: &[usize], movement: &Matrix4x4, game: ProjectType) -> MovedMeshes {
    let mut moved = MovedMeshes::new(flver);
    let worlds = bone_world_matrices(&flver.nodes);
    for &index in meshes {
        let Some(mesh) = flver.meshes.get(index).filter(|mesh| !mesh.vertices.is_empty()) else { continue };
        if moved.meshes.iter().any(|state| state.mesh == index) {
            continue;
        }
        moved.meshes.push(MeshState::new(index, mesh));
        let placement = VertexPlacement::new(flver, mesh, game);
        let is_oriented = has_oriented_mesh_box(flver);
        let mesh = &mut flver.meshes[index];

        // By the node that places the vertices
        let mut transforms = HashMap::new();
        let mut drawn = Vec::with_capacity(mesh.vertices.len());
        for vertex in &mut mesh.vertices {
            let world = placement.node(vertex).map(|node| (node, &worlds[node]));
            let transform = transforms
                .entry(world.map(|(node, _)| node))
                .or_insert_with(|| VertexTransform::new(world.map(|(_, world)| world), movement));
            transform.apply(vertex);
            drawn.push(world.map_or(vertex.position, |(_, world)| vertex.position.transform(world)));
        }

        let (min, max) = bounds(drawn.iter().copied());
        match &mut mesh.bounding_box {
            Some(bounding_box) if is_oriented => fit_oriented_box(bounding_box, &drawn, movement),
            Some(bounding_box) => (bounding_box.min, bounding_box.max) = (min, max),
            None => {}
        }
        // It only grows, as the other meshes may still reach as far as before
        let header = &mut flver.header;
        header.bounding_box_min = header.bounding_box_min.min(min);
        header.bounding_box_max = header.bounding_box_max.max(max);
    }
    moved
}

fn bounds(positions: impl Iterator<Item = Vector3>) -> (Vector3, Vector3) {
    let start = (Vector3::splat(f32::MAX), Vector3::splat(f32::MIN));
    positions.fold(start, |(min, max), position| (min.min(position), max.max(position)))
}

/// How the vertices in one space change.
struct VertexTransform {
    position: Matrix4x4,
    /// The inverse transpose, which keeps normals at right angles to the surface under scaling.
    normal: Matrix4x4,
}

impl VertexTransform {
    /// For vertices placed by a bone: with it into model space, moved, and back.
    fn new(bone_world: Option<&Matrix4x4>, movement: &Matrix4x4) -> Self {
        let to_bone = bone_world.and_then(|world| Some((world, invert(world)?)));
        let position = to_bone.map_or(*movement, |(world, inverse)| *world * *movement * inverse);
        let normal = invert(&position).map_or(position, |inverse| inverse.transpose());
        Self { position, normal }
    }

    fn apply(&self, vertex: &mut Vertex) {
        vertex.position = vertex.position.transform(&self.position);
        vertex.normal = direction(vertex.normal, &self.normal);
        // W is the handedness of the tangent frame, which stays
        for tangent in vertex.tangents.iter_mut().chain([&mut vertex.bitangent]) {
            *tangent = direction(tangent.xyz(), &self.position).extend(tangent.w);
        }
    }
}

/// Keeps the length: not every format stores unit vectors.
fn direction(direction: Vector3, matrix: &Matrix4x4) -> Vector3 {
    if direction == Vector3::ZERO {
        return direction;
    }
    let turned = direction.transform_normal(matrix);
    let length = turned.length();
    if length > 1e-8 {
        turned / length * direction.length()
    } else {
        direction
    }
}

/// Whether the box of a mesh is an oriented one in model space, since Sekiro: `min` is half its size, `max` its rotation
/// (radians, around Z, then X, then Y) and `unk` its centre. The game culls the mesh by it, so a minimum and maximum there
/// would hide the mesh.
pub fn has_oriented_mesh_box(flver: &Flver2) -> bool {
    flver.header.version >= 0x2001A
}

fn oriented_box_rotation(angles: Vector3) -> Matrix4x4 {
    Matrix4x4::from_rotation_z(angles.z) * Matrix4x4::from_rotation_x(angles.x) * Matrix4x4::from_rotation_y(angles.y)
}

fn oriented_box_angles(rotation: &Matrix4x4) -> Vector3 {
    let x = (-rotation.m32).clamp(-1.0, 1.0).asin();
    // Looking straight along X, Z and Y turn about the same axis
    if rotation.m32.abs() > 0.9999 {
        return Vector3::new(x, (-rotation.m13).atan2(rotation.m11), 0.0);
    }
    Vector3::new(x, rotation.m31.atan2(rotation.m33), rotation.m12.atan2(rotation.m22))
}

/// Turns the box with the move and measures it again around the moved vertices.
fn fit_oriented_box(bounding_box: &mut BoundingBoxes, drawn: &[Vector3], movement: &Matrix4x4) {
    let mut rotation = oriented_box_rotation(bounding_box.max);
    if let Some(turn) = movement.decompose().rotation {
        rotation = rotation * Matrix4x4::from_quaternion(turn);
    }
    let mut angles = oriented_box_angles(&rotation);
    if !(angles.x.is_finite() && angles.y.is_finite() && angles.z.is_finite()) {
        angles = Vector3::ZERO;
    }
    // Measured with the rotation that is stored, so that the box holds every vertex even if the angles are a little off
    let mut stored = oriented_box_rotation(angles);
    let to_box = stored.invert().unwrap_or_else(|| {
        (angles, stored) = (Vector3::ZERO, Matrix4x4::IDENTITY);
        Matrix4x4::IDENTITY
    });
    let (min, max) = bounds(drawn.iter().map(|position| position.transform(&to_box)));
    bounding_box.min = (max - min) / 2.0;
    bounding_box.max = angles;
    bounding_box.unk = ((min + max) / 2.0).transform(&stored);
}
