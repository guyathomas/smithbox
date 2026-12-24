//! Objects that are in several places or in themselves, that are missing, or of which there are very many.

use crate::build::{
    add_action, add_exit, alone, call, container, first_state, fxr1, fxr1_mut, root, states, two_roots,
};
use crate::build::{with_exit, with_values, wrapped, TYPE};
use crate::damaged::use_all;
use crate::older::{edit, numbers};
use crate::open_own;
use crate::support::Rng;
use crate::text::{self, actions, exits, nodes};
use sb_fx::ffxdlse::FfxGame::{BB, DS1, DS1R};
use sb_fx::fxr1::{ContainerId, Fxr1, Node};
use sb_fxmodel::fx_model::{
    self, usage, FxContent, FxEffect, FxExpressionKind as Kind, FxNodeKind, FxValue, Fxr1Templates, ItemId, ValuePath,
};
use sb_io::SoulsFile;

/// How many wrappers there are around a value that can be seen.
fn wrappers(value: &FxValue) -> usize {
    match &value.content {
        FxContent::Wrapped { inner, .. } => 1 + wrappers(inner),
        _ => 0,
    }
}

/// A value of several actions is one value. It is changed for all of them, and is still one after that.
#[test]
fn shared_values_are_changed_everywhere() {
    let mut file = alone(DS1);
    let state = first_state(&file);
    let int = file.nodes.push(Node::IntNode { value: 1 });
    let shared_list = container(&mut file, &[int]);
    let other_list = container(&mut file, &[int, int]);
    [shared_list, shared_list, other_list].into_iter().for_each(|list| _ = add_action(&mut file, state, list));
    let mut effect = FxEffect::from(open_own(file));
    let first = effect.to_bytes().unwrap();
    let actions = effect.states()[0].actions.clone();
    let snapshots = [0, 1, 2].map(|i| effect.snapshot(actions[i]).unwrap());
    for (i, snapshot) in snapshots.iter().enumerate() {
        effect.set_numbers(actions[(i + 1) % 3], 0, &[5.0]).unwrap();
        assert!(actions.iter().all(|&id| numbers(&effect, id, 0) == [5.0]));
        let changed = effect.to_bytes().unwrap();
        assert_eq!(changed.len(), first.len());
        effect.restore(snapshot).unwrap();
        assert_eq!(effect.to_bytes().unwrap(), first);
    }
    // C# has the name of the last place in both
    let names: Vec<String> = effect.values(actions[2]).unwrap().into_iter().map(|value| value.name).collect();
    assert_eq!(names, ["param00", "param01"]);
}

/// An action or call that is in several places is one item, whose place is the first.
#[test]
fn shared_items_have_one_id() {
    let mut file = alone(DS1);
    let first_root = file.root.unwrap();
    let [a, b] = [first_state(&file), file.states.push(Default::default())];
    let Some(Node::EffectCreateNode133 { states, .. }) = file.nodes.get_mut(first_root) else { panic!() };
    states.push(b);
    let [shared_call, other] = [3, 4].map(|id| file.nodes.push(call(id, None)));
    let [list, other_list] =
        [&[shared_call, other][..], &[other, shared_call]].map(|calls| container(&mut file, calls));
    let action = add_action(&mut file, a, list);
    file.states.get_mut(b).unwrap().actions.push(action);
    add_action(&mut file, b, other_list);
    let mut effect = FxEffect::from(open_own(file));
    let states = effect.states();
    let [shared, last] = states[1].actions[..] else { panic!() };
    assert_eq!(states[0].actions, [shared]);
    let calls = effect.action(shared).unwrap().calls;
    assert_eq!(effect.action(last).unwrap().calls, [calls[1], calls[0]]);
    assert_eq!(usage::actions(&effect).len(), actions(&effect).len());
    let lines = fx_model::flatten(&effect);
    assert_eq!(lines[&format!("State 1/Action {TYPE}")], "(shared)");
    assert_eq!(lines[&format!("State 1/Action {TYPE}#2/Call 4")], "(shared)");
    assert_eq!(lines["State 1/Actions"], format!("{TYPE} {TYPE}"));

    // A call can be removed from any of its lists
    let fxr1 = fxr1_mut(&mut effect);
    assert_eq!(fxr1.place(calls[0]).unwrap().parent, Some(shared));
    fxr1.remove_call(last, 1).unwrap();
    assert_eq!(fxr1.place(calls[0]).unwrap().parent, Some(shared));
    fxr1.move_call(shared, 0, 1).unwrap();
    fxr1.remove_call(shared, 1).unwrap();
    assert!(fxr1.place(calls[0]).is_none());
    assert_eq!(fxr1.place(calls[1]).unwrap().parent, Some(shared));
    // Without the first place, the next one is the first
    fxr1.remove_action(shared).unwrap();
    assert_eq!(fxr1.place(shared).unwrap().parent, Some(states[1].id));
    fxr1.duplicate_state(states[1].id).unwrap();
    let states = effect.states();
    assert!(states[2].actions.iter().all(|id| !states[1].actions.contains(id)));
    let again = Fxr1::from_bytes(&effect.to_bytes().unwrap()).unwrap();
    assert_eq!(text::effect(&open_own(again).into()), text::effect(&effect));
}

/// A state that two roots have is another one for the exits of each.
#[test]
fn exits_lead_to_the_states_of_their_root() {
    let mut file = alone(DS1);
    let roots = [root(&mut file, 1), root(&mut file, 2)];
    let shared = states(&file, roots[0])[0];
    let Some(Node::EffectCreateNode133 { states: of_second, .. }) = file.nodes.get_mut(roots[1]) else { panic!() };
    let from = of_second[0];
    of_second.push(shared);
    let nodes = roots.iter().copied().map(Some).collect();
    file.root = Some(file.nodes.push(Node::EffectCreateNode134 { effect_id: 1, unk: 0, nodes }));
    let condition = Some(file.nodes.push(Node::EmptyNode112 {}));
    add_exit(&mut file, from, Some(shared), condition);
    let mut effect = FxEffect::from(open_own(file));
    let [(exit, count)] = exits(&effect)[..] else { panic!() };
    assert_eq!((effect.exit(exit).unwrap().target_state, count), (2, 3));
    assert!(!fx_model::flatten(&effect).keys().any(|key| key.ends_with("/Target")));
    effect.set_exit_target(exit, 1).unwrap();
    assert_eq!(effect.exit(exit).unwrap().target_state, 1);
}

/// C# never ends with these.
#[test]
fn objects_in_themselves_are_shown_once() {
    let mut file = alone(BB);
    let state = first_state(&file);
    let wrapper = wrapped(&mut file, Node::IntNode { value: 1 }, 2.0);
    let Some(Node::FloatWrapNode82 { node, .. }) = file.nodes.get_mut(wrapper) else { panic!() };
    *node = Some(wrapper);
    let caller = file.nodes.push(call(7, None));
    let list = container(&mut file, &[wrapper, caller]);
    let Some(Node::EffectCallNode { container: called, .. }) = file.nodes.get_mut(caller) else { panic!() };
    *called = Some(list);
    add_action(&mut file, state, list);
    let not = file.nodes.push(Node::NodeNode128 { node: None });
    let and = file.nodes.push(Node::Node2Node126 { node1: Some(not), node2: Some(not) });
    let Some(Node::NodeNode128 { node }) = file.nodes.get_mut(not) else { panic!() };
    *node = Some(and);
    add_exit(&mut file, state, None, Some(and));
    // A node of the tree that is below itself
    let below = container(&mut file, &[]);
    let tree = file.nodes.push(Node::ContainerNode { node_type: 142, container: below, unk: 0 });
    file.containers.get_mut(below).unwrap().nodes.push(Some(tree));
    let Some(Node::EffectCreateNode133 { v2_node, .. }) = file.nodes.get_mut(file.root.unwrap()) else { panic!() };
    *v2_node = Some(tree);

    let mut effect = FxEffect::from(open_own(file.clone()));
    let first = fxr1(&effect).file().clone();
    let action = effect.states()[0].actions[0];
    let value = effect.value(action, 0).unwrap();
    assert_eq!(wrappers(&value), 32);
    let inner = effect.value(action, ValuePath { index: 0, inner: 32 }).unwrap().content;
    assert!(matches!(inner, FxContent::Unreadable(_)));
    assert!(effect.set_numbers(action, ValuePath { index: 0, inner: usize::MAX }, &[1.0]).is_err());
    assert!(effect.set_numbers(action, ValuePath { index: 0, inner: 32 }, &[1.0]).is_err());

    let [call] = effect.action(action).unwrap().calls[..] else { panic!() };
    assert_eq!(effect.action(call).unwrap().calls, [call]);
    assert_eq!(actions(&effect).into_iter().filter(|id| [action, call].contains(id)).count(), 2);
    let below = nodes(&effect).into_iter().find(|node| node.kind == FxNodeKind::Container).unwrap();
    assert_eq!(below.children, [below.id]);

    let exit = effect.states()[0].transitions[0].clone();
    let not = &exit.condition.operands[0];
    assert_eq!((not.kind, not.operands[0].kind, not.operands[0].index), (Kind::Not, Kind::Unknown, 126));
    effect.set_exit_operator(exit.id, &[], "||").unwrap();
    assert_eq!(effect.exit(exit.id).unwrap().condition.kind, Kind::Or);

    let snapshots = [action, call, exit.id].map(|id| effect.snapshot(id).unwrap());
    snapshots.iter().for_each(|snapshot| effect.restore(snapshot).unwrap());
    fx_model::flatten(&effect);
    assert_eq!(usage::targets(&effect), [7]);
    let copy = fxr1_mut(&mut effect).duplicate_action(action).unwrap();
    let [copied_call] = effect.action(copy).unwrap().calls[..] else { panic!() };
    assert!(copied_call != call && effect.action(copied_call).unwrap().calls == [copied_call]);
    use_all(first, &mut Rng(1));
}

/// Conditions of a real effect are small, but nothing keeps a file from having one that is too large to be shown.
#[test]
fn large_conditions_are_cut() {
    let (mut deep, exit) = with_exit(|file| {
        let tick = file.nodes.push(Node::EmptyNode112 {});
        let nested = (0..5000).fold(tick, |node, _| file.nodes.push(Node::NodeNode128 { node: Some(node) }));
        Some(nested)
    });
    let mut parts = Vec::new();
    edit::add_parts(&deep.exit(exit).unwrap().condition, Vec::new(), &mut parts);
    assert_eq!(parts.len(), 129);
    assert_eq!((parts[128].0.kind, parts[128].0.index), (Kind::Unknown, 128));
    let first = deep.to_bytes().unwrap();
    let snapshot = deep.snapshot(exit).unwrap();
    deep.set_exit_target(exit, 0).unwrap();
    deep.restore(&snapshot).unwrap();
    assert_eq!(deep.to_bytes().unwrap(), first);

    // Twice as many parts with each level, of few nodes
    let (mut wide, exit) = with_exit(|file| {
        let three = file.nodes.push(Node::IntNode111 { value: 3 });
        let doubled = |node, _| file.nodes.push(Node::Node2Node127 { node1: Some(node), node2: Some(node) });
        Some((0..60).fold(three, doubled))
    });
    let mut parts = Vec::new();
    edit::add_parts(&wide.exit(exit).unwrap().condition, Vec::new(), &mut parts);
    assert!((1000..1100).contains(&parts.len()), "{}", parts.len());
    let (_, constant) = parts.iter().find(|(part, _)| part.kind == Kind::Constant).unwrap();
    wide.set_exit_constant(exit, constant, 4).unwrap();
    fxr1_mut(&mut wide).duplicate_exit(exit).unwrap();
    let ints = fxr1(&wide).file().nodes.iter().filter(|(_, node)| matches!(node, Node::IntNode111 { value: 4 }));
    assert_eq!(ints.count(), 2);
}

/// Many calls in each other, with few objects.
#[test]
fn deep_calls_are_shown() {
    let mut file = alone(DS1);
    let state = first_state(&file);
    let mut list = container(&mut file, &[]);
    for _ in 0..5000 {
        let next = file.nodes.push(call(3, Some(list)));
        list = container(&mut file, &[next, next]);
    }
    add_action(&mut file, state, list);
    let mut effect = FxEffect::from(open_own(file));
    assert_eq!(usage::actions(&effect).len(), 5003);
    // Each has its key, which has those above it, so the texts of so many would be too long here
    let action = effect.states()[0].actions[0];
    fxr1_mut(&mut effect).duplicate_action(action).unwrap();
    assert_eq!(usage::actions(&effect).len(), 10004);
}

/// C# fails to show an effect with an empty value.
#[test]
fn empty_values_are_shown() {
    let mut file = alone(DS1R);
    let state = first_state(&file);
    let int = file.nodes.push(Node::IntNode { value: 1 });
    let empty_wrapper = file.nodes.push(Node::FloatWrapNode82 { node: None, value: 1.0 });
    let list = container(&mut file, &[int, empty_wrapper]);
    file.containers.get_mut(list).unwrap().nodes.insert(0, None);
    add_action(&mut file, state, list);
    add_exit(&mut file, state, None, None);
    let mut effect = FxEffect::from(open_own(file));
    let action = effect.states()[0].actions[0];
    let first = effect.to_bytes().unwrap();
    let snapshot = effect.snapshot(action).unwrap();
    let values = effect.values(action).unwrap();
    assert_eq!((values[0].is_stored, &values[0].file_type, &values[0].content), (false, &None, &FxContent::Nothing));
    assert_eq!((values[2].is_stored, &values[2].content), (true, &FxContent::Nothing));
    assert_eq!(values.iter().map(|value| &value.name).collect::<Vec<_>>(), ["param00", "param01", "param02"]);
    assert!(effect.value(action, ValuePath { index: 2, inner: 1 }).is_none());
    for path in [ValuePath::from(0), ValuePath { index: 2, inner: 1 }] {
        assert!(effect.set_numbers(action, path, &[]).is_err() && effect.set_list(action, path, &[]).is_err());
    }
    effect.set_numbers(action, 1, &[2.0]).unwrap();
    effect.restore(&snapshot).unwrap();
    assert_eq!(effect.to_bytes().unwrap(), first);
    assert_eq!(fx_model::flatten(&effect)[&format!("State 0/Action {TYPE}/0 param00")], "(not stored)");

    let exit = effect.states()[0].transitions[0].clone();
    assert_eq!((exit.condition.kind, exit.condition.index), (Kind::Unknown, -1));
    assert!(effect.set_exit_operator(exit.id, &[], "==").is_err());
    assert!(effect.set_exit_constant(exit.id, &[], 1).is_err());
}

#[test]
fn files_without_a_root_are_empty() {
    let mut other = alone(DS1);
    let number = other.nodes.push(Node::IntNode { value: 1 });
    other.root = Some(number);
    // An object of another file
    let missing = Fxr1 { root: Some(number), ..Fxr1::default() };
    for (file, has_root) in [(Fxr1::default(), false), (missing, false), (other, true)] {
        let mut effect = FxEffect::from(open_own(file.clone()));
        assert_eq!(effect.root().is_some(), has_root);
        assert!(effect.states().is_empty() && effect.variants().is_empty());
        assert!(usage::actions(&effect).is_empty() && usage::targets(&effect).is_empty());
        assert!(fx_model::flatten(&effect).len() <= 6);
        effect.set_effect_id(3);
        assert_eq!(effect.effect_id(), -1);
        assert_eq!(fxr1(&effect).file(), &file);
        if let Some(root) = effect.root() {
            let node = effect.node(root).unwrap();
            assert_eq!((node.kind, node.type_id, node.states), (FxNodeKind::Unknown, 1, None));
            assert!(fxr1_mut(&mut effect).add_state(root).is_err());
        }
    }
}

/// A value whose number is a byte keeps the low bits of one that doesn't fit, as in C#.
#[test]
fn numbers_that_do_not_fit_are_as_in_csharp() {
    let (mut effect, action) = with_values(DS1, &[Node::IntNode { value: 1 }, Node::FloatNode { value: 1.0 }]);
    for (shown, stored) in [(2.5, 2.0), (3.5, 4.0), (1e20, i32::MAX.into()), (f64::NAN, 0.0), (-1e20, i32::MIN.into())]
    {
        effect.set_numbers(action, 0, &[shown]).unwrap();
        assert_eq!(numbers(&effect, action, 0), [stored]);
    }
    effect.set_numbers(action, 1, &[0.1]).unwrap();
    assert_eq!(numbers(&effect, action, 1), [f64::from(0.1f32)]);
    let mut records = FxEffect::from(open_own(crate::stored("names_DS1")));
    let is_lifetime = |id: &ItemId| records.action(*id).unwrap().name.as_deref() == Some("SetLifetime");
    let lifetime = actions(&records).into_iter().find(is_lifetime).unwrap();
    let index = records.find_value(lifetime, "Unk5").unwrap().index;
    for (shown, stored) in [(258.0, 2.0), (-1.0, 255.0), (1e20, 255.0), (7.0, 7.0)] {
        records.set_numbers(lifetime, index, &[shown]).unwrap();
        assert_eq!(numbers(&records, lifetime, index), [stored]);
    }
}

/// A node of a condition that is also in another one stays the same one until its operator is changed.
#[test]
fn shared_conditions_are_only_split_by_a_change() {
    let mut file = alone(DS1);
    let state = first_state(&file);
    let tick = file.nodes.push(Node::EmptyNode112 {});
    let shared = file.nodes.push(Node::Node2Node124 { node1: Some(tick), node2: Some(tick) });
    let not = file.nodes.push(Node::NodeNode128 { node: Some(shared) });
    [shared, not].into_iter().for_each(|node| _ = add_exit(&mut file, state, None, Some(node)));
    let mut effect = FxEffect::from(open_own(file));
    let first = effect.to_bytes().unwrap();
    let [(plain, _), (inverted, _)] = exits(&effect)[..] else { panic!() };
    let snapshot = effect.snapshot(inverted).unwrap();
    effect.set_exit_operator(inverted, &[0], "==").unwrap();
    assert_eq!(effect.to_bytes().unwrap(), first);
    effect.set_exit_operator(inverted, &[0], "<").unwrap();
    assert_eq!(effect.exit(inverted).unwrap().condition.operands[0].operator, Some("<"));
    assert_eq!(effect.exit(plain).unwrap().condition.operator, Some("=="));
    assert!(effect.to_bytes().unwrap().len() > first.len());
    effect.restore(&snapshot).unwrap();
    assert_eq!(effect.to_bytes().unwrap(), first);
}

/// A root isn't a part of a condition, even if one refers to it. So undoing a change of the condition leaves its states.
#[test]
fn a_condition_is_without_the_root() {
    let (mut effect, exit) = with_exit(|file| {
        let root = file.root;
        Some(file.nodes.push(Node::NodeNode128 { node: root }))
    });
    let condition = effect.exit(exit).unwrap().condition;
    assert_eq!((condition.operands[0].kind, condition.operands[0].index), (Kind::Unknown, 133));
    let snapshot = effect.snapshot(exit).unwrap();
    let root = effect.root().unwrap();
    fxr1_mut(&mut effect).add_state(root).unwrap();
    effect.restore(&snapshot).unwrap();
    assert_eq!(effect.states().len(), 2);
}

/// Action data also says which container it is of. A copy of another one that has it is without that.
#[test]
fn copies_have_only_what_they_need() {
    let mut file = crate::stored("names_DS1");
    let state = first_state(&file);
    let (data, action_data) = file.action_data.iter().next().map(|(id, data)| (id, data.clone())).unwrap();
    assert!(action_data.parent_container.is_some());
    let list = container(&mut file, &[]);
    file.containers.get_mut(list).unwrap().action_data = Some(data);
    add_action(&mut file, state, list);
    let mut effect = open_own(file);
    let action = *FxEffect::from(effect.clone()).states()[0].actions.last().unwrap();
    let count = |effect: &sb_fxmodel::fx_model::Fxr1Effect| {
        (effect.file().containers.len(), effect.file().action_data.len(), effect.file().actions.len())
    };
    let before = count(&effect);
    effect.duplicate_action(action).unwrap();
    assert_eq!(count(&effect), (before.0 + 1, before.1 + 1, before.2 + 1));
}

/// So many values in each other are still shown, and the innermost can be changed or is called.
#[test]
fn many_wrappers_are_shown() {
    for (count, is_shown) in [(32, true), (33, false)] {
        for node in [Node::IntNode { value: 1 }, call(3, None)] {
            let mut file = alone(BB);
            let state = first_state(&file);
            let inner = file.nodes.push(node.clone());
            let wrap = |inner, _| file.nodes.push(Node::FloatWrapNode82 { node: Some(inner), value: 1.0 });
            let outer = (0..count).fold(inner, wrap);
            let list = container(&mut file, &[outer]);
            add_action(&mut file, state, list);
            let mut effect = FxEffect::from(open_own(file));
            let action = effect.states()[0].actions[0];
            let is_call = matches!(node, Node::EffectCallNode { .. });
            assert_eq!(effect.action(action).unwrap().calls.len(), usize::from(is_shown && is_call));
            let path = ValuePath { index: 0, inner: count };
            assert_eq!(effect.value(action, path).is_some(), is_shown);
            let beyond = ValuePath { index: 0, inner: count + 1 };
            assert!(effect.set_numbers(action, beyond, &[1.0]).is_err());
            assert_eq!(effect.set_numbers(action, path, &[1.0]).is_ok(), is_shown && !is_call);
        }
    }
}

/// The exits that lead to a state that is removed from one place, but is still in another, stay as they are.
#[test]
fn exits_to_a_state_that_is_still_there_stay() {
    let (mut file, [a, b]) = two_roots(DS1);
    let shared = states(&file, a)[1];
    let from = [states(&file, a)[0], states(&file, b)[0]];
    let mut add = |root, state| {
        let Some(Node::EffectCreateNode133 { states, .. }) = file.nodes.get_mut(root) else { panic!() };
        states.push(state);
    };
    add(a, shared);
    add(b, shared);
    let condition = Some(file.nodes.push(Node::EmptyNode112 {}));
    let exits = from.map(|state| add_exit(&mut file, state, Some(shared), condition));
    let mut effect = FxEffect::from(open_own(file));
    let shared = nodes(&effect)[1].states.as_ref().unwrap()[1].id;
    let targets = |effect: &FxEffect| exits.map(|id| fxr1(effect).file().transitions.get(id).unwrap().target_state);
    let [target, _] = targets(&effect);
    // Still twice in the first root, then only in the second one, then gone
    for expected in [[target, target], [None, target]] {
        fxr1_mut(&mut effect).remove_state(shared).unwrap();
        assert_eq!(targets(&effect), expected);
        assert!(effect.state(shared).is_some());
    }
    fxr1_mut(&mut effect).remove_state(shared).unwrap();
    assert_eq!(targets(&effect), [None, None]);
    assert!(effect.state(shared).is_none());
    effect.to_bytes().unwrap();
}

/// A file with left-overs from memory that no other has is only read without asserts. It can be put back like any other.
#[test]
fn a_file_with_other_garbage_is_put_back() {
    let mut file = crate::file("fxr1-ds1r_small");
    let first = file.to_bytes().unwrap();
    let with_garbage = |at: &i64| {
        file.garbage = [(*at, 0x12345678)].into();
        file.to_bytes().unwrap() != first
    };
    // After the header, whose place of the root is a number of 64 bits
    let at = (16..first.len() as i64).step_by(4).find(with_garbage).unwrap();
    file.garbage = [(at, 0x12345678)].into();
    let bytes = file.to_bytes().unwrap();
    assert!(Fxr1::from_bytes(&bytes).is_err());
    let mut effect = FxEffect::from(open_own(Fxr1::from_bytes_with(&bytes, true).unwrap()));
    effect.set_effect_id(77);
    effect.restore_file(&bytes).unwrap();
    assert_eq!(effect.to_bytes().unwrap(), bytes);
}

/// A new operator gives an exit another node, which an effect from before it doesn't have.
#[test]
fn an_operator_is_changed_again_in_an_effect_from_before() {
    let (mut effect, exit) = with_exit(|file| {
        let tick = Some(file.nodes.push(Node::EmptyNode112 {}));
        Some(file.nodes.push(Node::Node2Node123 { node1: tick, node2: tick }))
    });
    let before = effect.clone();
    effect.set_exit_operator(exit, &[], "==").unwrap();
    let (after, bytes) = (effect.snapshot(exit).unwrap(), effect.to_bytes().unwrap());
    effect = before;
    effect.restore(&after).unwrap();
    assert_eq!(effect.exit(exit).unwrap().condition.operator, Some("=="));
    assert_eq!(effect.to_bytes().unwrap(), bytes);
}

/// An action that refers to a container that isn't there can't be a template, nor be listed as one.
#[test]
fn a_damaged_action_is_no_template() {
    let mut file = alone(DS1);
    let state = first_state(&file);
    add_action(&mut file, state, ContainerId::new(999));
    let mut templates = Fxr1Templates::new();
    assert!(templates.add(&file).is_err());
    assert!(templates.actions().is_empty());
}

/// It isn't shown as a node, but the comparison tells where it is.
#[test]
fn an_empty_place_in_the_list_of_roots_is_compared() {
    let with_empty = |place: Option<usize>| {
        let (mut file, _) = two_roots(DS1);
        let top = file.root.unwrap();
        let Some(Node::EffectCreateNode134 { nodes, .. }) = file.nodes.get_mut(top) else { panic!() };
        place.into_iter().for_each(|place| nodes.insert(place, None));
        FxEffect::from(open_own(Fxr1::from_bytes(&file.to_bytes().unwrap()).unwrap()))
    };
    let effects = [None, Some(0), Some(2)].map(with_empty);
    for (i, j) in [(0, 1), (0, 2), (1, 2)] {
        let different = fx_model::diff(&effects[i], &effects[j]);
        assert_eq!(different.iter().map(|line| &line.key).collect::<Vec<_>>(), ["Root/Header"]);
    }
}
