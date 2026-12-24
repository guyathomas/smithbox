//! The nodes, skins and dummies of models in either format.

use crate::{file, game, integer, json, list, number, numbers, text, Match, Values, OPTIONS};
use sb_assets::flver::flver0::{self, Flver0};
use sb_assets::flver::flver2::{self, Flver2};
use sb_assets::flver::{BufferLayout, LayoutMember, LayoutSemantic, LayoutType, Node, Vertex};
use sb_contract::ProjectType;
use sb_io::Vector3;
use sb_resources::animation_data::{parents_first, rigid_vertex_node, MeshSkin, Model, ModelRig, SkinVertex};
use serde_json::Value;
use std::mem::{align_of, offset_of, size_of};

pub fn rig(name: &str, game: ProjectType, model: &str) -> Option<ModelRig> {
    ModelRig::read(game, file(&format!("models/{name}.dcx")), model, &OPTIONS).unwrap()
}

#[test]
fn models_of_every_version() {
    let mut values = Values::read("models.bin");
    for expected in list(&json("models.json")) {
        let file = text(&expected["File"]);
        let Some(rig) = rig(file, game(&expected["Game"]), text(&expected["Name"])) else {
            assert!(expected["Nodes"].is_null(), "{file} has no model.");
            continue;
        };
        let nodes: Vec<_> = rig.nodes().iter().map(|n| format!("{}/{}", n.name, number(n.parent))).collect();
        assert_eq!(expected["Nodes"], Value::from(nodes), "{file}");
        assert_eq!(numbers(rig.node_order().iter().map(|&node| Some(node))), text(&expected["Order"]), "{file}");
        for (part, matrix) in [
            ("local", (|node| node.local) as fn(&sb_resources::animation_data::RigNode) -> _),
            ("world", |node| node.reference_world),
            ("inverse", |node| node.inverse_reference_world),
        ] {
            for (index, node) in rig.nodes().iter().enumerate() {
                values.check_matrix(&matrix(node), Match::Sines, || format!("{file}: {part} matrix of {index}"));
            }
        }

        let dummies: Vec<_> = rig.dummies.iter().map(|d| format!("{}/{}", d.reference_id, number(d.node))).collect();
        assert_eq!(expected["Dummies"], Value::from(dummies), "{file}");
        for (index, dummy) in rig.dummies.iter().enumerate() {
            values.check_matrix(&dummy.offset, Match::Sines, || format!("{file}: dummy {index}"));
        }

        let meshes = list(&expected["Meshes"]);
        assert_eq!(rig.meshes.len(), meshes.len(), "{file}");
        for (index, (mesh, expected)) in rig.meshes.iter().zip(meshes).enumerate() {
            assert_eq!(i64::from(mesh.node), integer(&expected["NodeIndex"]), "{file}: mesh {index}");
            let (mode, vertices) = match &mesh.skin {
                MeshSkin::Skinned(vertices) => ("Skinned", vertices.iter().map(line).collect::<Vec<_>>().into()),
                MeshSkin::RigidNormalW => ("RigidNormalW", Value::Null),
                MeshSkin::RigidMesh => ("RigidMesh", Value::Null),
            };
            assert_eq!(expected["Mode"], mode, "{file}: mesh {index}");
            assert_eq!(expected["Vertices"], vertices, "{file}: mesh {index}");
        }
    }
    values.finish();
}

fn line(vertex: &SkinVertex) -> String {
    let SkinVertex { indices01, indices23, weights, padding } = vertex;
    format!("{indices01:08X} {indices23:08X} {weights:08X} {padding}")
}

/// The shader reads them from a storage buffer.
#[test]
fn layout_of_skin_vertices() {
    assert_eq!((size_of::<SkinVertex>(), align_of::<SkinVertex>()), (16, 4));
    let offsets = [
        offset_of!(SkinVertex, indices01),
        offset_of!(SkinVertex, indices23),
        offset_of!(SkinVertex, weights),
        offset_of!(SkinVertex, padding),
    ];
    assert_eq!(offsets, [0, 4, 8, 12]);
}

#[test]
fn finds_nodes_and_dummies() {
    let rig = rig("0_20014", ProjectType::ER, "c20014").unwrap();
    // Two nodes are called Pelvis, and several dummies share an ID
    assert_eq!(rig.find_node("Pelvis"), Some(1));
    assert_eq!(rig.find_node("pelvis"), None);
    let ids: Vec<_> = rig.dummies.iter().map(|dummy| dummy.reference_id).collect();
    let (first, last) = (0..ids.len())
        .map(|first| (first, ids.iter().rposition(|&id| id == ids[first]).unwrap()))
        .find(|(first, last)| first < last)
        .unwrap();
    assert!(std::ptr::eq(rig.find_dummy(ids[last]).unwrap(), &rig.dummies[first]));
    assert_eq!(rig.find_dummy(99), None);
    assert_eq!(ModelRig::default().find_node(""), None);
}

fn chain(length: usize, parent: impl Fn(usize) -> i16) -> Flver2 {
    let node = |index| Node {
        name: format!("{index}"),
        parent_index: parent(index),
        translation: Vector3::new(1.0, 0.0, 0.0),
        ..Node::default()
    };
    Flver2 { nodes: (0..length).map(node).collect(), ..Flver2::default() }
}

/// Every node below the next one, which is the longest way for the C#'s recursion.
#[test]
fn long_chains_of_nodes() {
    const LENGTH: usize = 30_000;
    let flver = chain(LENGTH, |index| if index + 1 == LENGTH { -1 } else { index as i16 + 1 });
    let rig = ModelRig::from_flver2(&flver).unwrap();
    assert!(rig.node_order().iter().copied().eq((0..LENGTH).rev()));
    for (index, node) in rig.nodes().iter().enumerate() {
        assert_eq!(node.reference_world.m41, (LENGTH - index) as f32);
    }
}

#[test]
fn nodes_with_impossible_parents() {
    let parents = |parents: [i16; 4]| ModelRig::from_flver2(&chain(4, |index| parents[index]));
    let error = |list| parents(list).unwrap_err().to_string();
    assert!(parents([-1, 0, 1, 2]).is_ok());
    assert_eq!(error([-1, 0, 4, 2]), "The model's node 2 has a parent that doesn't exist, 4.");
    assert_eq!(error([-1, -2, 0, 2]), "The model's node 1 has a parent that doesn't exist, -2.");
    assert_eq!(error([-1, 2, 3, 1]), "The model's node 3 is below itself.");
    assert_eq!(error([0, 0, 0, 0]), "The model's node 0 is below itself.");
}

#[test]
fn order_of_a_loop() {
    // As the C#'s recursion: 2 is reached from 0 through 1, and its own parent was visited already
    assert_eq!(parents_first([Some(1), Some(2), Some(0), None, Some(9)]), [2, 1, 0, 3, 4]);
    assert_eq!(parents_first([Some(0)]), [0]);
    assert!(parents_first([]).is_empty());
}

/// Models that are made rather than read can name materials and layouts they don't have.
#[test]
fn models_that_are_not_whole() {
    let vertices = vec![Vertex { bone_indices: [1, 0, 0, 0], ..Vertex::default() }];
    let mut mesh = flver0::Mesh { node_index: 2, vertices, ..flver0::Mesh::default() };
    mesh.bone_indices[..3].copy_from_slice(&[5, 6, -1]);
    assert_eq!(rigid_vertex_node(&mesh, &mesh.vertices[0], true), Some(6));
    assert_eq!(rigid_vertex_node(&mesh, &mesh.vertices[0], false), Some(2));
    for outside in [-1, 2, 28, i32::MAX] {
        let vertex = Vertex { bone_indices: [outside, 0, 0, 0], ..Vertex::default() };
        assert_eq!(rigid_vertex_node(&mesh, &vertex, true), None);
    }
    let flver = Flver0 { meshes: vec![mesh], ..Flver0::default() };
    assert_eq!(ModelRig::from_flver0(&flver).unwrap().meshes[0].skin, MeshSkin::Skinned(vec![SkinVertex::default()]));

    let buffers = vec![flver2::VertexBuffer { layout_index: 7, ..flver2::VertexBuffer::default() }];
    let mesh = flver2::Mesh { vertex_buffers: buffers, ..flver2::Mesh::default() };
    let flver = Flver2 { meshes: vec![mesh], ..Flver2::default() };
    assert_eq!(ModelRig::from_flver2(&flver).unwrap().meshes[0].skin, MeshSkin::RigidMesh);
}

/// Weights are scaled to add up to 255, without those of nodes that don't exist.
#[test]
fn odd_weights() {
    let layout = BufferLayout(vec![LayoutMember::new(LayoutType::UByte4, LayoutSemantic::BoneIndices, 0)]);
    let weights = |bone_weights: [f32; 4]| {
        let vertices = vec![Vertex { bone_indices: [0, 1, 2, 7], bone_weights, ..Vertex::default() }];
        let vertex_buffers = vec![flver2::VertexBuffer::default()];
        let mesh = flver2::Mesh { use_bone_weights: true, vertices, vertex_buffers, ..flver2::Mesh::default() };
        let header = flver2::Header { version: 0x20014, ..flver2::Header::default() };
        let flver = Flver2 { header, buffer_layouts: vec![layout.clone()], meshes: vec![mesh], ..chain(3, |_| -1) };
        let rig = ModelRig::from_flver2(&flver).unwrap();
        let MeshSkin::Skinned(vertices) = &rig.meshes[0].skin else { panic!() };
        assert_eq!((vertices[0].indices01, vertices[0].indices23), (0x1_0000, 2));
        vertices[0].weights.to_le_bytes()
    };
    assert_eq!(weights([1.0, 0.5, 0.5, f32::NAN]), [128, 64, 64, 0]);
    assert_eq!(weights([1.0, 1.0, 1.0, f32::INFINITY]), [85, 85, 85, 0]);
    // Without a positive sum there are none at all
    assert_eq!(weights([-1.0, 0.0, 0.0, 1.0]), [0; 4]);
    assert_eq!(weights([f32::NAN, 1.0, 1.0, 0.0]), [0; 4]);
}

/// The one named after the model, in either format.
#[test]
fn model_of_a_binder() {
    let read = |name: &str, game, model: &str| Model::read(game, file(&format!("models/{name}.dcx")), model, &OPTIONS);
    let Some(Model::Flver2(named)) = read("0_2000D", ProjectType::ER, "c2000d").unwrap() else { panic!() };
    assert_eq!(named.header.version, 0x2000D);
    let Some(Model::Flver2(first)) = read("0_2000D", ProjectType::ER, "c1").unwrap() else { panic!() };
    assert_eq!(first.header.version, 0x20014);
    assert!(matches!(read("0_15", ProjectType::DES, "c1").unwrap(), Some(Model::Flver0(_))));
    assert_eq!(read("none", ProjectType::DS3, "c1000").unwrap(), None);
}
