//! `tests/fixtures/model_edits` is made by `parity-app/Generators/VisualModelEdits.cs`: small random models, and what the
//! C# actions make of them. A model is a list of 32 bit numbers there, which [`read`] and [`dump`] know the order of.
//!
//! Floats are compared by their bits (NaN with NaN). Where the sine, cosine or an inverse of them comes from the C runtime,
//! which differs between platforms in the last bit, they may be off by [`TOLERANCE`].

use std::fs;
use std::path::Path;

use ed_model::model_core::pose::*;
use ed_model::model_edits::mesh_transform::*;
use ed_model::model_edits::remapper::*;
use sb_assets::flver::flver2::*;
use sb_assets::flver::{BufferLayout, Dummy, LayoutMember, LayoutType, Node, Vertex};
use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Quaternion, Vector3, Vector4};
use serde::de::DeserializeOwned;
use serde::Deserialize;

/// Relative, but absolute below 1.
const TOLERANCE: f32 = 1e-4;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Changes {
    mask: String,
    values: String,
}

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/model_edits").join(name);
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn from_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let value = |letter: u8| letters.iter().position(|l| *l == letter).unwrap() as u32;
    let mut data = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0, |bits, letter| bits << 6 | value(*letter)) << (6 * (4 - group.len()));
        data.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    data
}

fn words(text: &str) -> Vec<u32> {
    from_base64(text).chunks(4).map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap())).collect()
}

fn floats(text: &str) -> Vec<f32> {
    words(text).into_iter().map(f32::from_bits).collect()
}

fn vector(v: &[f32]) -> Vector3 {
    Vector3::new(v[0], v[1], v[2])
}

fn quaternion(v: &[f32]) -> Quaternion {
    Quaternion::new(v[0], v[1], v[2], v[3])
}

fn matrix(v: &[f32]) -> Matrix4x4 {
    let row = |i: usize| Vector4::new(v[i], v[i + 1], v[i + 2], v[i + 3]);
    [row(0), row(4), row(8), row(12)].into()
}

fn pose(v: &[f32]) -> Pose {
    Pose { position: vector(v), rotation: quaternion(&v[3..]), scale: vector(&v[7..]) }
}

fn matrix_numbers(m: &Matrix4x4) -> Vec<f32> {
    m.rows().iter().flat_map(|row| [row.x, row.y, row.z, row.w]).collect()
}

fn pose_numbers(pose: &Pose) -> Vec<f32> {
    let Pose { position: p, rotation: r, scale: s } = pose;
    vec![p.x, p.y, p.z, r.x, r.y, r.z, r.w, s.x, s.y, s.z]
}

struct Numbers(std::vec::IntoIter<u32>);

impl Numbers {
    fn int(&mut self) -> i32 {
        self.0.next().unwrap() as i32
    }
    fn short(&mut self) -> i16 {
        self.int().try_into().unwrap()
    }
    fn float(&mut self) -> f32 {
        f32::from_bits(self.0.next().unwrap())
    }
    fn vector(&mut self) -> Vector3 {
        Vector3::new(self.float(), self.float(), self.float())
    }
    fn vector4(&mut self) -> Vector4 {
        self.vector().extend(self.float())
    }
    fn list<T>(&mut self, mut read: impl FnMut(&mut Self) -> T) -> Vec<T> {
        (0..self.int()).map(|_| read(self)).collect()
    }
}

fn read(text: &str) -> Flver2 {
    let mut n = Numbers(words(text).into_iter());
    let header =
        Header { version: n.int(), bounding_box_min: n.vector(), bounding_box_max: n.vector(), ..Header::default() };
    let flver = Flver2 {
        header,
        materials: n.list(|n| Material { name: format!("mat_{}", n.int()), ..Material::default() }),
        nodes: n.list(|n| Node {
            name: format!("node{}", n.int()),
            parent_index: n.short(),
            first_child_index: n.short(),
            next_sibling_index: n.short(),
            previous_sibling_index: n.short(),
            flags: n.int(),
            translation: n.vector(),
            rotation: n.vector(),
            scale: n.vector(),
            ..Node::default()
        }),
        dummies: n.list(|n| Dummy {
            reference_id: n.short(),
            parent_bone_index: n.short(),
            attach_bone_index: n.short(),
            position: n.vector(),
            forward: n.vector(),
            upward: n.vector(),
            ..Dummy::default()
        }),
        gx_lists: Vec::new(),
        buffer_layouts: n.list(|n| {
            BufferLayout(n.list(|n| {
                let r#type = LayoutType::try_from(n.int() as u32).unwrap();
                LayoutMember::new(r#type, (n.int() as u32).try_into().unwrap(), 0)
            }))
        }),
        meshes: n.list(read_mesh),
        skeletons: (n.int() == 1).then(|| SkeletonSet {
            base_skeleton: n.list(|n| SkeletonBone::new(n.int())),
            all_skeletons: n.list(|n| SkeletonBone::new(n.int())),
        }),
    };
    assert_eq!(n.0.next(), None);
    flver
}

fn read_mesh(n: &mut Numbers) -> Mesh {
    let (dynamic, material_index, node_index) = (n.int(), n.int(), n.int());
    Mesh {
        use_bone_weights: dynamic == 1,
        material_index,
        node_index,
        bone_indices: n.list(Numbers::int),
        vertex_buffers: n.list(|n| VertexBuffer { layout_index: n.int(), ..VertexBuffer::default() }),
        bounding_box: (n.int() == 1).then(|| BoundingBoxes { min: n.vector(), max: n.vector(), unk: n.vector() }),
        vertices: n.list(|n| {
            let mut vertex = Vertex {
                position: n.vector(),
                normal: n.vector(),
                normal_w: n.int(),
                bone_indices: [n.int(), n.int(), n.int(), n.int()],
                bone_weights: [n.float(), n.float(), n.float(), n.float()],
                // Not in the fixture, as nothing may change them
                uvs: vec![Vector3::new(0.25, 0.5, 0.0)],
                ..Vertex::default()
            };
            vertex.tangents = n.list(Numbers::vector4);
            vertex.bitangent = n.vector4();
            vertex
        }),
        face_sets: vec![FaceSet { indices: vec![0, 1, 2], ..FaceSet::default() }],
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Number {
    Int(i32),
    Float(f32),
    /// Of the bounding box of a mesh.
    Box(f32),
}

#[derive(Default)]
struct Dump(Vec<Number>);

impl Dump {
    fn ints(&mut self, values: &[i32]) {
        self.0.extend(values.iter().map(|v| Number::Int(*v)));
    }
    fn count<T>(&mut self, list: &[T]) {
        self.ints(&[list.len() as i32]);
    }
    fn vectors(&mut self, values: &[Vector3]) {
        self.0.extend(values.iter().flat_map(|v| [v.x, v.y, v.z]).map(Number::Float));
    }
    fn name(&mut self, name: &str) {
        self.ints(&[if name.is_empty() { -1 } else { name[4..].parse().unwrap() }]);
    }
}

fn dump(flver: &Flver2) -> Vec<Number> {
    let mut d = Dump::default();
    d.ints(&[flver.header.version]);
    d.vectors(&[flver.header.bounding_box_min, flver.header.bounding_box_max]);
    d.count(&flver.materials);
    flver.materials.iter().for_each(|m| d.name(&m.name));
    d.count(&flver.nodes);
    for n in &flver.nodes {
        d.name(&n.name);
        let links = [n.parent_index, n.first_child_index, n.next_sibling_index, n.previous_sibling_index];
        d.ints(&links.map(i32::from));
        d.ints(&[n.flags]);
        d.vectors(&[n.translation, n.rotation, n.scale]);
    }
    d.count(&flver.dummies);
    for dummy in &flver.dummies {
        d.ints(&[dummy.reference_id, dummy.parent_bone_index, dummy.attach_bone_index].map(i32::from));
        d.vectors(&[dummy.position, dummy.forward, dummy.upward]);
    }
    d.count(&flver.buffer_layouts);
    for layout in &flver.buffer_layouts {
        d.count(&layout.0);
        layout.0.iter().for_each(|m| d.ints(&[m.r#type as i32, m.semantic as i32]));
    }
    d.count(&flver.meshes);
    for mesh in &flver.meshes {
        d.ints(&[mesh.use_bone_weights.into(), mesh.material_index, mesh.node_index]);
        d.count(&mesh.bone_indices);
        d.ints(&mesh.bone_indices);
        d.count(&mesh.vertex_buffers);
        mesh.vertex_buffers.iter().for_each(|b| d.ints(&[b.layout_index]));
        d.ints(&[mesh.bounding_box.is_some().into()]);
        if let Some(b) = &mesh.bounding_box {
            d.0.extend([b.min, b.max, b.unk].iter().flat_map(|v| [v.x, v.y, v.z]).map(Number::Box));
        }
        d.count(&mesh.vertices);
        for v in &mesh.vertices {
            d.vectors(&[v.position, v.normal]);
            d.ints(&[v.normal_w]);
            d.ints(&v.bone_indices);
            d.0.extend(v.bone_weights.map(Number::Float));
            d.count(&v.tangents);
            for tangent in v.tangents.iter().chain([&v.bitangent]) {
                d.0.extend([tangent.x, tangent.y, tangent.z, tangent.w].map(Number::Float));
            }
        }
    }
    d.ints(&[flver.skeletons.is_some().into()]);
    for skeleton in flver.skeletons.iter().flat_map(|s| [&s.base_skeleton, &s.all_skeletons]) {
        d.count(skeleton);
        skeleton.iter().for_each(|b| d.ints(&[b.node_index]));
    }
    d.0
}

fn is_close(actual: f32, expected: f32, tolerance: f32) -> bool {
    actual.to_bits() == expected.to_bits()
        || (actual.is_nan() && expected.is_nan())
        || (actual - expected).abs() <= tolerance * expected.abs().max(1.0)
}

#[track_caller]
fn assert_close(actual: &[f32], expected: &[f32], tolerance: f32, what: &str) {
    let same = actual.len() == expected.len()
        && actual.iter().zip(expected).all(|(actual, expected)| is_close(*actual, *expected, tolerance));
    assert!(same, "{what}: {expected:?} in C#, {actual:?} here");
}

/// Fails unless the model is what the C# made of `before`.
#[track_caller]
fn assert_changed(before: &[Number], changes: &Changes, actual: &Flver2, tolerance: f32, boxes: f32, what: &str) {
    let (mask, mut values) = (from_base64(&changes.mask), words(&changes.values).into_iter());
    let actual = dump(actual);
    assert_eq!(actual.len(), before.len(), "{what}");
    for (i, (actual, before)) in actual.iter().zip(before).enumerate() {
        let new = (mask[i / 8] >> (i % 8) & 1 == 1).then(|| values.next().unwrap());
        let same = match (*actual, *before) {
            (Number::Int(actual), Number::Int(before)) => actual == new.map_or(before, |new| new as i32),
            (Number::Float(actual), Number::Float(before)) => {
                is_close(actual, new.map_or(before, f32::from_bits), tolerance)
            }
            (Number::Box(actual), Number::Box(before)) => is_close(actual, new.map_or(before, f32::from_bits), boxes),
            _ => false,
        };
        let new = new.map(|new| (new as i32, f32::from_bits(new)));
        assert!(same, "{what}: number {i} is {actual:?} here, was {before:?} and is {new:?} in C#");
    }
}

/// With all fields, also those that aren't in the fixtures. The text tells every value from every other, except for the
/// bits of a NaN.
fn text(flver: &Flver2) -> String {
    format!("{flver:?}")
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RemapperFixture {
    models: Vec<String>,
    cases: Vec<RemapperCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", default)]
#[derive(Default)]
struct RemapperCase {
    kind: String,
    model: usize,
    materials: Vec<i32>,
    nodes: Vec<i32>,
    dummies: Vec<usize>,
    meshes: Vec<usize>,
    refused: bool,
    after: Option<Changes>,
    references: Vec<String>,
    description: String,
}

type Change<'a> = Box<dyn FnMut(&mut Flver2) -> Option<IndexChanges> + 'a>;

/// The new list, given as old indices, and -1 for a new entry.
fn reorder<T: Clone + Default>(list: &mut Vec<T>, order: &[i32]) -> ListOrder {
    let old: Vec<_> = order.iter().map(|&i| usize::try_from(i).ok()).collect();
    let new = old.iter().map(|i| i.map_or_else(T::default, |i| list[i].clone())).collect();
    let order = ListOrder::new(list.len(), old);
    *list = new;
    order
}

#[test]
fn references_follow_as_in_csharp() {
    let fixture: RemapperFixture = fixture("remapper.json");
    let mut kinds = std::collections::BTreeMap::new();
    for (i, case) in fixture.cases.iter().enumerate() {
        let what = format!("case {i}, {} in model {}", case.kind, case.model);
        let mut flver = read(&fixture.models[case.model]);
        let count = flver.nodes.len();
        let indices: Vec<_> = case.nodes.iter().map(|&i| i as usize).collect();
        *kinds.entry(case.kind.as_str()).or_insert(0) += 1;

        if case.kind == "References" {
            let deleted = ModelEntries {
                materials: case.materials.iter().map(|&i| i as usize).collect(),
                nodes: indices.into_iter().collect(),
                dummies: case.dummies.iter().copied().collect(),
                meshes: case.meshes.iter().copied().collect(),
            };
            let references = blocking_references(&flver, &deleted);
            assert_eq!(references, case.references, "{what}");
            assert_eq!(describe_references(&references), case.description, "{what}");
            continue;
        }

        let mut change: Change = match case.kind.as_str() {
            "Remap" => {
                let materials = reorder(&mut flver.materials, &case.materials);
                let nodes = reorder(&mut flver.nodes, &case.nodes);
                Box::new(move |flver| Some(remap(flver, &materials, &nodes)))
            }
            "Unlink" => Box::new(|flver| Some(unlink_nodes(flver, &indices))),
            "MarkOwners" => Box::new(|flver| Some(mark_dummy_owners(flver, &indices))),
            "Clone" => {
                // The copy constructor of C# leaves out the flags
                let clones: Vec<_> = indices.iter().map(|&i| Node { flags: 0, ..flver.nodes[i].clone() }).collect();
                flver.nodes.extend(clones);
                let pairs: Vec<_> = indices.iter().zip(count..).map(|(&original, clone)| (original, clone)).collect();
                Box::new(move |flver| Some(link_cloned_nodes(flver, &pairs)))
            }
            "New" => {
                let new =
                    |&parent: &i32| Node { parent_index: parent as i16, name: "node50".into(), ..Node::default() };
                flver.nodes.extend(case.nodes.iter().map(new));
                Box::new(move |flver| Some(link_new_nodes(flver, &(count..count + 4).collect::<Vec<_>>())))
            }
            "Relink" => {
                let (node, parent) = (indices[0], case.nodes[1] as i16);
                let old = std::mem::replace(&mut flver.nodes[node].parent_index, parent);
                Box::new(move |flver| relink_node(flver, node, old, parent))
            }
            kind => panic!("{kind}"),
        };

        let (before, before_text) = (dump(&flver), text(&flver));
        let changes = change(&mut flver);
        assert_eq!(changes.is_none(), case.refused, "{what}");
        assert_changed(&before, case.after.as_ref().unwrap(), &flver, 0.0, 0.0, &what);
        let after = text(&flver);
        let mut changes = changes.unwrap_or_default();
        assert_eq!(changes.is_empty(), after == before_text, "{what}");
        for expected in [&before_text, &after, &before_text] {
            changes.swap(&mut flver);
            assert_eq!(&text(&flver), expected, "{what}");
        }
    }
    assert_eq!(kinds.len(), 7);
}

#[test]
fn list_order() {
    let mut flver = Flver2 { materials: vec![Material::default(); 3], ..Flver2::default() };
    flver.meshes = [0, 1, 2, -1, 7].map(|material_index| Mesh { material_index, ..Mesh::default() }).into();
    let materials = |flver: &Flver2| flver.meshes.iter().map(|m| m.material_index).collect::<Vec<_>>();

    let unchanged = ListOrder::new(3, [Some(0), Some(1), Some(2), None]);
    assert!(remap(&mut flver, &unchanged, &ListOrder::default()).is_empty());
    // An index twice, and one that wasn't in the list: the first one counts
    let order = ListOrder::new(3, [None, Some(2), Some(0), Some(2), Some(9)]);
    assert!(!remap(&mut flver, &order, &ListOrder::default()).is_empty());
    assert_eq!(materials(&flver), [2, 1, 1, -1, 7]);
}

#[test]
fn records_of_another_model_do_no_harm() {
    let mut flver = read(&fixture::<RemapperFixture>("remapper.json").models[3]);
    let mut changes = remap(&mut flver, &ListOrder::default(), &ListOrder::new(3, [Some(0), Some(2), Some(1)]));
    // A record of the model as it isn't any more must not panic
    let mut other = Flver2::default();
    changes.swap(&mut other);
    assert_eq!(other, Flver2::default());
    flver.meshes.iter_mut().for_each(|mesh| mesh.vertices.truncate(1));
    changes.swap(&mut flver);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TransformModel {
    game: i32,
    rotated: bool,
    model: String,
    centers: Vec<Option<String>>,
    cases: Vec<TransformCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TransformCase {
    r#move: String,
    after: Changes,
}

fn game(number: i32) -> ProjectType {
    ProjectType::GAMES.into_iter().find(|game| *game as i32 == number).unwrap()
}

#[test]
fn meshes_move_as_in_csharp() {
    for (i, model) in fixture::<Vec<TransformModel>>("mesh_transform.json").iter().enumerate() {
        let mut flver = read(&model.model);
        let game = game(model.game);
        // The matrices of turned bones, and the angles of an oriented box, come from the C runtime
        let tolerance = if model.rotated { TOLERANCE } else { 0.0 };
        let boxes = if has_oriented_mesh_box(&flver) { BOX_TOLERANCE } else { tolerance };
        for (mesh, center) in model.centers.iter().enumerate() {
            let actual = drawn_center(&flver, &bone_world_matrices(&flver.nodes), mesh, game);
            assert_eq!(actual.is_some(), center.is_some(), "model {i}, mesh {mesh}");
            if let (Some(c), Some(center)) = (actual, center) {
                assert_close(&[c.x, c.y, c.z], &floats(center), tolerance, &format!("center of mesh {mesh} of {i}"));
            }
        }

        let (before, before_text) = (dump(&flver), text(&flver));
        let meshes: Vec<_> = (0..flver.meshes.len()).collect();
        for (c, case) in model.cases.iter().enumerate() {
            let what = format!("model {i}, move {c}");
            let mut moved = apply(&mut flver, &meshes, &matrix(&floats(&case.r#move)), game);
            assert_changed(&before, &case.after, &flver, tolerance, boxes, &what);
            let after = text(&flver);
            for expected in [&before_text, &after, &before_text] {
                moved.swap(&mut flver);
                assert_eq!(&text(&flver), expected, "{what}");
            }
        }
    }
}

/// The angles of a box come from an arc sine, which magnifies differences near a quarter turn.
const BOX_TOLERANCE: f32 = 1e-3;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PoseModel {
    rotated: bool,
    display: String,
    model: String,
    items: Vec<PoseItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PoseItem {
    item: String,
    index: usize,
    /// The parents have no inverse.
    is_flat: bool,
    shown: String,
    drags: Vec<Drag>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Drag {
    kind: String,
    changed: String,
    numbers: String,
}

#[test]
fn poses_and_drags_are_as_in_csharp() {
    let (mut odd_scales, mut unturned) = (0, 0);
    for (i, model) in fixture::<Vec<PoseModel>>("pose.json").iter().enumerate() {
        let flver = read(&model.model);
        let display = quaternion(&floats(&model.display));
        // The rotations of nodes go through sines, and the drag of something in a flat parent through angles
        let tolerance = if model.rotated { TOLERANCE } else { 0.0 };
        for item in &model.items {
            let what = format!("{} {} of model {i}", item.item, item.index);
            let drag_tolerance = if item.is_flat { TOLERANCE } else { tolerance };
            let shown = floats(&item.shown);
            let (local, world, gizmo) = (&shown[..10], &shown[10..26], &shown[26..]);
            let drags = item.drags.iter().map(|drag| (drag, floats(&drag.numbers)));

            let placed = match item.item.as_str() {
                "Node" => Placed::Node(item.index),
                "Dummy" => Placed::Dummy(item.index),
                _ => {
                    let center = drawn_center(&flver, &bone_world_matrices(&flver.nodes), item.index, ProjectType::DS3)
                        .unwrap_or(Vector3::ZERO);
                    assert_close(&pose_numbers(&mesh_gizmo_pose(center, display)), gizmo, tolerance, &what);
                    for (_, numbers) in drags {
                        let movement = mesh_movement(display, &pose(&numbers), &pose(&numbers[10..])).unwrap();
                        assert_close(&matrix_numbers(&movement), &numbers[20..], 0.0, &what);
                    }
                    continue;
                }
            };
            let actual = placed.local_pose(&flver).unwrap();
            if pose(local).rotation.length_squared().is_nan() {
                unturned += 1;
                assert_eq!(actual, Pose { position: flver.dummies[item.index].position, ..Pose::IDENTITY }, "{what}");
                // What C# writes into the dummy
                assert!(drags.into_iter().all(|(_, numbers)| numbers[30..].iter().all(|n| n.is_nan() || *n == 0.0)));
                continue;
            }
            assert_close(&pose_numbers(&actual), local, tolerance, &what);
            assert_close(&matrix_numbers(&placed.world_matrix(&flver, display).unwrap()), world, tolerance, &what);
            // Which axis of a mirrored matrix `Decompose` turns around depends on the last bit when their lengths are the same
            let count = if model.rotated && matrix(world).determinant() < 0.0 { 3 } else { 10 };
            let actual = pose_numbers(&placed.gizmo_pose(&flver, display).unwrap());
            assert_close(&actual[..count], &gizmo[..count], tolerance, &what);

            for (drag, numbers) in drags {
                let what = format!("{what}, {}", drag.kind);
                let dragged = placed.dragged(&flver, display, &pose(&numbers), &pose(&numbers[10..])).unwrap();
                let (expected, values) = (pose(&numbers[20..]), &numbers[30..]);
                let change = match placed {
                    Placed::Node(index) => {
                        let node = &flver.nodes[index];
                        let change = NodeChange::new(node, &dragged, drag.kind == "Scale").unwrap();
                        if node.scale != Vector3::ZERO
                            && [node.scale.x, node.scale.y, node.scale.z].iter().any(|s| *s <= 0.0)
                        {
                            odd_scales += 1;
                            assert_keeps_signs(node, &dragged, &expected, &what);
                            assert!(change.rotation.is_none() || drag.kind != "Move" || model.rotated, "{what}");
                            continue;
                        }
                        [Some(change.translation), change.rotation, change.scale]
                    }
                    Placed::Dummy(index) => {
                        let change = DummyChange::new(&flver.dummies[index], &dragged).unwrap();
                        let (forward, upward) = change.directions.unzip();
                        [Some(change.position), forward, upward]
                    }
                };
                assert_close(&pose_numbers(&dragged), &pose_numbers(&expected), drag_tolerance, &what);

                let names = match placed {
                    Placed::Node(_) => ["Translation", "Rotation", "Scale"],
                    Placed::Dummy(_) => ["Position", "Forward", "Upward"],
                };
                let changed: Vec<_> = drag.changed.split(' ').collect();
                for (j, (name, value)) in names.iter().zip(change).enumerate() {
                    // Whether a turned node counts as turned again depends on the last bit
                    if model.rotated && drag.kind != "Turn" && *name != "Scale" && j > 0 {
                        continue;
                    }
                    assert_eq!(value.is_some(), changed.contains(name), "{what}: {name}");
                    if let Some(v) = value {
                        // Angles come from an arc sine
                        let tolerance = if *name == "Rotation" { TOLERANCE } else { drag_tolerance };
                        assert_close(&[v.x, v.y, v.z], &values[j * 3..][..3], tolerance, &format!("{what}: {name}"));
                    }
                }
            }
        }
    }
    assert!(odd_scales > 0 && unturned > 0);
}

/// C# takes the signs of `Decompose`, but writes the scale only when the drag is one of the scale. So a plain move turns a
/// node with negative scales around there, and some with a scale of zero. Here the pose is the same, with the signs the node
/// has.
#[track_caller]
fn assert_keeps_signs(node: &Node, dragged: &Pose, expected: &Pose, what: &str) {
    assert_close(&matrix_numbers(&dragged.matrix()), &matrix_numbers(&expected.matrix()), TOLERANCE, what);
    let product = node.scale * dragged.scale;
    assert!(product.x >= 0.0 && product.y >= 0.0 && product.z >= 0.0, "{what}: {dragged:?}");
}

fn node(parent_index: i16, x: f32) -> Node {
    Node { parent_index, translation: Vector3::new(x, 0.0, 0.0), ..Node::default() }
}

/// C# throws for the first and never returns for the second.
#[test]
fn chains_of_parents_end() {
    let nodes =
        vec![node(-1, 1.0), node(9, 2.0), node(3, 4.0), node(2, 8.0), node(4, 16.0), node(3, 32.0), node(-7, 64.0)];
    let x: Vec<_> = bone_world_matrices(&nodes).iter().map(|m| m.m41).collect();
    assert_eq!(x, [1.0, 2.0, 12.0, 12.0, 16.0, 44.0, 64.0]);

    let dummies = vec![Dummy { parent_bone_index: 5, ..Dummy::default() }];
    let mut flver = Flver2 { nodes, dummies, ..Flver2::default() };
    let half_turn = Quaternion::new(0.0, 0.0, 1.0, 0.0);
    let gizmo = |placed: Placed| placed.gizmo_pose(&flver, half_turn).map(|pose| pose.position.x);
    assert_eq!(
        (0..7).map(|i| gizmo(Placed::Node(i)).unwrap()).collect::<Vec<_>>(),
        x.iter().map(|x| -x).collect::<Vec<_>>()
    );
    assert_eq!(gizmo(Placed::Dummy(0)), Some(-44.0));
    assert_eq!((gizmo(Placed::Node(7)), gizmo(Placed::Dummy(1))), (None, None));

    // The vertices of nodes that are fine move as they would without the others
    let vertices = |node_index| Mesh { node_index, vertices: vec![Vertex::default()], ..Mesh::default() };
    flver.meshes = vec![vertices(0), vertices(2), vertices(9), Mesh::default()];
    let before = flver.clone();
    let mut moved =
        apply(&mut flver, &[0, 1, 1, 2, 3, 4], &Matrix4x4::from_scale(Vector3::splat(2.0)), ProjectType::ER);
    let x: Vec<_> = flver.meshes.iter().flat_map(|m| &m.vertices).map(|v| v.position.x).collect();
    assert_eq!(x, [1.0, 12.0, 0.0]);
    assert_eq!(
        drawn_center(&flver, &bone_world_matrices(&flver.nodes), 1, ProjectType::ER),
        Some(Vector3::new(24.0, 0.0, 0.0))
    );
    assert_eq!(
        (
            drawn_center(&flver, &bone_world_matrices(&flver.nodes), 3, ProjectType::ER),
            drawn_center(&flver, &bone_world_matrices(&flver.nodes), 4, ProjectType::ER)
        ),
        (None, None)
    );
    moved.swap(&mut flver);
    assert_eq!(flver, before);
}

/// In C# the rotation of such a dummy is NaN, and so is everything a drag writes.
#[test]
fn dummies_without_an_upward_vector_can_be_moved() {
    let dummy = Dummy { forward: Vector3::UNIT_Z, ..Dummy::default() };
    let flver = Flver2 { dummies: vec![dummy.clone()], ..Flver2::default() };
    let dragged = |to| Placed::Dummy(0).dragged(&flver, Quaternion::IDENTITY, &Pose::IDENTITY, &to).unwrap();

    let moved = dragged(Pose { position: Vector3::ONE, ..Pose::IDENTITY });
    assert_eq!(DummyChange::new(&dummy, &moved), Some(DummyChange { position: Vector3::ONE, directions: None }));
    let turned = dragged(Pose { rotation: Quaternion::new(1.0, 0.0, 0.0, 0.0), ..Pose::IDENTITY });
    let directions = Some((Vector3::new(0.0, 0.0, -1.0), Vector3::ZERO));
    assert_eq!(DummyChange::new(&dummy, &turned), Some(DummyChange { position: Vector3::ZERO, directions }));
}

#[test]
fn poses_that_are_not_finite_change_nothing() {
    for wrong in [f32::NAN, f32::INFINITY] {
        let place = Pose { position: Vector3::new(0.0, wrong, 0.0), ..Pose::IDENTITY };
        let turn = Pose { rotation: Quaternion::new(wrong, 0.0, 0.0, 1.0), ..Pose::IDENTITY };
        let size = Pose { scale: Vector3::splat(wrong), ..Pose::IDENTITY };
        for pose in [place, turn, size] {
            assert_eq!(NodeChange::new(&Node::default(), &pose, true), None);
            assert_eq!(DummyChange::new(&Dummy::default(), &pose), None);
            assert_eq!(mesh_movement(Quaternion::IDENTITY, &Pose::IDENTITY, &pose), None);
        }
    }
    // Neither does one that can't be undone
    let flat = Pose { scale: Vector3::new(1.0, 0.0, 1.0), ..Pose::IDENTITY };
    assert_eq!(mesh_movement(Quaternion::IDENTITY, &flat, &Pose::IDENTITY), None);
}

#[test]
fn geometry_is_exchanged() {
    let mut mesh = Mesh { bone_indices: vec![1], vertices: vec![Vertex::default()], ..Mesh::default() };
    let before = mesh.clone();
    let geometry = MeshGeometry {
        bone_indices: vec![4, 5],
        vertices: vec![Vertex::default(); 3],
        face_sets: vec![FaceSet::default()],
        vertex_buffers: vec![VertexBuffer::default()],
        bounding_box: Some(BoundingBoxes::default()),
    };
    let mut other = geometry.clone();
    other.swap(&mut mesh);
    assert_eq!((mesh.vertices.len(), mesh.node_index, &mesh.bounding_box), (3, -1, &geometry.bounding_box));
    other.swap(&mut mesh);
    assert_eq!((mesh, other), (before, geometry));
}

#[test]
fn vertices_with_bone_indices_do_not_use_the_normal() {
    use sb_assets::flver::LayoutSemantic::{BoneIndices, Normal};
    let layout = |r#type, semantic| BufferLayout(vec![LayoutMember::new(r#type, semantic, 0)]);
    let buffer_layouts = vec![layout(LayoutType::Byte4E, Normal), layout(LayoutType::UByte4, BoneIndices)];
    let flver = Flver2 { buffer_layouts, ..Flver2::default() };
    let mesh = |layouts: &[i32]| {
        let buffer = |&layout_index: &i32| VertexBuffer { layout_index, ..VertexBuffer::default() };
        Mesh { vertex_buffers: layouts.iter().map(buffer).collect(), ..Mesh::default() }
    };
    assert_eq!([&[0][..], &[0, 1], &[-1, 2]].map(|l| uses_normal_w(&flver, &mesh(l))), [true, false, false]);
    assert_eq!([&[0][..], &[0, 1], &[-1, 2]].map(|l| uses_bone_indices(&flver, &mesh(l))), [false, true, false]);
}

/// In C# such vertices land anywhere, often millions away, as the inverse is made of what rounding leaves of a
/// determinant of zero.
#[test]
fn vertices_in_a_turned_flat_bone_stay_near() {
    let flat = Node { scale: Vector3::new(1.0, 0.0, 1.0), rotation: Vector3::new(0.3, 0.2, 0.1), ..Node::default() };
    let movement = Matrix4x4::from_translation(Vector3::ONE);
    for i in 0..50 {
        let turned = Node { parent_index: 0, rotation: Vector3::new(i as f32 * 0.1, 0.4, 0.9), ..Node::default() };
        let vertex = Vertex { position: Vector3::new(1.0, 2.0, 3.0), ..Vertex::default() };
        let mesh = Mesh { node_index: 1, vertices: vec![vertex], ..Mesh::default() };
        let mut flver = Flver2 { nodes: vec![flat.clone(), turned], meshes: vec![mesh], ..Flver2::default() };
        apply(&mut flver, &[0], &movement, ProjectType::ER);
        assert_eq!(flver.meshes[0].vertices[0].position, Vector3::new(2.0, 3.0, 4.0), "{i}");

        flver.nodes.push(Node { parent_index: 1, ..Node::default() });
        let to = Pose { position: Vector3::ONE, ..Pose::IDENTITY };
        let dragged = Placed::Node(2).dragged(&flver, Quaternion::IDENTITY, &Pose::IDENTITY, &to).unwrap();
        assert!(dragged.position.length() < 2.0, "{i}: {dragged:?}");
    }
}
