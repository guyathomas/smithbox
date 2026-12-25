//! The model of a character as meshes that are skinned to its skeleton.

use sb_assets::flver::flver2::Flver2;
use sb_clip::editable::model_space;
use sb_fbx::interchange::InterchangeMesh;
use sb_io::{Matrix4x4, Result, Vector2, Vector3};
use sb_resources::animation_data::{MeshSkin, ModelRig, SkeletonData};

/// What was found out about models, for a message.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeshReport {
    /// Nodes with vertices that the skeleton doesn't have. The nearest one above them has those now. In the order that they
    /// come up.
    pub strange_nodes: Vec<String>,
    /// How far a bone is from its place in the model at most, in metres.
    pub worst_gap: f32,
}

/// The meshes of a model in model space. Its nodes and the bones go by their names.
pub fn meshes(
    flver: &Flver2,
    model: &str,
    skeleton: &SkeletonData,
    report: &mut MeshReport,
) -> Result<Vec<InterchangeMesh>> {
    let rig = ModelRig::from_flver2(flver)?;
    let nodes = rig.nodes();
    let bone = |name: &str| skeleton.bones.iter().position(|bone| bone.name == name);
    let direct: Vec<_> = nodes.iter().map(|node| bone(&node.name)).collect();
    // The rig has no loops
    let nearest =
        |node: usize| std::iter::successors(Some(node), |&node| nodes[node].parent).find_map(|node| direct[node]);
    let joints: Vec<_> = (0..nodes.len()).map(|node| nearest(node).unwrap_or(0) as i32).collect();

    let rest = model_space(skeleton, |bone| skeleton.bones[bone].reference_pose);
    let mut bind: Vec<Option<Matrix4x4>> = vec![None; skeleton.bones.len()];
    for (node, bone) in nodes.iter().zip(&direct) {
        let Some(bone) = bone.filter(|&bone| bind[bone].is_none()) else { continue };
        bind[bone] = Some(node.reference_world);
        let gap = (node.reference_world.translation() - rest[bone].translation).length();
        if gap > report.worst_gap {
            report.worst_gap = gap;
        }
    }

    let mut all = Vec::new();
    for (number, (mesh, skin)) in flver.meshes.iter().zip(&rig.meshes).enumerate() {
        let count = mesh.vertices.len();
        let is_whole = |&[a, b, c]: &[i32; 3]| {
            let is_vertex = |index: i32| usize::try_from(index).is_ok_and(|index| index < count);
            [a, b, c].into_iter().all(is_vertex) && a != b && b != c && a != c
        };
        let triangles: Vec<_> = mesh.faces(0).into_iter().filter(is_whole).map(|face| face.map(|i| i as u32)).collect();
        if triangles.is_empty() {
            continue;
        }
        let material = usize::try_from(mesh.material_index).ok().and_then(|index| flver.materials.get(index));
        let mut made = InterchangeMesh {
            name: format!("{model}_{number:02}"),
            material: material.map_or_else(String::new, |material| material.name.clone()),
            triangles,
            joint_bind: bind.clone(),
            ..InterchangeMesh::default()
        };
        for (at, vertex) in mesh.vertices.iter().enumerate() {
            let normal = if vertex.normal == Vector3::ZERO { Vector3::UNIT_Y } else { vertex.normal.normalize() };
            let mut strange = |node: usize| {
                if direct[node].is_none() && !report.strange_nodes.contains(&nodes[node].name) {
                    report.strange_nodes.push(nodes[node].name.clone());
                }
            };
            if let MeshSkin::Skinned(vertices) = &skin.skin {
                let packed = &vertices[at];
                let bytes = packed.weights.to_le_bytes();
                let indices = [packed.indices01, packed.indices23];
                let (mut own, mut weights) = ([0; 4], bytes.map(|weight| f32::from(weight) / 255.0));
                for (slot, joint) in own.iter_mut().enumerate() {
                    let node = ((indices[slot / 2] >> (slot % 2 * 16)) & 0xFFFF) as usize;
                    if node < nodes.len() {
                        *joint = joints[node];
                        if bytes[slot] > 0 {
                            strange(node);
                        }
                    }
                }
                let total = weights.iter().fold(0.0, |total, weight| total + weight);
                if total > 0.0 {
                    weights = weights.map(|weight| weight / total);
                } else {
                    (own[0], weights[0]) = (0, 1.0);
                }
                made.positions.push(vertex.position);
                made.normals.push(normal);
                made.joints.push(own);
                made.weights.push(weights);
            } else {
                let node = if skin.skin == MeshSkin::RigidMesh { skin.node } else { vertex.normal_w };
                let node = usize::try_from(node).ok().filter(|&node| node < nodes.len());
                let world = node.map_or(Matrix4x4::IDENTITY, |node| nodes[node].reference_world);
                made.positions.push(vertex.position.transform(&world));
                made.normals.push(normal.transform_normal(&world).normalize());
                made.joints.push([node.map_or(0, |node| joints[node]), 0, 0, 0]);
                made.weights.push([1.0, 0.0, 0.0, 0.0]);
                node.into_iter().for_each(&mut strange);
            }
        }
        if !mesh.vertices[0].uvs.is_empty() {
            let uv = |uvs: &Vec<Vector3>| uvs.first().map_or(Vector2::ZERO, |uv| Vector2::new(uv.x, 1.0 - uv.y));
            made.uvs = Some(mesh.vertices.iter().map(|vertex| uv(&vertex.uvs)).collect());
        }
        all.push(made);
    }
    Ok(all)
}
