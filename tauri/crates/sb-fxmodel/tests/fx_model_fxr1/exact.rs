//! What is better than in C# on purpose, and what is refused.

use crate::build::{self, add_action, add_exit, alone, call, container, first_state, states, with_exit, with_values};
use crate::build::{fxr1, fxr1_mut, two_roots, wrapped, TYPE};
use crate::text::{self, actions, nodes};
use crate::{edit, file, open_own, random, stored};
use sb_fx::ffxdlse::FfxGame::{BB, DS1, DS1R};
use sb_fx::fxr1::{Container, FloatTick, Fxr1, IntTick, Modifier, Node, NodeId, Record};
use sb_fx::fxr1::{RangedColor3Ticks, RangedFloat3Ticks};
use sb_fx::fxr3::{FxrCurve, FxrValueType};
use sb_fxmodel::fx_model::{
    self, usage, FxContent, FxEffect, FxExpressionKind as Kind, FxItemKind, Fxr1Templates, ItemId, ValuePath,
};
use sb_io::SoulsFile;
use std::collections::HashSet;

fn curve(effect: &FxEffect, action: ItemId, path: impl Into<ValuePath>) -> FxrCurve {
    let FxContent::Curve(content) = effect.value(action, path).unwrap().content else { panic!() };
    content.curve
}

fn number(effect: &FxEffect, action: ItemId, path: impl Into<ValuePath>) -> f64 {
    let FxContent::Numbers(numbers) = effect.value(action, path).unwrap().content else { panic!() };
    numbers[0]
}

/// C# rounds all ints of a sequence when one key changes, and leaves them so when that is undone.
#[test]
fn large_ints_of_a_sequence_stay() {
    let ints = |effect: &FxEffect| {
        let mut nodes = fxr1(effect).file().nodes.iter();
        let ticks = nodes.find_map(|(_, node)| match node {
            Node::IntSequenceNode5 { ticks } => Some(ticks.iter().map(|tick| tick.value).collect::<Vec<_>>()),
            _ => None,
        });
        ticks.unwrap()
    };
    let ticks = [(0.0, 16777217), (1.0, 5), (2.0, i32::MAX - 1)].map(|(time, value)| IntTick { time, value });
    let (mut effect, action) = with_values(DS1, &[Node::IntSequenceNode5 { ticks: ticks.to_vec() }]);
    let (first, before) = (effect.to_bytes().unwrap(), effect.snapshot(action).unwrap());

    let mut shown = curve(&effect, action, 0);
    shown.keyframes[1].value[0] = 6.5;
    effect.set_curve(action, 0, &shown).unwrap();
    assert_eq!(ints(&effect), [16777217, 6, i32::MAX - 1]);
    shown.keyframes.remove(0);
    effect.set_curve(action, 0, &shown).unwrap();
    assert_eq!(ints(&effect), [6, i32::MAX - 1]);
    // Another number with the same key, and another key with the same number
    shown.keyframes[0].value[0] = 1e20;
    shown.keyframes[1].position = 3.0;
    effect.set_curve(action, 0, &shown).unwrap();
    assert_eq!(ints(&effect), [i32::MAX, i32::MAX - 1]);
    effect.restore(&before).unwrap();
    assert_eq!(effect.to_bytes().unwrap(), first);
}

/// C# doesn't put back what a wrapped value has inside.
#[test]
fn wrapped_values_are_changed_and_put_back() {
    let mut file = alone(BB);
    let inner = wrapped(&mut file, Node::FloatNode { value: 1.0 }, 2.0);
    let twice = file.nodes.push(Node::ColorWrapNode84 { node: Some(inner), r: 1.0, g: 2.0, b: 3.0, a: 4.0 });
    let (state, list) = (first_state(&file), container(&mut file, &[twice]));
    add_action(&mut file, state, list);
    let mut effect = FxEffect::from(open_own(file));
    let action = effect.states()[0].actions[0];
    let (first, before) = (effect.to_bytes().unwrap(), effect.snapshot(action).unwrap());
    let inner = ValuePath { index: 0, inner: 2 };
    assert_eq!(effect.value(action, inner).unwrap().content, FxContent::Numbers(vec![1.0]));
    for inner in [3, 33, usize::MAX] {
        assert!(effect.value(action, ValuePath { index: 0, inner }).is_none());
        assert!(effect.set_numbers(action, ValuePath { index: 0, inner }, &[1.0]).is_err());
    }
    effect.set_numbers(action, inner, &[5.0]).unwrap();
    assert_eq!(number(&effect, action, inner), 5.0);
    let lines = fx_model::flatten(&effect);
    let key = format!("State 0/Action {TYPE}/0 param00");
    assert_eq!(lines[&key], "[ParamRGBA] [ParamFloat] [Float] 5 * 2 * 1 2 3 4");
    assert_ne!(effect.to_bytes().unwrap(), first);
    effect.restore(&before).unwrap();
    assert_eq!(effect.to_bytes().unwrap(), first);
}

/// A call is an item of its own, so a snapshot of what calls it leaves its values as they are.
#[test]
fn a_snapshot_is_without_the_calls() {
    let mut file = alone(DS1);
    let float = |file: &mut Fxr1| {
        let float = file.nodes.push(Node::FloatNode { value: 1.0 });
        Some(container(file, &[float]))
    };
    let (own, inner) = (float(&mut file), float(&mut file));
    let direct = file.nodes.push(call(2, own));
    let in_wrapper = wrapped(&mut file, call(3, inner), 2.0);
    let int = file.nodes.push(Node::IntNode { value: 1 });
    let (state, list) = (first_state(&file), container(&mut file, &[direct, in_wrapper, int]));
    file.containers.get_mut(list).unwrap().modifier = Some(file.modifiers.push(Modifier::FxModifier4 { unk: 7 }));
    add_action(&mut file, state, list);
    let mut effect = FxEffect::from(open_own(file));
    let action = effect.states()[0].actions[0];
    let first = effect.to_bytes().unwrap();
    let calls = effect.action(action).unwrap().calls;
    assert_eq!(calls.len(), 3);
    let snapshots = [action, calls[0], calls[1], calls[2]].map(|id| effect.snapshot(id).unwrap());
    effect.set_numbers(action, 2, &[2.0]).unwrap();
    calls.iter().for_each(|&id| effect.set_numbers(id, 0, &[4.0]).unwrap());
    effect.restore(&snapshots[0]).unwrap();
    assert_eq!(number(&effect, action, 2), 1.0);
    calls.iter().for_each(|&id| assert_eq!(number(&effect, id, 0), 4.0));
    snapshots[1..].iter().for_each(|snapshot| effect.restore(snapshot).unwrap());
    assert_eq!(effect.to_bytes().unwrap(), first);
}

/// The ids in another effect can be the same.
#[test]
fn a_snapshot_of_another_action_is_refused() {
    let int = Node::IntNode { value: 1 };
    let lists = [vec![int.clone(), call(2, None)], vec![int.clone()], vec![int; 2]];
    let effects = lists.map(|nodes| with_values(DS1, &nodes));
    for (i, (from, action)) in effects.iter().enumerate() {
        let snapshot = from.snapshot(*action).unwrap();
        for (j, (to, _)) in effects.iter().enumerate() {
            let mut to = to.clone();
            let first = to.to_bytes().unwrap();
            assert_eq!(to.restore(&snapshot).is_ok(), i == j, "{i} {j}");
            assert_eq!(to.to_bytes().unwrap(), first);
        }
    }

    // One of an exit whose state is gone
    let mut file = two_roots(DS1).0;
    file.root = file.nodes.iter().map(|(id, _)| id).find(|&id| states(&file, id).len() == 2);
    let [a, b] = states(&file, file.root.unwrap())[..] else { panic!() };
    let condition = Some(file.nodes.push(Node::EmptyNode112 {}));
    add_exit(&mut file, a, Some(b), condition);
    let mut effect = FxEffect::from(open_own(file));
    let (state, exit) = (effect.states()[1].id, effect.states()[0].transitions[0].id);
    let to_state = effect.snapshot(exit).unwrap();
    effect.set_exit_target(exit, 0).unwrap();
    let to_first = effect.snapshot(exit).unwrap();
    fxr1_mut(&mut effect).remove_state(state).unwrap();
    assert!(effect.restore(&to_state).is_err());
    assert_eq!(effect.exit(exit).unwrap().target_state, 0);
    effect.restore(&to_first).unwrap();
    effect.to_bytes().unwrap();
}

/// The keys that differ after a change.
fn differences(file: &Fxr1, change: impl FnOnce(&mut Fxr1)) -> Vec<String> {
    let mut changed = file.clone();
    change(&mut changed);
    assert_eq!(changed == *file, changed.to_bytes().unwrap() == file.to_bytes().unwrap());
    let [a, b] = [file.clone(), changed].map(|file| FxEffect::from(open_own(file)));
    fx_model::diff(&a, &b).into_iter().map(|difference| difference.key).collect()
}

#[test]
fn the_comparison_sees_every_change_of_a_value() {
    let ticks = |value| vec![IntTick { time: 0.0, value }];
    let float_ticks = vec![FloatTick { time: 0.0, value: 1.0 }];
    let of_sequence = |file: &mut Fxr1, node| {
        let node = Some(file.nodes.push(node));
        Node::FloatSequenceNodeNode91 { ticks: vec![FloatTick { time: 0.0, value: 1.0 }], node }
    };
    let color = |unk| Node::ColorNode15 { unk, r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    let range = |min| Node::RangedFloat3SequenceNode {
        node_type: 149,
        ticks: RangedFloat3Ticks { ticks: Vec::new(), min, max: 2.0 },
    };
    let color_range = |last| Node::RangedColor3SequenceNode {
        node_type: 151,
        ticks: RangedColor3Ticks { ticks: Vec::new(), range: [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, last] },
    };
    type Make<'a> = &'a dyn Fn(&mut Fxr1, bool) -> Node;
    let cases: [(Make, &str); 11] = [
        (&|_, is_new| Node::Int2Node { x: 1, y: 1234567891 + i32::from(is_new) }, "Exact"),
        (&|_, is_new| Node::IntSequenceNode5 { ticks: ticks(16777216 + i32::from(is_new)) }, "Exact"),
        (&|_, is_new| color(if is_new { 2 } else { 1 }), "Rest"),
        (&|_, is_new| Node::Color2Node83 { unk: is_new.into(), values: [1.0; 8] }, "Rest"),
        (&|_, is_new| range(if is_new { 1.5 } else { 1.0 }), "Rest"),
        (&|_, is_new| color_range(if is_new { 9.0 } else { 8.0 }), "Rest"),
        (&|file, is_new| of_sequence(file, Node::IntNode { value: is_new.into() }), "Rest"),
        (&|file, is_new| of_sequence(file, Node::IndexedIntNode { r#type: 1, index: is_new.into() }), "Rest"),
        (&|file, is_new| of_sequence(file, Node::IntSequenceNode5 { ticks: ticks(is_new.into()) }), "Rest"),
        (
            &|file, is_new| match is_new {
                true => of_sequence(file, Node::EmptyNode112 {}),
                false => Node::FloatSequenceNodeNode91 { ticks: float_ticks.clone(), node: None },
            },
            "Rest",
        ),
        // One that is seen by itself
        (
            &|file, is_new| Node::FloatWrapNode82 {
                node: Some(file.nodes.push(Node::FloatNode { value: is_new.into() })),
                value: 1.0,
            },
            "",
        ),
    ];
    for (i, (make, name)) in cases.into_iter().enumerate() {
        // It is also seen in another value
        for is_wrapped in [false, true] {
            let [a, b] = [false, true].map(|is_new| {
                let mut file = alone(BB);
                let node = make(&mut file, is_new);
                let node = if is_wrapped { wrapped(&mut file, node, 1.0) } else { file.nodes.push(node) };
                let (state, list) = (first_state(&file), container(&mut file, &[node]));
                add_action(&mut file, state, list);
                file
            });
            let key = format!("State 0/Action {TYPE}/0 param00");
            // The value itself is written with six or nine digits
            let expected = if name.is_empty() { key } else { format!("{key}/{name}") };
            assert_eq!(differences(&a, |file| *file = b.clone()), [expected], "{i} {is_wrapped}");
            assert_eq!(differences(&b, |_| {}), [""; 0]);
        }
    }
}

#[test]
fn the_comparison_sees_every_change_of_the_rest() {
    let mut ds1 = alone(DS1);
    let (state, inner) = (first_state(&ds1), container(&mut ds1, &[]));
    let called = ds1.nodes.push(call(3, Some(inner)));
    let list = container(&mut ds1, &[called]);
    let action = add_action(&mut ds1, state, list);
    fn first_list(file: &mut Fxr1) -> &mut Container {
        let (_, action) = file.actions.iter().next().unwrap();
        let container = action.container;
        file.containers.get_mut(container).unwrap()
    }
    let header = format!("State 0/Action {TYPE}/Header");
    assert_eq!(differences(&ds1, |file| first_list(file).unk_flag1 = 1), [&header[..]]);
    assert_eq!(differences(&ds1, |file| first_list(file).unk_flag2 = 1), [&header[..]]);
    assert_eq!(differences(&ds1, |file| first_list(file).unk_flag3 = 1), [&header[..]]);
    let of_call = differences(&ds1, |file| {
        let Some(Node::EffectCallNode { unk, .. }) = file.nodes.get_mut(called) else { panic!() };
        *unk = 1;
    });
    assert_eq!(of_call, [format!("State 0/Action {TYPE}/Call 3/Header")]);
    let of_root = differences(&ds1, |file| {
        let Some(Node::EffectCreateNode133 { unk, .. }) = file.nodes.get_mut(file.root.unwrap()) else { panic!() };
        *unk = 1;
    });
    assert_eq!(of_root, ["Root/Header"]);
    let retyped = differences(&ds1, |file| file.actions.get_mut(action).unwrap().action_type = 5);
    assert!(retyped.contains(&"State 0/Actions".to_string()), "{retyped:?}");

    let mut bb = alone(BB);
    let (state, empty) = (first_state(&bb), container(&mut bb, &[]));
    add_action(&mut bb, state, empty);
    let record = Some(bb.records.push(Record { data: vec![0; 8] }));
    first_list(&mut bb).record = record;
    assert_eq!(differences(&bb, |file| first_list(file).v2_count2 = 1), [&header[..]]);
    assert_eq!(differences(&bb, |file| first_list(file).v2_unk10 = 1), [&header[..]]);
    assert_eq!(differences(&bb, |file| first_list(file).v2_unk14 = 1), [&header[..]]);
    assert_eq!(differences(&bb, |file| first_list(file).record = None), [&header[..]]);
    let of_record = differences(&bb, |file| file.records.iter_mut().for_each(|(_, record)| record.data[7] = 1));
    assert_eq!(of_record, [&header[..]]);

    // An effect with another id is no different for that
    let other_id = differences(&bb, |file| {
        let Some(Node::EffectCreateNode133 { effect_id, .. }) = file.nodes.get_mut(file.root.unwrap()) else {
            panic!()
        };
        *effect_id = 1;
    });
    assert_eq!(other_id, [""; 0]);
}

/// An exit to a state of another root is shown as one that ends the effect, as in C#, but the comparison tells them apart.
#[test]
fn exits_to_other_roots_are_seen() {
    let (mut file, [a, b]) = two_roots(DS1);
    let (from, to) = (states(&file, a)[1], states(&file, b));
    let condition = Some(file.nodes.push(Node::EmptyNode112 {}));
    let exit = add_exit(&mut file, from, Some(to[1]), condition);
    let back = add_exit(&mut file, to[0], Some(from), condition);
    let to_first = differences(&file, |file| file.transitions.get_mut(exit).unwrap().target_state = Some(to[0]));
    let keys = ["State 1/Exit 0/Target", "Root/0/State 1/Exit 0/Target"];
    assert_eq!(to_first, keys);
    let to_end = differences(&file, |file| file.transitions.get_mut(exit).unwrap().target_state = None);
    assert_eq!(to_end, keys);

    // C# can't save an effect once such a state is removed
    let mut effect = open_own(file);
    let model = FxEffect::from(effect.clone());
    let lines = fx_model::flatten(&model);
    assert_eq!(lines["Root/0/State 1/Exit 0/Target"], "root 1 state 1");
    let roots: Vec<_> = nodes(&model).into_iter().filter_map(|node| node.states).collect();
    assert_eq!(roots[0][1].transitions[0].target_state, -1);
    assert!(effect.swap_states(roots[0][0].id, roots[1][0].id).is_err());
    let snapshot = model.snapshot(roots[0][1].transitions[0].id).unwrap();
    effect.remove_state(roots[1][1].id).unwrap();
    assert_eq!(effect.file().transitions.get(exit).unwrap().target_state, None);
    assert_eq!(effect.file().transitions.get(back).unwrap().target_state, Some(from));
    let mut model = FxEffect::from(effect);
    assert!(model.restore(&snapshot).is_err());
    let again = Fxr1::from_bytes(&model.to_bytes().unwrap()).unwrap();
    assert_eq!(text::effect(&open_own(again).into()), text::effect(&model));
}

/// C# only finds calls that aren't wrapped.
#[test]
fn wrapped_calls_are_found() {
    let mut file = alone(BB);
    let in_wrapper = wrapped(&mut file, call(3, None), 1.0);
    let others = [3, 4].map(|id| file.nodes.push(call(id, None)));
    let state = first_state(&file);
    let list = container(&mut file, &[&[in_wrapper][..], &others].concat());
    add_action(&mut file, state, list);
    let mut effect = FxEffect::from(open_own(file));
    let action = effect.states()[0].actions[0];
    let calls = effect.action(action).unwrap().calls;
    assert_eq!(calls.len(), 3);
    let key = format!("State 0/Action {TYPE}/0 param00");
    assert_eq!(fx_model::flatten(&effect)[&key], "[ParamFloat] [EffectCall] call 3 * 1");
    assert_eq!(fxr1_mut(&mut effect).retarget_calls(3, 9), 2);
    let mut targets = usage::targets(&effect);
    targets.sort_unstable();
    assert_eq!(targets, [4, 9]);
    // The values aren't only calls, so none can be added or removed
    let fxr1 = fxr1_mut(&mut effect);
    let part = fxr1.copy_item(calls[0]).unwrap();
    assert!(!fxr1.is_call_list(action) && fxr1.insert_call(action, 0, &part).is_err());
    assert!(fxr1.remove_action(calls[1]).is_err() && fxr1.duplicate_action(calls[1]).is_err());
}

#[test]
fn a_restored_file_has_new_items() {
    for name in ["random-1", "random-6", "random-32", "fxr1-ds1_graph1"] {
        let mut effect = FxEffect::from(open_own(file(name)));
        let ids = |effect: &FxEffect| {
            let mut ids: HashSet<ItemId> = actions(effect).into_iter().collect();
            ids.extend(text::exits(effect).into_iter().map(|(id, _)| id));
            for node in nodes(effect) {
                ids.insert(node.id);
                ids.extend(node.states.iter().flatten().map(|state| state.id));
            }
            ids
        };
        let (first, before, lines) = (effect.to_bytes().unwrap(), ids(&effect), text::effect(&effect));
        let action = *before.iter().find(|&&id| effect.action(id).is_some()).unwrap();
        let snapshot = effect.snapshot(action).unwrap();

        assert!(effect.restore_file(&first[..first.len() / 2]).is_err());
        assert_eq!(ids(&effect), before);
        effect.restore_file(&first).unwrap();
        assert!(ids(&effect).is_disjoint(&before));
        assert_eq!(text::effect(&effect), lines);
        assert!(before.iter().all(|&id| effect.kind_of(id).is_none() && fxr1(&effect).object(id).is_none()));
        assert!(
            effect.action(action).is_none() && effect.values(action).is_none() && effect.value(action, 0).is_none()
        );
        assert!(effect.restore(&snapshot).is_err());
        assert!(effect.set_numbers(action, 0, &[1.0]).is_err());
    }
}

#[test]
fn wrong_changes_of_values_are_refused() {
    let nan = f32::from_bits(0x7F800001);
    let (mut effect, action) = with_values(
        DS1,
        &[
            Node::ColorNode15 { unk: 0, r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            Node::IntArrayNode { values: vec![1] },
            Node::IndexedIntNode { r#type: 1, index: 2 },
            Node::Float3SequenceNode13 { ticks: Vec::new() },
            Node::FloatNode { value: nan },
            Node::FloatSequenceNode10 { ticks: vec![FloatTick { time: 0.0, value: nan }] },
        ],
    );
    let first = effect.to_bytes().unwrap();
    for numbers in [&[1.0; 3][..], &[1.0; 5], &[]] {
        assert!(effect.set_numbers(action, 0, numbers).is_err());
    }
    for index in [1, 2, 3, 5, 6, usize::MAX] {
        assert!(effect.set_numbers(action, index, &[1.0]).is_err());
        assert!(index < 6 || effect.value(action, index).is_none());
    }
    assert!(effect.set_numbers(action, ValuePath { index: 0, inner: 1 }, &[1.0; 4]).is_err());
    let shown = curve(&effect, action, 3);
    let vector = FxrCurve { value_type: FxrValueType::Vector4, ..shown.clone() };
    assert!(effect.set_curve(action, 3, &vector).is_err());
    for index in [0, 1, 2, 6] {
        assert!(effect.set_curve(action, index, &shown).is_err());
    }
    for index in [0, 2, 3, 5, 6] {
        assert!(effect.set_list(action, index, &[1]).is_err());
    }
    let state = effect.states()[0].id;
    let root = effect.root().unwrap();
    for id in [state, root] {
        assert!(effect.set_numbers(id, 0, &[1.0]).is_err());
        assert!(effect.snapshot(id).is_none());
        assert!(effect.values(id).is_none() && effect.action(id).is_none() && effect.exit(id).is_none());
    }
    assert!(effect.node(action).is_none() && effect.state(action).is_none() && effect.config(action).is_none());

    // The same number again leaves what no conversion does, such as a signalling NaN
    let FxContent::Numbers(shown) = effect.value(action, 4).unwrap().content else { panic!() };
    effect.set_numbers(action, 4, &shown).unwrap();
    let mut shown = curve(&effect, action, 5);
    shown.keyframes[0].value[0] = f32::NAN;
    effect.set_curve(action, 5, &shown).unwrap();
    assert_eq!(effect.to_bytes().unwrap(), first);

    // The records of an action have no wrapped values
    let mut records = FxEffect::from(open_own(stored("names_DS1R")));
    let record = records.action(records.states()[0].actions[0]).unwrap().calls[0];
    assert!(records.set_numbers(record, ValuePath { index: 0, inner: 1 }, &[1.0]).is_err());
    assert!(records.set_numbers(record, 1000, &[1.0]).is_err() && records.value(record, 1000).is_none());
}

#[test]
fn wrong_changes_of_exits_are_refused() {
    let (mut effect, exit) = with_exit(|file| {
        let mut node = |node| Some(file.nodes.push(node));
        let argument = node(Node::UnkIndexedValueNode114 { r#type: 1, index: 2 });
        let not = node(Node::NodeNode128 { node: argument });
        let tick = node(Node::EmptyNode112 {});
        let three = node(Node::IntNode111 { value: 3 });
        let compare = node(Node::Node2Node123 { node1: tick, node2: three });
        node(Node::Node2Node126 { node1: not, node2: compare })
    });
    let first = effect.to_bytes().unwrap();
    let mut parts = Vec::new();
    edit::add_parts(&effect.exit(exit).unwrap().condition, Vec::new(), &mut parts);
    let mut parts: Vec<(Kind, Vec<usize>)> = parts.into_iter().map(|(part, path)| (part.kind, path)).collect();
    assert_eq!(parts.len(), 6);
    parts.extend([vec![2], vec![0, 1], vec![1, 1, 0], vec![usize::MAX]].map(|part| (Kind::Unknown, part)));
    for (kind, part) in &parts {
        assert_eq!(effect.clone().set_exit_operator(exit, part, "&&").is_ok(), *kind == Kind::And);
        assert_eq!(effect.clone().set_exit_operator(exit, part, "!=").is_ok(), *kind == Kind::Compare);
        assert!(effect.clone().set_exit_operator(exit, part, "").is_err());
        assert_eq!(effect.clone().set_exit_constant(exit, part, 1).is_ok(), *kind == Kind::Constant);
        assert_eq!(effect.clone().set_exit_argument(exit, part, 1, 2).is_ok(), *kind == Kind::ArgumentA);
    }
    for state in [1, usize::MAX, u32::MAX as usize] {
        assert!(effect.set_exit_target(exit, state).is_err());
    }
    let action = effect.node(effect.root().unwrap()).unwrap().actions[0];
    assert!(effect.set_exit_target(action, 0).is_err() && effect.set_exit_constant(action, &[], 0).is_err());
    assert_eq!(effect.to_bytes().unwrap(), first);
    effect.set_exit_target(exit, 0).unwrap();
    assert_eq!(effect.exit(exit).unwrap().target_state, 0);
}

/// Some nodes are shown as a whole condition, in which only the numbers can be changed.
#[test]
fn conditions_that_are_one_node_have_fixed_parts() {
    let nodes = [
        Node::EmptyNode136 {},
        Node::FxNode137 { unk1: 1, unk2: 2, unk3: 3 },
        Node::FxNode138 { unk1: 4 },
        Node::FxNode139 { unk1: 5 },
        Node::FxNode140 { unk1: 6, unk2: 7 },
    ];
    for node in nodes {
        let (mut effect, exit) = with_exit(|file| Some(file.nodes.push(node.clone())));
        let first = effect.to_bytes().unwrap();
        let before = effect.snapshot(exit).unwrap();
        let mut parts = Vec::new();
        edit::add_parts(&effect.exit(exit).unwrap().condition, Vec::new(), &mut parts);
        for (i, (part, path)) in parts.iter().enumerate() {
            assert_eq!(part.is_editable, matches!(part.kind, Kind::ArgumentA | Kind::ArgumentB), "{node:?} {path:?}");
            assert!(effect.set_exit_operator(exit, path, part.operator.unwrap_or("==")).is_err());
            assert!(effect.set_exit_constant(exit, path, 1).is_err());
            assert_eq!(effect.set_exit_argument(exit, path, 100 + i as i32, 1).is_ok(), part.is_editable);
        }
        let mut now = Vec::new();
        edit::add_parts(&effect.exit(exit).unwrap().condition, Vec::new(), &mut now);
        for (i, ((old, _), (new, path))) in parts.iter().zip(&now).enumerate() {
            // One number is in two places of 137, so the last change is in both
            let is_first = matches!(node, Node::FxNode137 { .. }) && path[..] == [0, 0, 1];
            let expected = if is_first { 106 } else { 100 + i as i32 };
            assert_eq!(new.index, if old.is_editable { expected } else { old.index }, "{node:?} {path:?}");
        }
        effect.restore(&before).unwrap();
        assert_eq!(effect.to_bytes().unwrap(), first);
    }
}

#[test]
fn wrong_changes_of_structure_are_refused() {
    let mut file = alone(DS1);
    let state = first_state(&file);
    let calls = [7, 8].map(|id| file.nodes.push(call(id, None)));
    let int = file.nodes.push(Node::IntNode { value: 1 });
    let lists = [container(&mut file, &calls[..1]), container(&mut file, &[calls[1], int])];
    lists.into_iter().for_each(|list| _ = add_action(&mut file, state, list));
    let condition = Some(file.nodes.push(Node::EmptyNode112 {}));
    add_exit(&mut file, state, None, condition);
    let mut effect = open_own(file);
    let model = FxEffect::from(effect.clone());
    let (state, root) = (model.states()[0].clone(), model.root().unwrap());
    let own_list = model.node(root).unwrap().actions[0];
    let [with_call, mixed] = state.actions[..] else { panic!() };
    let exit = state.transitions[0].id;
    let [action_part, exit_part] = [with_call, exit].map(|id| effect.copy_item(id).unwrap());
    let call_part = effect.copy_item(model.action(with_call).unwrap().calls[0]).unwrap();
    let first = effect.file().clone();

    assert!(effect.is_call_list(with_call));
    assert!([own_list, mixed, root, state.id, exit].into_iter().all(|id| !effect.is_call_list(id)));
    let only_call = model.action(with_call).unwrap().calls[0];
    for id in [only_call, own_list, model.action(mixed).unwrap().calls[0], state.id, root, exit] {
        assert!(effect.remove_action(id).is_err());
    }
    for id in [own_list, model.action(mixed).unwrap().calls[0], state.id, root, exit] {
        assert!(effect.duplicate_action(id).is_err() && effect.move_action(id, 0).is_err());
    }
    for index in [1, usize::MAX] {
        assert!(effect.duplicate_call(with_call, index).is_err() && effect.remove_call(with_call, index).is_err());
        assert!(effect.move_call(with_call, index, 0).is_err());
    }
    assert!([root, state.id, own_list].into_iter().all(|id| effect.copy_item(id).is_none()));
    for part in [&action_part, &exit_part] {
        assert!(effect.insert_call(with_call, 0, part).is_err());
    }
    assert!(effect.insert_call(mixed, 0, &call_part).is_err() && effect.insert_call(state.id, 0, &call_part).is_err());
    assert!(
        effect.insert_action(state.id, 0, &call_part).is_err() && effect.insert_exit(state.id, 0, &call_part).is_err()
    );
    assert!(effect.insert_action(state.id, 0, &exit_part).is_err());
    assert!(effect.insert_action(with_call, 0, &action_part).is_err());
    assert!(effect.insert_exit(root, 0, &exit_part).is_err());
    assert!(effect.add_state(state.id).is_err() && effect.duplicate_state(root).is_err());
    assert!(effect.remove_state(state.id).is_err() && effect.exits_into(root).is_err());
    assert!(effect.duplicate_exit(with_call).is_err() && effect.remove_exit(state.id).is_err());
    assert_eq!(effect.file(), &first);

    // A call that is the only one can still get another beside it
    let added = effect.insert_call(with_call, 0, &call_part).unwrap();
    assert_eq!((effect.place(added).unwrap().index, effect.place(only_call).unwrap().index), (0, 1));
    effect.move_action(added, usize::MAX).unwrap();
    assert_eq!(effect.place(only_call).unwrap().index, 0);
    effect.remove_action(only_call).unwrap();
    assert_eq!(FxEffect::from(effect.clone()).action(with_call).unwrap().calls, [added]);
    assert_eq!(FxEffect::from(effect.clone()).kind_of(added), Some(FxItemKind::Action));
    let copy = effect.duplicate_action(added).unwrap();
    assert_eq!(FxEffect::from(effect).action(with_call).unwrap().calls, [added, copy]);
}

/// Other versions have other objects, and other widths.
#[test]
fn parts_only_fit_their_own_version() {
    let with_all = |game| {
        let mut file = alone(game);
        let state = first_state(&file);
        let node = file.nodes.push(call(7, None));
        let list = container(&mut file, &[node]);
        add_action(&mut file, state, list);
        add_exit(&mut file, state, None, None);
        let effect = open_own(file);
        let model = FxEffect::from(effect.clone());
        let state = model.states()[0].clone();
        let action = state.actions[0];
        let ids = [action, state.transitions[0].id, model.action(action).unwrap().calls[0]];
        let parts = ids.map(|id| effect.copy_item(id).unwrap());
        (effect, state.id, action, parts)
    };
    for from in [DS1, DS1R, BB] {
        let (source, .., [action_part, exit_part, call_part]) = with_all(from);
        for to in [DS1, DS1R, BB] {
            let (mut effect, state, action, _) = with_all(to);
            let first = effect.file().clone();
            assert_eq!(effect.insert_action(state, 0, &action_part).is_ok(), from == to);
            assert_eq!(effect.insert_exit(state, 0, &exit_part).is_ok(), from == to);
            assert_eq!(effect.insert_call(action, 0, &call_part).is_ok(), from == to);
            assert_eq!(effect.file() == &first, from != to);
            let mut templates = Fxr1Templates::new();
            templates.add(effect.file()).unwrap();
            assert_eq!(templates.add(source.file()).is_ok(), from == to);
        }
    }
}

/// Only a list without empty places can get and lose calls.
#[test]
fn a_list_with_an_empty_place_is_not_a_list_of_calls() {
    for (nodes, is_list) in [(vec![Some(7), Some(8)], true), (vec![Some(7), None], false), (vec![None], false)] {
        let mut file = alone(DS1);
        let nodes = nodes.into_iter().map(|id| id.map(|id| file.nodes.push(call(id, None)))).collect();
        let list = file.containers.push(Container { nodes, ..Container::default() });
        let state = first_state(&file);
        add_action(&mut file, state, list);
        let effect = open_own(file);
        let action = FxEffect::from(effect.clone()).states()[0].actions[0];
        assert_eq!(effect.is_call_list(action), is_list);
    }
}

#[test]
fn everything_can_be_sent_as_json() {
    for seed in 0..36 {
        let effect = FxEffect::from(open_own(random(seed)));
        serde_json::to_string(&(nodes(&effect), effect.states())).unwrap();
        for action in actions(&effect) {
            serde_json::to_string(&(effect.action(action), effect.values(action))).unwrap();
        }
    }
}

/// Files with several roots have the id in each.
#[test]
fn an_id_is_set_in_every_root() {
    let (file, roots) = two_roots(DS1);
    let mut effect = FxEffect::from(open_own(file));
    effect.set_effect_id(12);
    let id = |id: NodeId| match fxr1(&effect).file().nodes.get(id) {
        Some(Node::EffectCreateNode133 { effect_id, .. } | Node::EffectCreateNode134 { effect_id, .. }) => *effect_id,
        _ => panic!(),
    };
    assert_eq!([id(roots[0]), id(roots[1]), id(fxr1(&effect).file().root.unwrap()), effect.effect_id()], [12; 4]);
    assert_eq!(build::states(fxr1(&effect).file(), roots[0]).len(), 2);
}
