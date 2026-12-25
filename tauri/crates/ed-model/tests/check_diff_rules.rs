//! `tests/fixtures/check_diff.json` is made by `parity-app/Generators/VisualModelCheckDiff.cs`: random changes to a small
//! model, and how the C# compares each with the model as it was, and what its check finds.

use std::path::Path;
use std::sync::Arc;

use base64::prelude::{Engine, BASE64_STANDARD};
use ed_model::check_diff::diff::*;
use ed_model::check_diff::rules::*;
use ed_model::model_core::ObjectKind;
use sb_assets::flver::flver2::Flver2;
use sb_fields::Value;
use sb_io::SoulsFile;
use sb_maps::query_core::short_text;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Model {
    model: String,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    steps: Vec<Step>,
    /// Of each kind in turn, those of the changed model.
    objects: Vec<Compared>,
    /// By kind and index.
    removed: Vec<[usize; 2]>,
    model: Vec<String>,
    geometry: Vec<String>,
    check: Vec<String>,
    check_flver0: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    op: String,
    kind: usize,
    index: usize,
    to: usize,
    path: String,
    value: serde_json::Value,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Compared {
    pair: i32,
    fields: Vec<String>,
}

/// Does the same with the list of a kind, whatever is in it.
macro_rules! with_list {
    ($flver:expr, $kind:expr, $list:ident => $what:expr) => {
        match $kind {
            0 => {
                let $list = &mut $flver.materials;
                $what
            }
            1 => {
                let $list = &mut $flver.nodes;
                $what
            }
            2 => {
                let $list = &mut $flver.dummies;
                $what
            }
            _ => {
                let $list = &mut $flver.meshes;
                $what
            }
        }
    };
}

fn apply(flver: &mut Flver2, fresh: &Flver2, step: &Step) {
    let number = step.value.as_i64().unwrap_or_default() as i32;
    match step.op.as_str() {
        "Remove" => with_list!(flver, step.kind, list => {
            list.remove(step.index);
        }),
        "Move" => with_list!(flver, step.kind, list => {
            let one = list.remove(step.index);
            list.insert(step.to, one);
        }),
        "Copy" => match step.kind {
            0 => flver.materials.insert(0, fresh.materials[step.index].clone()),
            1 => flver.nodes.insert(0, fresh.nodes[step.index].clone()),
            2 => flver.dummies.insert(0, fresh.dummies[step.index].clone()),
            _ => flver.meshes.insert(0, fresh.meshes[step.index].clone()),
        },
        "Vertex" => {
            let vertex = &mut flver.meshes[step.index].vertices[step.to];
            match step.path.as_str() {
                "BoneIndex" => vertex.bone_indices[1] = number,
                "NormalW" => vertex.normal_w = number,
                _ => vertex.position.x = number as f32,
            }
        }
        "Set" => with_list!(flver, step.kind, list => set(&mut list[step.index], &step.path, &step.value)),
        "NoSkeletons" => flver.skeletons = None,
        "SkeletonNode" => flver.skeletons.as_mut().unwrap().all_skeletons[0].node_index = number,
        "SkeletonLink" => {
            flver.skeletons.as_mut().unwrap().base_skeleton[1].next_sibling_index = number as i16;
        }
        "NoBuffers" => flver.meshes[step.index].vertex_buffers.clear(),
        "NoVertices" => flver.meshes[step.index].vertices.clear(),
        "ManyBones" => flver.meshes[step.index].bone_indices = vec![1; 29],
        "Header" => flver.header.bounding_box_min.x = number as f32,
        other => panic!("{other}"),
    }
}

fn set(object: &mut dyn sb_fields::Object, path: &str, value: &serde_json::Value) {
    // A list can be too short, where the C# does nothing either
    let Ok(before) = sb_fields::get(object, path) else { return };
    let number = value.as_i64().unwrap_or_default();
    let value = match before {
        Value::Vector3(mut vector) => {
            vector.x = number as f32;
            Value::Vector3(vector)
        }
        Value::String(_) => Value::String(value.as_str().unwrap().into()),
        Value::Bool(_) => Value::Bool(value.as_bool().unwrap()),
        _ => Value::I64(number),
    };
    sb_fields::set(object, path, value).unwrap();
}

fn text(change: &Change) -> [String; 2] {
    let value = |value: &Value| match value {
        Value::Null => "none".to_owned(),
        value => short_text(value),
    };
    let reference = |reference: &Reference| match reference {
        Reference::None => "none".to_owned(),
        Reference::Name(name) => format!("\"{name}\""),
        Reference::Number(index) => format!("#{index}"),
    };
    let bones = |bones: &[Reference]| {
        let rest = if bones.len() > 8 { format!(", … ({})", bones.len()) } else { String::new() };
        format!("[{}{rest}]", bones.iter().take(8).map(reference).collect::<Vec<_>>().join(", "))
    };
    match change {
        Change::Value(a, b) => [value(a), value(b)],
        Change::Node(a, b) | Change::Material(a, b) => [reference(a), reference(b)],
        Change::Bones(a, b) => [bones(a), bones(b)],
        Change::Geometry(a, b) => [a.clone(), b.clone()],
        Change::Count(a, b) => [a.to_string(), b.to_string()],
    }
}

/// Sorted: the C# goes through the properties by name or as they are declared, which only matters to who reads them.
fn lines(fields: Vec<ChangedField>) -> Vec<String> {
    let line = |ChangedField { path, change }| {
        let [current, vanilla] = text(&change);
        format!("{path}: {current} -> {vanilla}")
    };
    sorted(fields.into_iter().map(line).collect())
}

fn sorted(mut lines: Vec<String>) -> Vec<String> {
    lines.sort();
    lines
}

fn finding(flver: &Flver2, Finding { place, severity, issue }: Finding) -> String {
    let place = match place {
        Place::Model => "Model -1".to_owned(),
        Place::Mesh(index) => format!("Mesh {index}"),
        Place::Node(index) => format!("Node {index}"),
        Place::Dummy(index) => format!("Dummy {index}"),
        Place::Skeletons => "SkeletonSet".to_owned(),
    };
    let issue = match issue {
        Issue::Material { index, materials } => format!("MaterialOutOfRange MaterialIndex {index} {materials} 1"),
        Issue::Node { field, index, nodes, count } => format!("NodeOutOfRange {field} {index} {nodes} {count}"),
        Issue::Layout { buffer, index, layouts } => {
            format!("LayoutOutOfRange VertexBuffers[{buffer}].LayoutIndex {index} {layouts} 1")
        }
        Issue::VertexBoneTable { vertices, first, bones } => {
            format!("VertexBoneTableOutOfRange {first} {bones} {vertices}")
        }
        Issue::VertexNode { vertices, first, nodes } => format!("VertexNodeOutOfRange {first} {nodes} {vertices}"),
        Issue::FaceIndex { faces, count, first, vertices } => {
            format!("FaceIndexOutOfRange FaceSets[{faces}].Indices {first} {vertices} {count}")
        }
        Issue::NoVertexBuffer { vertices } => format!("VertexBufferMissing VertexBuffers 0 0 {vertices}"),
        Issue::ParentLoop { parent } => format!("ParentLoop ParentIndex {parent} {} 1", flver.nodes.len()),
        Issue::SiblingChain { field, index } => format!("SiblingChain {field} {index} {} 1", flver.nodes.len()),
        Issue::NoSkeletons { version } => format!("MissingSkeletonSet Skeletons {version} {} 1", 0x2001A),
        Issue::SkeletonLink { field, index, bones } => format!("SkeletonLinkOutOfRange {field} {index} {bones} 1"),
        Issue::Flver0Limit { field, count, limit } => format!("Flver0Limit {field} {count} {limit} 1"),
        Issue::SharedDummyId { id, first } => format!("DuplicateDummyReferenceID ReferenceID {id} {first} 1"),
    };
    format!("{severity:?} {place}: {issue}")
}

#[test]
fn models_compare_and_check_as_in_csharp() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/check_diff.json");
    let models: Vec<Model> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    for (version, Model { model, cases }) in models.into_iter().enumerate() {
        let vanilla = Arc::new(Flver2::from_bytes(&BASE64_STANDARD.decode(model).unwrap()).unwrap());
        for (index, case) in cases.into_iter().enumerate() {
            let what = format!("model {version}, case {index}: {:?}", case.steps);
            let mut current = Flver2::clone(&vanilla);
            for step in &case.steps {
                apply(&mut current, &vanilla, step);
            }
            let current = Arc::new(current);
            let diff = ModelDiff::new(&current, &vanilla);

            let counts = [current.materials.len(), current.nodes.len(), current.dummies.len(), current.meshes.len()];
            let places = KINDS.into_iter().zip(counts).flat_map(|(kind, count)| (0..count).map(move |at| (kind, at)));
            let places: Vec<_> = places.collect();
            assert_eq!(places.len(), case.objects.len(), "{what}");
            for ((kind, at), mut expected) in places.into_iter().zip(case.objects) {
                expected.fields.sort();
                let pair = diff.pair(kind, at).map_or(-1, |pair| pair as i32);
                let found = Compared { pair, fields: lines(diff.fields(kind, at)) };
                assert_eq!(found, expected, "{kind:?} {at}, {what}");
                assert_eq!(diff.differs(kind, at), !expected.fields.is_empty(), "{kind:?} {at}, {what}");
            }
            let kind = |kind: ObjectKind| KINDS.iter().position(|other| *other == kind).unwrap();
            let removed: Vec<_> = diff.removed().iter().map(|(removed, at)| [kind(*removed), *at]).collect();
            assert_eq!(removed, case.removed, "{what}");
            assert_eq!(lines(diff.model_fields()), sorted(case.model), "{what}");

            for (mesh, expected) in case.geometry.iter().enumerate() {
                let found = diff.vanilla_geometry(mesh).map(|mesh| {
                    let join = |numbers: Vec<String>, by| numbers.join(by);
                    let bones = mesh.bone_indices.iter().map(i32::to_string).collect();
                    let layouts = mesh.vertex_buffers.iter().map(|buffer| buffer.layout_index.to_string()).collect();
                    let vertices = mesh.vertices.iter().map(|vertex| {
                        let [a, b, c, d] = vertex.bone_indices;
                        format!("{a},{b},{c},{d},{}", vertex.normal_w)
                    });
                    format!("{}|{}|{}", join(bones, ","), join(layouts, ","), join(vertices.collect(), " "))
                });
                assert_eq!(&found.unwrap_or_else(|missing| missing), expected, "mesh {mesh}, {what}");
            }

            for (is_flver0, expected) in [(false, case.check), (true, case.check_flver0)] {
                let found = check(&current, is_flver0).into_iter().map(|one| finding(&current, one));
                // Whether it is the indices or the normal that names a bone isn't told apart here
                let expected = expected
                    .into_iter()
                    .map(|line| line.replace("Vertices.BoneIndices ", "").replace("Vertices.NormalW ", ""));
                assert_eq!(found.collect::<Vec<_>>(), expected.collect::<Vec<_>>(), "{what}");
            }
        }
    }
}
