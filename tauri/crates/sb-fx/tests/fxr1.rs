//! Compares with fixtures written by the C# library (tauri/parity).

use sb_fx::fxr1::*;
use sb_io::SoulsFile;
use serde_json::Value;
use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fxr1").join(name)
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn read(name: &str) -> Fxr1 {
    Fxr1::from_bytes(&fixture(&format!("{name}.bin"))).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The names of the fixtures with values.
fn names() -> Vec<String> {
    let files = std::fs::read_dir(path("")).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<String> = files.filter_map(|name| name.strip_suffix(".json").map(String::from)).collect();
    names.sort();
    assert!(names.len() > 40);
    names
}

fn hash(data: &[u8]) -> String {
    format!("{:08X}", data.iter().fold(2166136261u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(16777619)))
}

fn assert_bytes(name: &str, expected: &[u8], actual: &[u8]) {
    if expected != actual {
        let first = expected.iter().zip(actual).position(|(a, b)| a != b);
        panic!("{name}: {} bytes in C#, {} here; first difference at {first:X?}", expected.len(), actual.len());
    }
}

fn normalize(key: &str) -> String {
    key.replace('_', "").to_lowercase()
}

/// Lists the differences between two JSON values. Names only differ in case and underscores.
fn compare(expected: &Value, actual: &Value, path: &str, differences: &mut Vec<String>) {
    match (expected, actual) {
        (Value::Object(expected), Value::Object(actual)) => {
            for (key, value) in expected {
                match actual.iter().find(|(name, _)| normalize(name) == normalize(key)) {
                    Some((_, actual)) => compare(value, actual, &format!("{path}.{key}"), differences),
                    None => differences.push(format!("{path}.{key}: only in C#")),
                }
            }
            for key in actual.keys().filter(|key| !expected.keys().any(|name| normalize(name) == normalize(key))) {
                differences.push(format!("{path}.{key}: not in C#"));
            }
        }
        (Value::Array(expected), Value::Array(actual)) if expected.len() == actual.len() => {
            for (i, (expected, actual)) in expected.iter().zip(actual).enumerate() {
                compare(expected, actual, &format!("{path}[{i}]"), differences);
            }
        }
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            if a.as_f64().map(|v| v as f32) != b.as_f64().map(|v| v as f32) {
                differences.push(format!("{path}: {a} in C#, {b} here"));
            }
        }
        _ if expected != actual => differences.push(format!("{path}: {expected} in C#, {actual} here")),
        _ => (),
    }
}

/// What C# has for a file. The values of a big-endian one are in its little-endian twin's.
fn expected(name: &str) -> Value {
    let mut expected: Value = serde_json::from_slice(&fixture(&format!("{name}.json"))).unwrap();
    if let Some(twin) = expected["value"].as_str() {
        expected["value"] = self::expected(twin)["value"].take();
        expected["value"]["BigEndian"] = true.into();
    }
    expected
}

#[test]
fn files_have_the_same_values() {
    for name in names() {
        let expected = expected(&name);
        let file = read(&name);
        // C# has none for files it reads something twice in
        if !expected["value"].is_null() {
            let mut differences = Vec::new();
            compare(&expected["value"], &serde_json::to_value(&file).unwrap(), "", &mut differences);
            assert!(differences.is_empty(), "{name}: {:#?}", &differences[..differences.len().min(20)]);
        }
        assert_eq!(Fxr1::is(&fixture(&format!("{name}.bin"))), expected["matches"], "{name}");
        assert_eq!(serde_json::from_value::<Fxr1>(serde_json::to_value(&file).unwrap()).unwrap(), file, "{name}");
    }
}

#[test]
fn files_are_written_the_same() {
    let files = std::fs::read_dir(path("")).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let names: BTreeSet<String> = files.filter_map(|name| name.strip_suffix(".bin").map(String::from)).collect();
    for name in names {
        // Where C# writes something else than what it read
        let written = format!("{name}.written");
        let expected = fixture(&if path(&written).exists() { written } else { format!("{name}.bin") });
        assert_bytes(&name, &expected, &read(&name).to_bytes().unwrap_or_else(|e| panic!("{name}: {e}")));
    }
}

#[test]
fn changed_files_are_written_the_same() {
    fn states(file: &mut Fxr1) -> impl Iterator<Item = &mut State> {
        file.states.iter_mut().map(|(_, state)| state)
    }
    type Change = fn(&mut Fxr1);
    let changes: [(&str, Change); 7] = [
        ("big_endian", |file| file.big_endian ^= true),
        ("wide", |file| file.wide ^= true),
        ("version", |file| file.version = 3 - file.version),
        ("unpacked", |file| file.containers.iter_mut().for_each(|(_, container)| container.v2_packed_read = -1)),
        ("no_garbage", |file| file.garbage.clear()),
        ("first_state", |file| {
            states(file).filter(|state| !state.transitions.is_empty()).for_each(|state| {
                state.transitions.remove(0);
            })
        }),
        ("action_types", |file| {
            file.actions.iter_mut().for_each(|(_, a)| a.action_type = if a.action_type == 27 { 1 } else { 27 });
        }),
    ];
    let mut wrong = Vec::new();
    for name in names() {
        let expected = &expected(&name)["changed"];
        assert_eq!(expected.as_object().unwrap().len(), changes.len());
        for (change, apply) in changes {
            let mut file = read(&name);
            apply(&mut file);
            let actual = file.to_bytes().map_or_else(|_| "unwritable".to_owned(), |data| hash(&data));
            if expected[change] != actual {
                wrong.push(format!("{name} {change}: {} in C#, {actual} here", expected[change]));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The fixtures must have every type of object, for each version and size of values.
#[test]
fn fixtures_have_every_type() {
    for layout in ["ds1", "ds1_be", "ds1r", "ds1r_be", "bb", "bb_narrow"] {
        let node_types: BTreeSet<i32> =
            read(&format!("{layout}_nodes")).nodes.iter().map(|(_, node)| node.type_id()).collect();
        // The rest are ids the format doesn't have, and the root of several effects
        assert!(node_types.contains(&133) && node_types.len() >= 68, "{layout}: {}", node_types.len());
        if layout.starts_with("ds1") {
            let file = read(&format!("{layout}_actions"));
            let data: BTreeSet<i32> = file.action_data.iter().map(|(_, data)| data.data.type_id()).collect();
            assert_eq!(data.len(), 19, "{layout}");
            let modifiers: BTreeSet<i32> = file.modifiers.iter().map(|(_, modifier)| modifier.type_id()).collect();
            assert_eq!(modifiers, (0..8).collect(), "{layout}");
        }
    }
}

#[test]
fn walk_finds_every_object_once() {
    let file = read("ds1r_graph2");
    let objects = file.walk(ObjectId::Node(file.root.unwrap()));
    let count = file.nodes.len()
        + file.containers.len()
        + file.states.len()
        + file.transitions.len()
        + file.actions.len()
        + file.action_data.len()
        + file.modifiers.len();
    assert_eq!(objects.len(), count);
    assert_eq!(objects.iter().collect::<HashSet<_>>().len(), count);
}

/// Each object leads to the next, for much longer than a recursive function could follow.
#[test]
fn long_chains_can_be_read_and_written() {
    let mut file = Fxr1::default();
    let mut node = file.nodes.push(Node::IntNode { value: 1 });
    for _ in 0..50_000 {
        node = file.nodes.push(Node::NodeNode128 { node: Some(node) });
    }
    let mut state = None;
    for _ in 0..50_000 {
        let transition = file.transitions.push(Transition { target_state: state, evaluator_node: Some(node) });
        state = Some(file.states.push(State { transitions: vec![transition], actions: Vec::new() }));
    }
    let container1 = file.containers.push(Container { nodes: vec![Some(node)], ..Container::default() });
    let container2 = file.containers.push(Container::default());
    let states = file.states.iter().map(|(id, _)| id).collect();
    file.root = Some(file.nodes.push(Node::EffectCreateNode133 {
        effect_id: 1,
        v2_unk10: 0,
        v2_unk18: 0,
        v2_unk20: 0,
        unk: 0,
        container1,
        container2: Some(container2),
        states,
        v2_node: None,
    }));
    let data = file.to_bytes().unwrap();
    let read = Fxr1::from_bytes(&data).unwrap();
    assert_eq!((read.nodes.len(), read.states.len()), (50_002, 50_000));
    assert_eq!(read.to_bytes().unwrap(), data);
}

#[test]
fn effects_that_cannot_be_written_fail() {
    let file = read("ds1_graph0");
    let state =
        *file.walk(ObjectId::Node(file.root.unwrap())).iter().find(|id| matches!(id, ObjectId::State(_))).unwrap();

    let mut missing_object = file.clone();
    missing_object.root = Some(NodeId::new(u32::MAX));
    assert!(missing_object.to_bytes().is_err());

    // The state a transition leads to isn't one of the effect's
    let mut missing_state = file.clone();
    let other = missing_state.states.push(State::default());
    let transition = missing_state.transitions.push(Transition { target_state: Some(other), evaluator_node: None });
    let ObjectId::State(id) = state else { unreachable!() };
    missing_state.states[id].transitions.push(transition);
    assert!(missing_state.to_bytes().is_err());
    missing_state.transitions[transition].target_state = Some(id);
    assert!(missing_state.to_bytes().is_ok());
}

#[test]
fn effects_that_refer_to_the_wrong_place_fail() {
    // Where the root of a DS1 effect has the offset of its states
    let data = fixture("ds1_small.bin");
    let states = i32::from_le_bytes(data[8..12].try_into().unwrap()) as usize + 0x58;
    let other_offset = |offset: i32| {
        let mut data = data.clone();
        data[states..states + 4].copy_from_slice(&offset.to_le_bytes());
        Fxr1::from_bytes(&data)
    };
    let offset = i32::from_le_bytes(data[states..states + 4].try_into().unwrap());
    assert_eq!(other_offset(offset).unwrap(), read("ds1_small"));
    assert!(other_offset(0).is_err());
    assert!(other_offset(states as i32 - 0x58).is_err());

    // A kind of record that isn't known, so neither is its size
    let mut data = fixture("bb_graph2.bin");
    let record = read("bb_graph2").records[RecordId::new(0)].data.clone();
    let at = data.windows(record.len()).position(|bytes| bytes == record).unwrap();
    data[at] = 2;
    assert!(Fxr1::from_bytes(&data).is_err());
}

/// The limits on overlapping objects must leave room for the smallest objects there are, however many.
#[test]
fn effects_of_many_small_objects_can_be_read_and_written() {
    type Fill = fn(&mut Fxr1, &mut Container, &mut Vec<StateId>);
    let fills: [Fill; 4] = [
        |file, _, states| {
            let transitions = (0..COUNT).map(|_| file.transitions.push(Transition::default())).collect();
            states.push(file.states.push(State { transitions, actions: Vec::new() }));
        },
        |file, _, states| states.extend((0..COUNT).map(|_| file.states.push(State::default()))),
        |file, _, states| {
            let mut action = |_| {
                let container = file.containers.push(Container::default());
                file.actions.push(Action { action_type: 1, container })
            };
            let actions = (0..COUNT).map(&mut action).collect();
            states.push(file.states.push(State { transitions: Vec::new(), actions }));
        },
        |file, container, _| {
            container.nodes = (0..COUNT).map(|_| Some(file.nodes.push(Node::EmptyNode112 {}))).collect();
        },
    ];
    const COUNT: usize = 20_000;
    for (i, fill) in fills.into_iter().enumerate() {
        for (version, wide) in [(1, false), (1, true), (2, true)] {
            let mut file = Fxr1 { version, wide, ..Fxr1::default() };
            let (mut container, mut states) = (Container::default(), Vec::new());
            fill(&mut file, &mut container, &mut states);
            let container1 = file.containers.push(container);
            let container2 = (version == 1).then(|| file.containers.push(Container::default()));
            file.root = Some(file.nodes.push(Node::EffectCreateNode133 {
                effect_id: 1,
                v2_unk10: 0,
                v2_unk18: 0,
                v2_unk20: 0,
                unk: 0,
                container1,
                container2,
                states,
                v2_node: None,
            }));
            let data = file.to_bytes().unwrap();
            let read = Fxr1::from_bytes(&data).unwrap_or_else(|e| panic!("{i} v{version} wide {wide}: {e}"));
            assert_eq!(read.to_bytes().unwrap(), data);
        }
    }
}

/// A container is written for each list of actions it is in, so this one would take 100 MB. The games have no such effects.
#[test]
fn effects_that_would_grow_out_of_hand_fail() {
    let mut file = Fxr1::default();
    let node = file.nodes.push(Node::IntNode { value: 1 });
    let empty = file.containers.push(Container::default());
    let large = file.containers.push(Container { nodes: vec![Some(node); 5000], ..Container::default() });
    let action = file.actions.push(Action { action_type: 1, container: large });
    let states =
        (0..5000).map(|_| file.states.push(State { transitions: Vec::new(), actions: vec![action] })).collect();
    file.root = Some(file.nodes.push(Node::EffectCreateNode133 {
        effect_id: 1,
        v2_unk10: 0,
        v2_unk18: 0,
        v2_unk20: 0,
        unk: 0,
        container1: empty,
        container2: Some(empty),
        states,
        v2_node: None,
    }));
    assert!(file.to_bytes().is_err());
}

/// Any object of these refers to any other, so roots and container nodes are in places the games never have them in.
#[test]
fn unusual_effects_are_written_the_same() {
    fn roots(file: &mut Fxr1) -> impl Iterator<Item = (&mut Vec<StateId>, &mut Option<NodeId>)> {
        file.nodes.iter_mut().filter_map(|(_, node)| match node {
            Node::EffectCreateNode133 { states, v2_node, .. } => Some((states, v2_node)),
            _ => None,
        })
    }
    fn last_node(file: &Fxr1) -> Option<NodeId> {
        file.nodes.iter().last().map(|(id, _)| id)
    }
    let folder = path("").parent().unwrap().to_owned();
    let list = std::fs::read_to_string(folder.join("fxr1_unusual.txt")).unwrap();
    let mut wrong = Vec::new();
    for line in list.lines() {
        let [name, change, expected] = line.split(' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let data = std::fs::read(folder.join(format!("fxr1_unusual/{name}.bin"))).unwrap();
        let mut file = Fxr1::from_bytes(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        match change {
            "none" => (),
            "big_endian" => file.big_endian ^= true,
            "wide" => file.wide ^= true,
            "version" => file.version = 3 - file.version,
            "unpacked" => file.containers.iter_mut().for_each(|(_, container)| container.v2_packed_read = -1),
            "packed" => file.containers.iter_mut().for_each(|(_, container)| container.v2_packed_read = 2),
            "last_root" => file.root = last_node(&file),
            "no_root" => file.root = None,
            "reversed" => {
                file.containers.iter_mut().for_each(|(_, container)| container.nodes.reverse());
                for (_, state) in file.states.iter_mut() {
                    state.actions.reverse();
                    state.transitions.reverse();
                }
            }
            "one_v2_node" => {
                let last = last_node(&file);
                roots(&mut file).for_each(|(_, v2_node)| *v2_node = last);
            }
            "v2_nodes" => roots(&mut file).zip(0..).for_each(|((_, v2_node), i)| *v2_node = Some(NodeId::new(i))),
            "all_states" => {
                let all: Vec<StateId> = file.states.iter().map(|(id, _)| id).collect();
                roots(&mut file).for_each(|(states, _)| states.clone_from(&all));
            }
            _ => panic!("{change}"),
        }
        let (actual, error) = match file.to_bytes() {
            Ok(data) => (hash(&data), String::new()),
            Err(e) => ("unwritable".to_owned(), e.to_string()),
        };
        if expected != actual {
            wrong.push(format!("{line}: {actual} here {error}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// C# writes these, but neither can read the file then.
#[test]
fn values_the_format_does_not_have_fail() {
    let fails = |change: fn(&mut Fxr1)| {
        let mut file = read("bb_nodes");
        file.to_bytes().unwrap();
        change(&mut file);
        file.to_bytes().is_err()
    };
    assert!(fails(|file| file.version = 3));
    for id in [1, 140, 149, 153] {
        let mut file = read("bb_nodes");
        for (_, node) in file.nodes.iter_mut() {
            if let Node::ContainerNode { node_type, .. } = node {
                *node_type = id;
            }
        }
        assert!(file.to_bytes().is_err(), "{id}");
    }
    assert!(fails(|file| file.nodes.iter_mut().for_each(|(_, node)| {
        if let Node::RangedFloat3SequenceNode { node_type, .. } = node {
            *node_type = 151;
        }
    })));
    assert!(fails(|file| file.nodes.iter_mut().for_each(|(_, node)| {
        if let Node::RangedColor3SequenceNode { node_type, .. } = node {
            *node_type = 150;
        }
    })));
    for data in [vec![], vec![0; 4], vec![0; 48], vec![1, 0, 0, 0, 0, 0, 0, 0], vec![2; 8]] {
        let mut file = read("bb_graph2");
        file.records.iter_mut().for_each(|(_, record)| record.data.clone_from(&data));
        assert!(file.to_bytes().is_err(), "{data:?}");
    }
}
