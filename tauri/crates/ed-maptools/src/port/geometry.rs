//! Rigid vertex conventions and the DS1R conversion shared with object physics.
use sb_assets::flver::{
    flver2::{Flver2, Mesh, VertexBuffer},
    BufferLayout, LayoutMember, LayoutSemantic, LayoutType, Node, Vertex, VertexColor,
};
use sb_io::{Matrix4x4, Vector3};
use std::collections::BTreeSet;

pub fn members<'a>(mesh: &'a Mesh, layouts: &'a [BufferLayout]) -> impl Iterator<Item = &'a LayoutMember> {
    mesh.vertex_buffers.iter().filter_map(|b| layouts.get(b.layout_index as usize)).flat_map(|b| &b.0)
}

/// Rigid ER face sets encode the number of directly indexed nodes. Mesh palettes
/// and unflagged bound nodes from older games can crash the reader in game.
pub fn normalize(model: &mut Flver2) -> usize {
    let mut changed = 0;
    let mut bound = BTreeSet::new();
    for mesh in &mut model.meshes {
        let skinned = members(mesh, &model.buffer_layouts).any(|m| m.semantic == LayoutSemantic::BoneIndices);
        if skinned {
            for v in &mesh.vertices {
                for (weight, index) in v.bone_weights.iter().zip(v.bone_indices) {
                    if *weight > 0.0 {
                        bound.insert(index);
                    }
                }
            }
        } else if let Some(max) = mesh.vertices.iter().map(|v| v.normal_w).max() {
            let bones = max.wrapping_add(1) as i16;
            for face in &mut mesh.face_sets {
                if face.unk06 != bones {
                    face.unk06 = bones;
                    changed += 1;
                }
            }
            bound.extend(mesh.vertices.iter().map(|v| v.normal_w));
        }
        if mesh.node_index >= 0 {
            bound.insert(mesh.node_index);
        }
        if !mesh.bone_indices.is_empty() {
            mesh.bone_indices.clear();
            changed += 1;
        }
    }
    if model.nodes.len() > 1 {
        let flags = Node::MESH | Node::BONE;
        for index in bound {
            if let Some(node) = model.nodes.get_mut(index as usize) {
                if node.flags & flags != flags {
                    node.flags |= flags;
                    changed += 1;
                }
            }
        }
    }
    changed
}

pub fn worlds(nodes: &[Node]) -> Vec<Matrix4x4> {
    nodes
        .iter()
        .map(|node| {
            let mut world = node.compute_local_transform();
            let mut parent = node.parent_index;
            for _ in 0..nodes.len() {
                let Some(ancestor) = nodes.get(parent as usize) else { break };
                world = world * ancestor.compute_local_transform();
                parent = ancestor.parent_index;
            }
            world
        })
        .collect()
}

fn transform(v: &mut Vertex, matrix: &Matrix4x4) {
    let direction = |v: Vector3| {
        let transformed = v.transform_normal(matrix);
        if transformed.length_squared() > 1e-12 {
            transformed.normalize()
        } else {
            v
        }
    };
    v.position = v.position.transform(matrix);
    v.normal = direction(v.normal);
    for t in v.tangents.iter_mut().chain(std::iter::once(&mut v.bitangent)) {
        *t = direction(t.xyz()).extend(t.w);
    }
}

pub fn prepare_ds1(model: &mut Flver2, object: bool) {
    let matrices = worlds(&model.nodes);
    for mesh in &mut model.meshes {
        let per_vertex = mesh.bone_indices.len() > 1
            && members(mesh, &model.buffer_layouts).any(|m| m.semantic == LayoutSemantic::BoneIndices);
        for v in &mut mesh.vertices {
            let mut node = mesh.node_index;
            if per_vertex || mesh.use_bone_weights {
                if let Some(&mapped) = mesh.bone_indices.get(v.bone_indices[0] as usize) {
                    node = mapped
                }
            }
            if node as usize >= matrices.len() {
                node = 0;
            }
            if object {
                if mesh.use_bone_weights {
                    if let Some(inverse) = matrices.get(node as usize).and_then(Matrix4x4::invert) {
                        transform(v, &inverse);
                    }
                }
                v.normal_w = node;
            } else {
                if !mesh.use_bone_weights {
                    if let Some(matrix) = matrices.get(node as usize) {
                        transform(v, matrix);
                    }
                }
                v.normal_w = 0;
            }
        }
        let bones = mesh.vertices.iter().map(|v| v.normal_w).max().unwrap_or(0) + 1;
        for face in &mut mesh.face_sets {
            if face.triangle_strip {
                face.indices = face.triangulate(mesh.vertices.len() < u16::MAX as usize, false);
                face.triangle_strip = false;
            }
            face.unk06 = bones as i16;
        }
        mesh.bone_indices.clear();
        mesh.use_bone_weights = false;
        if !object {
            mesh.node_index = 0;
        }
    }
    blend_weights(model);
    if !object {
        collapse_nodes(model, &matrices);
    }
}

fn blend_weights(model: &mut Flver2) {
    for mesh in &mut model.meshes {
        let Some(material) = model.materials.get(mesh.material_index as usize) else { continue };
        if !material.textures.iter().any(|t| t.param_name.eq_ignore_ascii_case("g_Diffuse_2") && !t.path.is_empty()) {
            continue;
        }
        let mut layout: Vec<_> =
            members(mesh, &model.buffer_layouts).map(|m| LayoutMember { stream: 0, ..*m }).collect();
        if !layout.iter().any(|m| m.semantic == LayoutSemantic::VertexColor) {
            continue;
        }
        let index = layout.iter().filter(|m| m.semantic == LayoutSemantic::UV).count() as i32;
        layout.push(LayoutMember::new(LayoutType::UByte4Norm, LayoutSemantic::UV, index));
        mesh.vertex_buffers = vec![VertexBuffer::new(model.buffer_layouts.len() as i32)];
        model.buffer_layouts.push(BufferLayout(layout));
        for v in &mut mesh.vertices {
            let alpha = v.colors.first().map_or(0.0, |c| c.a);
            v.uvs.extend([Vector3::new(alpha, 0.0, 0.0), Vector3::ZERO]);
            v.colors.fill(VertexColor { a: 1.0, r: 1.0, g: 1.0, b: 1.0 });
        }
    }
}

fn collapse_nodes(model: &mut Flver2, matrices: &[Matrix4x4]) {
    let (mut min, mut max) = (Vector3::splat(f32::MAX), Vector3::splat(f32::MIN));
    for v in model.meshes.iter().flat_map(|m| &m.vertices) {
        min = min.min(v.position);
        max = max.max(v.position);
    }
    if min.x > max.x {
        min = Vector3::ZERO;
        max = Vector3::ZERO;
    }
    for d in &mut model.dummies {
        if let Some(parent) = matrices.get(d.parent_bone_index as usize) {
            d.position = d.position.transform(parent);
            d.forward = d.forward.transform_normal(parent);
            d.upward = d.upward.transform_normal(parent);
        }
        if d.parent_bone_index >= 0 {
            d.parent_bone_index = 0;
        }
        if d.attach_bone_index >= 0 {
            d.attach_bone_index = 0;
        }
    }
    let original = model.nodes.first().cloned().unwrap_or_else(|| Node { name: "root".into(), ..Default::default() });
    model.nodes = vec![Node {
        name: original.name,
        flags: original.flags,
        bounding_box_min: min,
        bounding_box_max: max,
        scale: Vector3::ONE,
        parent_index: -1,
        first_child_index: -1,
        next_sibling_index: -1,
        previous_sibling_index: -1,
        ..Default::default()
    }];
    model.header.bounding_box_min = min;
    model.header.bounding_box_max = max;
}
