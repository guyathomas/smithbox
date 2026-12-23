//! Compares the layers with those of the C# program (tauri/parity-app, HavokPoseLayers), and tries graphs that would go
//! on for ever.

use sb_clip::pose_layers::{BehaviorLayer, BehaviorLayerPlan, BehaviorPoseGraph, VariableOverrides};
use sb_havok::{
    profile, HavokDocument, HavokFileInfo, HavokProfile, HavokSource, ObjectGraph, ObjectId, Record, Value,
};
use serde_json::Value as Json;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn fixture(name: &str) -> Vec<u8> {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests/fixtures/pose_layers", name].iter().collect();
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn number(json: &Json) -> f32 {
    json.as_f64().map_or_else(|| json.as_str().unwrap().parse().unwrap(), |number| number as f32)
}

fn overrides(json: &Json) -> VariableOverrides {
    let mut overrides = VariableOverrides::default();
    for (name, value) in json.as_object().unwrap() {
        overrides.set(name, number(value));
    }
    overrides
}

/// Compares every bit, but takes all NaNs for the same.
fn same(ours: f32, json: &Json) -> bool {
    let theirs = number(json);
    ours.to_bits() == theirs.to_bits() || ours.is_nan() && theirs.is_nan()
}

fn assert_plan(plan: Option<BehaviorLayerPlan>, json: &Json, what: &str) {
    let Some(plan) = plan else { return assert!(json.is_null(), "{what} has no layers") };
    assert_eq!(plan.path, json["Path"].as_str().unwrap_or_else(|| panic!("{what} has layers")), "{what}");
    let names: Vec<_> = plan.layers.iter().map(|layer| (&*layer.animation_name, &*layer.label)).collect();
    let layers = json["Layers"].as_array().unwrap();
    let expected: Vec<_> = (layers.iter())
        .map(|layer| (layer["AnimationName"].as_str().unwrap(), layer["Label"].as_str().unwrap()))
        .collect();
    assert_eq!(names, expected, "{what}");
    for (layer, json) in plan.layers.iter().zip(layers) {
        let mask = match (&layer.bone_weights, json["BoneWeights"].as_array()) {
            (Some(mask), Some(json)) => mask.len() == json.len() && mask.iter().zip(json).all(|(a, b)| same(*a, b)),
            (mask, json) => mask.is_none() && json.is_none(),
        };
        let equal = mask
            && same(layer.weight, &json["Weight"])
            && same(layer.blend_divisor, &json["BlendDivisor"])
            && same(layer.effective_weight(false), &json["NotAdditive"])
            && same(layer.effective_weight(true), &json["Weight"])
            && layer.underlay == json["Underlay"]
            && layer.looping == json["Looping"];
        assert!(equal, "{what}: {layer:?} should be {json}");
    }
    let variables = json["Variables"].as_array().unwrap();
    let equal = |((name, value), json): (&(Arc<str>, f32), &Json)| {
        **name == *json[0].as_str().unwrap() && same(*value, &json[1])
    };
    assert!(
        plan.variables.len() == variables.len() && plan.variables.iter().zip(variables).all(equal),
        "{what}: {:?} should be {variables:?}",
        plan.variables
    );
}

fn matches_csharp(name: &str) {
    let json: Json = serde_json::from_slice(&fixture(&format!("{name}.json"))).unwrap();
    let game = HavokProfile::from_game(json["Game"].as_str().unwrap()).unwrap();
    let document = HavokDocument::read(&fixture(&format!("{name}.hkx")), game, None).unwrap();
    let graph = BehaviorPoseGraph::new(&document, name);
    assert_eq!(graph.file_name(), name);
    for case in json["Cases"].as_array().unwrap() {
        let animation = case["Animation"].as_str().unwrap();
        let what = format!("{name}: {animation} with {}", case["Overrides"]);
        assert_eq!(graph.plays(animation), case["Plays"], "{what}");
        let plan = graph.build(animation, &overrides(&case["Overrides"]));
        if case["Plan"] == "fails" {
            // The C# program needs a name for each entry of a list, and has none for null
            assert!(plan.is_some(), "{what}");
        } else {
            assert_plan(plan, &case["Plan"], &what);
        }
    }
}

macro_rules! matches_csharp {
    ($($name:ident)*) => {
        $(#[test]
        fn $name() {
            matches_csharp(stringify!($name));
        })*
    };
}

matches_csharp!(bb ds3 sdt er nr db_nt deep cycle spread bindings);

/// A document made in memory, whose root generator is an object that the function adds.
fn document(make: impl FnOnce(&mut ObjectGraph) -> ObjectId) -> HavokDocument {
    let mut objects = ObjectGraph::new(profile::ER.registry());
    let graph = objects.create("hkbBehaviorGraph").unwrap();
    let root = make(&mut objects);
    objects[graph].set("rootGenerator", root).unwrap();
    let info = HavokFileInfo::default();
    HavokDocument {
        profile: &profile::ER,
        info,
        objects,
        root: graph,
        compendium: None,
        source: HavokSource::Tagfile(None),
    }
}

fn add(objects: &mut ObjectGraph, class: &str, fields: Vec<(&str, Value)>) -> ObjectId {
    let id = objects.create(class).unwrap();
    for (field, value) in fields {
        objects[id].set(field, value).unwrap();
    }
    id
}

fn clip(objects: &mut ObjectGraph, animation: &str) -> ObjectId {
    add(objects, "hkbClipGenerator", vec![("name", animation.into()), ("animationName", animation.into())])
}

fn blender(objects: &mut ObjectGraph, children: &[ObjectId], mask: Option<ObjectId>) -> ObjectId {
    let child = |generator: &ObjectId| {
        let fields = vec![("generator", (*generator).into()), ("weight", 1f32.into()), ("boneWeights", mask.into())];
        Value::from(add(objects, "hkbBlenderGeneratorChild", fields))
    };
    let children: Vec<Value> = children.iter().map(child).collect();
    add(objects, "hkbBlenderGenerator", vec![("name", "Blender".into()), ("children", children.into())])
}

fn names(layers: &[BehaviorLayer]) -> Vec<&str> {
    layers.iter().map(|layer| &*layer.animation_name).collect()
}

#[test]
fn null_entries_are_skipped() {
    for game in ["ds3", "er"] {
        let document =
            HavokDocument::read(&fixture(&format!("{game}.hkx")), HavokProfile::from_game(game).unwrap(), None);
        let graph = BehaviorPoseGraph::new(&document.unwrap(), game);
        let plan = graph.build("a000_001000", &VariableOverrides::default()).unwrap();
        let labels: Vec<_> = plan.layers.iter().map(|layer| &*layer.label).collect();
        assert_eq!(labels, ["Layers › One", "Children › Two"]);
    }
}

#[test]
fn variables_are_found_in_any_case() {
    let document = HavokDocument::read(&fixture("er.hkx"), &profile::ER, None).unwrap();
    let graph = BehaviorPoseGraph::new(&document, "er.hkx");
    let weight = |overrides: &VariableOverrides| {
        let plan = graph.build("a000_000200", overrides).unwrap();
        plan.layers.iter().find(|layer| &*layer.animation_name == "a000_000201").map(|layer| layer.weight)
    };
    let mut overrides = VariableOverrides::default();
    let initial = weight(&overrides);
    overrides.set("bLEND", 0.5);
    overrides.set("Blend", 0.75);
    assert_eq!(weight(&overrides), Some(0.75));
    overrides.clear();
    assert!(overrides.is_empty());
    assert_eq!(weight(&overrides), initial);
}

/// Each blender plays the next one twice: 2 to the power of 45 times what is at the end.
fn shared(end: impl FnOnce(&mut ObjectGraph) -> ObjectId, mask: usize) -> BehaviorLayerPlan {
    let document = document(|objects| {
        let mask = add(objects, "hkbBoneWeightArray", vec![("boneWeights", vec![1f32; mask].into())]);
        let mut shared = end(objects);
        for _ in 0..45 {
            shared = blender(objects, &[shared, shared], Some(mask));
        }
        let main = clip(objects, "a000_000000");
        blender(objects, &[main, shared], None)
    });
    BehaviorPoseGraph::new(&document, "").build("a000_000000", &VariableOverrides::default()).unwrap()
}

#[test]
fn shared_children_end() {
    let plan = shared(|objects| clip(objects, "a000_000001"), 0);
    assert!((10_000..1_000_000).contains(&plan.layers.len()), "{} layers", plan.layers.len());

    let plan = shared(|objects| clip(objects, "a000_000001"), 100_000);
    let weights: usize = plan.layers.iter().map(|layer| layer.bone_weights.as_ref().map_or(0, |mask| mask.len())).sum();
    assert!(!plan.layers.is_empty() && weights <= 1 << 24, "{} layers, {weights} bone weights", plan.layers.len());
}

/// Lists that are looked through again and again, without a layer in them.
#[test]
fn long_lists_end() {
    let nulls = || -> Value { vec![Value::Pointer(None); 1_000_000].into() };
    for (class, field) in [
        ("hkbLayerGenerator", "layers"),
        ("hkbBlenderGenerator", "children"),
        ("hkbStateMachine", "states"),
        ("CustomManualSelectorGenerator", "generators"),
    ] {
        let start = Instant::now();
        assert_eq!(shared(|objects| add(objects, class, vec![(field, nulls())]), 0).layers, []);
        assert!(start.elapsed() < Duration::from_secs(20), "{class} takes {:?}", start.elapsed());
    }
}

/// Whether a graph and the plan of a000_000000 are ready soon.
fn ends(document: &HavokDocument) -> BehaviorLayerPlan {
    let start = Instant::now();
    let plan = BehaviorPoseGraph::new(document, "").build("a000_000000", &VariableOverrides::default()).unwrap();
    assert!(start.elapsed() < Duration::from_secs(20), "takes {:?}", start.elapsed());
    plan
}

/// One child many times, whose long name goes into each label: beside the path, and just beyond the greatest depth.
#[test]
fn long_names_end() {
    for depth in [0, 95] {
        let document = document(|objects| {
            let long = clip(objects, &"x".repeat(4 << 20));
            let child =
                add(objects, "hkbBlenderGeneratorChild", vec![("generator", long.into()), ("weight", 1f32.into())]);
            let mut children = vec![Value::from(child); 200_000];
            if depth == 0 {
                let main = clip(objects, "a000_000000");
                children.push(add(objects, "hkbBlenderGeneratorChild", vec![("generator", main.into())]).into());
                return add(objects, "hkbBlenderGenerator", vec![("children", children.into())]);
            }
            let mut below = add(objects, "hkbBlenderGenerator", vec![("children", children.into())]);
            for _ in 0..depth {
                below = add(objects, "hkbScriptGenerator", vec![("child", below.into())]);
            }
            let main = clip(objects, "a000_000000");
            blender(objects, &[main, below], None)
        });
        assert_eq!(ends(&document).layers.is_empty(), depth > 0);
    }
}

/// Every node is bound with the same long list, in which nothing is for it.
#[test]
fn shared_bindings_end() {
    let document = document(|objects| {
        let bindings = vec![objects.new_record("hkbVariableBindingSet::Binding").unwrap(); 200_000];
        let set = add(objects, "hkbVariableBindingSet", vec![("bindings", bindings.into())]);
        let main = clip(objects, "a000_000000");
        let blender = blender(objects, &[main; 30_000], None);
        let children: Vec<_> = objects.objects_of("hkbBlenderGeneratorChild").map(|(id, _)| id).collect();
        for child in children {
            objects[child].set("variableBindingSet", set).unwrap();
        }
        blender
    });
    assert_eq!(ends(&document).layers.len(), 30_000 - 1);
}

/// More layers than any character has, which must all be there.
#[test]
fn wide_blenders_are_whole() {
    let animations: Vec<String> = (0..20_000).map(|i| format!("a000_{i:06}")).collect();
    let document = document(|objects| {
        let clips: Vec<_> = animations.iter().map(|name| clip(objects, name)).collect();
        blender(objects, &clips, None)
    });
    let graph = BehaviorPoseGraph::new(&document, "");
    let plan = graph.build("a000_000000", &VariableOverrides::default()).unwrap();
    assert_eq!(names(&plan.layers), &animations[1..]);
}

#[test]
fn files_without_a_graph_play_nothing() {
    let mut objects = ObjectGraph::new(profile::DS1.registry());
    let root = objects.create("hkRootLevelContainer").unwrap();
    let info = HavokFileInfo::default();
    let source = HavokSource::Packfile(None);
    let document = HavokDocument { profile: &profile::DS1, info, objects, root, compendium: None, source };
    let graph = BehaviorPoseGraph::new(&document, "");
    assert!(!graph.plays("a000_000000"));
    assert_eq!(graph.build("a000_000000", &VariableOverrides::default()), None);
}

/// Objects that don't exist or are of the wrong class, which only an edited document can have.
#[test]
fn stale_pointers_are_ignored() {
    let mut document = document(|objects| {
        let main = clip(objects, "a000_000000");
        let other = clip(objects, "a000_000001");
        blender(objects, &[main, other], None)
    });
    let ids: Vec<ObjectId> = document.objects.iter().map(|(id, _)| id).collect();
    for wrong in [ObjectId(1_000_000), ids[0], ids[1], ids[2]] {
        for id in &ids {
            let object = document.objects[*id].clone();
            document.objects[*id].visit_pointers_mut(&mut |pointer| *pointer = Some(wrong));
            let graph = BehaviorPoseGraph::new(&document, "");
            graph.build("a000_000000", &VariableOverrides::default());
            graph.build("a000_000001", &VariableOverrides::default());
            document.objects[*id] = object;
        }
    }
}

/// Changes words of the files. What can still be read is a graph whose pointers and numbers are mixed up.
#[test]
fn damaged_files_dont_panic() {
    let mut state = 1u64;
    let mut random = |below: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as usize % below
    };
    let mut readable = 0;
    for (name, game) in [("ds3", &profile::DS3), ("er", &profile::ER)] {
        let data = fixture(&format!("{name}.hkx"));
        for _ in 0..150 {
            let mut damaged = data.clone();
            for _ in 0..3 {
                let (from, to) = (random(data.len() / 4) * 4, random(data.len() / 4) * 4);
                damaged.copy_within(from..from + 4, to);
            }
            let Ok(document) = HavokDocument::read(&damaged, game, None) else { continue };
            readable += 1;
            let graph = BehaviorPoseGraph::new(&document, name);
            for (_, clip) in document.objects.objects_of("hkbClipGenerator") {
                let animation = Record::str(clip, "animationName").unwrap().unwrap_or_default();
                graph.build(animation, &VariableOverrides::default());
            }
        }
    }
    assert!(readable > 50, "only {readable} files could be read");
}
