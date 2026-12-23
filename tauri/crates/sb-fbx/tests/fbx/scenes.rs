//! Scenes and takes sampled from them.

use crate::common::{assert_same_text, bytes, has_same_math, hash, text};
use crate::dump;
use sb_fbx::interchange::InterchangeHandedness;
use sb_fbx::{
    is_leaf_bone, normalise_name, root_motion_candidates, FbxCurve, FbxDocument, FbxImportSettings, FbxImportedTake,
    FbxKey, FbxNode, FbxScene, FLOATS_NODE, ROOT_MOTION_NODE, TICKS_PER_SECOND,
};

pub const UNREADABLE: &str = "can't be read\n";

/// All that a file is read as, as the generator writes it.
pub fn scene_text(bytes: &[u8]) -> String {
    let Ok(scene) = FbxScene::from_bytes(bytes) else {
        return UNREADABLE.to_owned();
    };
    let mut text = dump::scene(&scene);
    let candidates = root_motion_candidates(&scene);
    for (i, frame_rate) in [30.0, 24.0, 60.0, 29.97].into_iter().enumerate() {
        let take = if i == 3 {
            Some("no such take".to_owned())
        } else {
            scene.stacks.get(i % scene.stacks.len().max(1)).map(|s| s.name.clone())
        };
        let root_motion_node = match i {
            0 => Some(ROOT_MOTION_NODE.to_owned()),
            1 => candidates.last().cloned(),
            2 => None,
            _ => Some(String::new()),
        };
        let handedness = if i % 2 == 0 { InterchangeHandedness::FlipZ } else { InterchangeHandedness::FlipX };
        let stack = scene.stacks.iter().find(|s| Some(&s.name) == take.as_ref()).or(scene.stacks.first());
        let ticks = (TICKS_PER_SECOND as f64 / frame_rate).round_ties_even();
        let frames = stack.map_or(1.0, |s| (s.stop as f64 - s.start as f64) / ticks);
        text += &format!("sample {i}\n");
        if frames > 3000.0 && frames < 3e9 {
            text += "too long\n";
        } else {
            let settings = FbxImportSettings { handedness, take, frame_rate, root_motion_node };
            text += &dump::take(&FbxImportedTake::sample(&scene, &settings).unwrap());
        }
    }
    text
}

#[test]
fn scenes_and_takes_are_the_same() {
    for line in text("scenes/hashes.txt").lines() {
        let (name, expected) = line.split_once(' ').unwrap();
        let actual = scene_text(&bytes(&format!("scenes/{name}.fbx")));
        if !name.starts_with("random") || name < "random12" {
            assert_same_text(name, &actual, &text(&format!("scenes/{name}.txt")));
        }
        if has_same_math() {
            assert_eq!(hash(actual.as_bytes()), expected, "{name}");
        }
    }
}

#[test]
fn names_are_normalised() {
    for (name, expected) in [
        ("Hips", "Hips"),
        ("mixamorig:Hips", "Hips"),
        ("a:b|c:d", "d"),
        ("Armature|Arm.L.001", "Arm.L"),
        ("ends:", "ends:"),
        ("Arm.0012", "Arm.0012"),
        ("Arm.12", "Arm.12"),
        ("Arm_001", "Arm_001"),
        (".001", ""),
        ("é001", "é001"),
        ("éé.1é", "éé.1é"),
        ("", ""),
    ] {
        assert_eq!(normalise_name(name), expected);
    }
}

#[test]
fn leaf_bones_are_known_by_their_name() {
    let names = ["Hand_end", "Hand_END", "_end", "Hand_end.001", "end", "Hand_ends", "é_end", "ä"];
    assert_eq!(names.map(is_leaf_bone), [true, true, true, false, false, false, true, false]);
}

#[test]
fn curves_of_constant_keys_hold_their_value() {
    let key = |time, value, flags| FbxKey { time, value, flags, right_slope: 0.0, next_left_slope: 0.0 };
    let curve = FbxCurve {
        default: 5.0,
        keys: vec![key(0, 1.0, 0x2), key(10, 2.0, 0x102), key(20, 4.0, 0x4), key(30, 8.0, 0)],
    };
    let values: Vec<f64> = [-5, 0, 9, 10, 11, 20, 25, 30, 40].map(|t| curve.evaluate(t)).to_vec();
    assert_eq!(values, [1.0, 1.0, 1.0, 2.0, 4.0, 4.0, 6.0, 8.0, 8.0]);
    assert_eq!(FbxCurve { default: 5.0, keys: vec![] }.evaluate(3), 5.0);
}

fn document_with(objects: Vec<FbxNode>, connections: &[(i64, i64)]) -> FbxDocument {
    let connect = |&(child, parent)| FbxNode::new("C").with("OO").with(child).with(parent);
    let connections = FbxNode { children: connections.iter().map(connect).collect(), ..FbxNode::new("Connections") };
    let objects = FbxNode { children: objects, ..FbxNode::new("Objects") };
    FbxDocument { nodes: vec![objects, connections], ..FbxDocument::default() }
}

fn scene_with(objects: Vec<FbxNode>, connections: &[(i64, i64)]) -> sb_io::Result<FbxScene> {
    FbxScene::read(&document_with(objects, connections))
}

fn model(id: i64, name: &str) -> FbxNode {
    FbxNode::new("Model").with(id).with(name).with("LimbNode")
}

fn stack(id: i64, name: &str) -> FbxNode {
    FbxNode::new("AnimationStack").with(id).with(name)
}

fn layer(id: i64) -> FbxNode {
    FbxNode::new("AnimationLayer").with(id)
}

fn curve_node(id: i64, x: f64) -> FbxNode {
    let mut node = FbxNode::new("AnimationCurveNode").with(id);
    let start = FbxNode::new("P").with("d|X").with("Number").with("").with("A").with(x);
    node.add(FbxNode::new("Properties70")).add(start);
    node
}

/// Lets a curve node drive a property of the model 1.
fn drive(document: &mut FbxDocument, curve_node: i64, property: &str) {
    document.nodes[1].add(FbxNode::new("C").with("OP").with(curve_node).with(1i64).with(property));
}

/// Each has the curve nodes of the layer, and only the second has one more on a layer that is ignored.
#[test]
fn takes_can_share_a_layer() {
    let objects = vec![
        model(1, "joint"),
        stack(10, "first"),
        stack(11, "second"),
        layer(20),
        layer(21),
        curve_node(30, 0.0),
        curve_node(31, 0.0),
    ];
    let mut document = document_with(objects, &[(20, 10), (20, 11), (21, 11), (30, 20), (31, 21), (31, 21)]);
    drive(&mut document, 30, "Lcl Rotation");
    drive(&mut document, 31, "Lcl Translation");
    let scene = FbxScene::read(&document).unwrap();
    let stacks = scene.stacks.iter();
    let actual: Vec<_> =
        stacks.map(|s| (s.animated_properties(0).collect::<Vec<_>>(), s.curve_nodes_on_other_layers)).collect();
    assert_eq!(actual, [(vec!["Lcl Rotation"], 0), (vec!["Lcl Rotation"], 1)]);
}

/// The order of the objects decides, not that of the connections.
#[test]
fn the_last_curve_node_of_a_property_counts() {
    let objects = vec![model(1, "joint"), stack(10, "take"), layer(20), curve_node(30, 1.0), curve_node(31, 2.0)];
    let mut document = document_with(objects, &[(20, 10), (31, 20), (30, 20)]);
    drive(&mut document, 31, "Lcl Translation");
    drive(&mut document, 30, "Lcl Translation");
    let scene = FbxScene::read(&document).unwrap();
    assert_eq!(scene.world_at(scene.stacks.first(), 0)[0].rows[3][0], 2.0);
}

#[test]
fn the_first_of_two_takes_with_one_id_has_the_layers() {
    let objects = vec![model(1, "joint"), stack(10, "first"), stack(10, "second"), layer(20), curve_node(30, 0.0)];
    let mut document = document_with(objects, &[(20, 10), (30, 20)]);
    drive(&mut document, 30, "Lcl Rotation");
    let scene = FbxScene::read(&document).unwrap();
    let is_animated: Vec<bool> = scene.stacks.iter().map(|stack| stack.animates_transform_of(0)).collect();
    assert_eq!(is_animated, [true, false]);
}

#[test]
fn versions_before_7_are_not_supported() {
    let read = |version| FbxScene::read(&FbxDocument { version, ..document_with(vec![], &[]) });
    assert!(read(7000).is_ok());
    let error = read(6999).unwrap_err().to_string();
    assert!(error.contains("FBX 6.9 files aren't supported"), "{error}");
}

/// C# runs out of stack for these.
#[test]
fn models_in_a_circle_are_an_error() {
    let models = || (1..5).map(|id| model(id, "joint")).collect();
    assert!(scene_with(models(), &[(1, 2), (2, 3), (3, 4)]).is_ok());
    assert!(scene_with(models(), &[(1, 2), (2, 3), (3, 1)]).is_err());
    assert!(scene_with(models(), &[(1, 2), (2, 1)]).is_err());
    // To itself doesn't count, nor does a second parent
    assert!(scene_with(models(), &[(1, 1), (1, 2), (2, 3), (1, 3)]).is_ok());
}

#[test]
fn deep_hierarchies_are_read() {
    let count = 20_000;
    let models = (0..count).map(|id| model(id, &format!("joint {id}"))).collect();
    let connections: Vec<(i64, i64)> = (1..count).map(|id| (id - 1, id)).collect();
    let scene = scene_with(models, &connections).unwrap();
    let take = FbxImportedTake::sample(&scene, &FbxImportSettings::default()).unwrap();
    assert_eq!((take.joints.len(), take.joints[0].parent), (count as usize, None));
    assert!((1..take.joints.len()).all(|joint| take.joints[joint].parent == Some(joint - 1)));
}

/// Numbers are read whether they are animated or not, and only the first of each.
#[test]
fn float_tracks_are_properties_with_a_number() {
    let property = |name: &str, kind: &str| FbxNode::new("P").with(name).with(kind).with("").with("");
    let mut floats = model(2, FLOATS_NODE);
    floats.add(FbxNode::new("Properties70")).children = vec![
        property("two", "Number").with(1.5).with(2.5),
        property("none", "Number"),
        property("vector", "Vector3D").with(1.0).with(2.0).with(3.0),
    ];
    let scene = scene_with(vec![model(1, "joint"), floats], &[]).unwrap();
    let take = FbxImportedTake::sample(&scene, &FbxImportSettings::default()).unwrap();
    assert_eq!(take.floats, [("two".to_owned(), vec![1.5]), ("none".to_owned(), vec![0.0])].into());
}

/// A time span is only a number in the file, which may ask for more frames than there is memory for.
#[test]
fn endless_takes_are_an_error() {
    let take = |seconds: f64, properties: usize| {
        let mut stack = FbxNode::new("AnimationStack").with(10i64).with("Take").with("");
        let property = |name: &str, kind: &str| FbxNode::new("P").with(name).with(kind).with("").with("");
        let stop = property("LocalStop", "KTime").with(TICKS_PER_SECOND as f64 * seconds);
        stack.add(FbxNode::new("Properties70")).children = vec![stop];
        let mut floats = model(2, FLOATS_NODE);
        floats.add(FbxNode::new("Properties70")).children =
            (0..properties).map(|i| property(&i.to_string(), "Number").with(1.0)).collect();
        let scene = scene_with(vec![model(1, "joint"), floats, stack], &[]).unwrap();
        FbxImportedTake::sample(&scene, &FbxImportSettings::default()).map(|take| take.frame_count)
    };
    assert_eq!(take(10.0, 3).unwrap(), 301);
    assert!(take(1e6, 0).is_err());
    assert!(take(1000.0, 1000).is_err());
    // As in C#, a length that an i32 can't hold is no length
    assert_eq!(take(1e9, 0).unwrap(), 1);
}
