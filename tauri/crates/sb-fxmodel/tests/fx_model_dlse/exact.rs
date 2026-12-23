//! What is better than in C# on purpose, and what is refused.

use crate::support::Rng;
use crate::text::{self, actions, whole};
use crate::{edit, file, make, open_own, with_action};
use sb_fx::ffxdlse::{
    Action, Evaluatable, EvaluatableBody, FfxDlse, FxEffect as Effect, Param, ParamBody, ParamList, PrimitiveColor,
    State, StreamFormat, TickFloat, TickInt, Trigger, Variant, MAX_DEPTH,
};
use sb_fxmodel::fx_model::{
    self, usage, DlseEffect, DlseTemplates, FxContent, FxEffect, FxExpressionKind, FxItemKind, ItemId, ValuePath,
};
use sb_io::SoulsFile;
use std::collections::HashSet;

fn wrapped(body: ParamBody, float: f32) -> Param {
    ParamBody::Param82 { param: Box::new(body.into()), float }.into()
}

/// An effect of DS2 with an action, and the action.
fn with_params(params: Vec<Param>) -> (FxEffect, ItemId) {
    let effect = FxEffect::from(open_own(with_action(StreamFormat::DS2, 424242, ParamList::new(params))));
    let action = effect.states()[0].actions[0];
    (effect, action)
}

fn dlse(effect: &FxEffect) -> &DlseEffect {
    let FxEffect::Dlse(effect) = effect else { panic!() };
    effect
}

fn dlse_mut(effect: &mut FxEffect) -> &mut DlseEffect {
    let FxEffect::Dlse(effect) = effect else { panic!() };
    effect
}

fn curve(effect: &FxEffect, action: ItemId, path: impl Into<ValuePath>) -> sb_fx::fxr3::FxrCurve {
    let FxContent::Curve(content) = effect.value(action, path).unwrap().content else { panic!() };
    content.curve
}

/// C# rounds all ints of a sequence when one key changes, and leaves them so when that is undone.
#[test]
fn large_ints_of_a_sequence_stay() {
    let ints = |effect: &FxEffect, action| match &dlse(effect).params(action).unwrap().params[0].body {
        ParamBody::Param5 { tick_ints } => tick_ints.iter().map(|key| key.int).collect::<Vec<_>>(),
        ParamBody::Param1 { int } => vec![*int],
        body => panic!("{body:?}"),
    };
    let keys = [(0.0, 16777217), (1.0, 5), (2.0, i32::MAX - 1)].map(|(tick, int)| TickInt { tick, int });
    let (mut effect, action) = with_params(vec![ParamBody::Param5 { tick_ints: keys.to_vec() }.into()]);
    let (first, before) = (effect.to_bytes().unwrap(), effect.snapshot(action).unwrap());

    let mut shown = curve(&effect, action, 0);
    shown.keyframes[1].value[0] = 6.5;
    effect.set_curve(action, 0, &shown).unwrap();
    assert_eq!(ints(&effect, action), [16777217, 6, i32::MAX - 1]);
    shown.keyframes.remove(0);
    effect.set_curve(action, 0, &shown).unwrap();
    assert_eq!(ints(&effect, action), [6, i32::MAX - 1]);
    // Another number with the same key, and another key with the same number
    shown.keyframes[0].value[0] = 1e20;
    shown.keyframes[1].position = 3.0;
    effect.set_curve(action, 0, &shown).unwrap();
    assert_eq!(ints(&effect, action), [i32::MAX, i32::MAX - 1]);
    effect.restore(&before).unwrap();
    assert_eq!(effect.to_bytes().unwrap(), first);

    dlse_mut(&mut effect).change_type(action, 0, 1).unwrap();
    assert_eq!(ints(&effect, action), [16777217]);
    // It isn't the value of the snapshot any more
    assert!(effect.restore(&before).is_err());
    dlse_mut(&mut effect).change_type(action, 0, 5).unwrap();
    assert_eq!(ints(&effect, action), [16777217]);
}

/// C# doesn't put back what a wrapped value has inside.
#[test]
fn wrapped_values_are_changed_and_put_back() {
    let color = PrimitiveColor::new(1.0, 2.0, 3.0, 4.0);
    let twice = ParamBody::Param84 { param: Box::new(wrapped(ParamBody::Param7 { float: 1.0 }, 2.0)), color };
    let (mut effect, action) = with_params(vec![twice.into()]);
    let (first, before) = (effect.to_bytes().unwrap(), effect.snapshot(action).unwrap());
    let inner = ValuePath { index: 0, inner: 2 };
    assert_eq!(effect.value(action, inner).unwrap().content, FxContent::Numbers(vec![1.0]));
    assert!(effect.value(action, ValuePath { index: 0, inner: 3 }).is_none());
    effect.set_numbers(action, inner, &[5.0]).unwrap();
    assert_eq!(effect.value(action, inner).unwrap().content, FxContent::Numbers(vec![5.0]));
    let lines = fx_model::flatten(&effect);
    assert_eq!(lines["State 0/Action 424242/0 param00"], "[ParamRGBA] [ParamFloat] [Float] 5 * 2 * 1 2 3 4");
    assert_ne!(effect.to_bytes().unwrap(), first);
    effect.restore(&before).unwrap();
    assert_eq!(effect.to_bytes().unwrap(), first);
}

/// A call is an item of its own, so a snapshot of what calls it leaves its values as they are.
#[test]
fn a_snapshot_is_without_the_calls() {
    let call = |id, float| ParamBody::Param38 {
        action_id: id,
        param_list: ParamList::new(vec![ParamBody::Param7 { float }.into()]),
    };
    let (mut effect, action) =
        with_params(vec![call(2, 1.0).into(), wrapped(call(3, 1.0), 2.0), ParamBody::Param1 { int: 1 }.into()]);
    let first = effect.to_bytes().unwrap();
    let calls = effect.action(action).unwrap().calls;
    let snapshots = [action, calls[0], calls[1]].map(|id| effect.snapshot(id).unwrap());
    effect.set_numbers(action, 2, &[2.0]).unwrap();
    effect.set_numbers(calls[0], 0, &[3.0]).unwrap();
    effect.set_numbers(calls[1], 0, &[4.0]).unwrap();
    effect.restore(&snapshots[0]).unwrap();
    let number = |effect: &FxEffect, id, index| effect.value(id, index).unwrap().content;
    assert_eq!(number(&effect, action, 2), FxContent::Numbers(vec![1.0]));
    assert_eq!(number(&effect, calls[1], 0), FxContent::Numbers(vec![4.0]));
    snapshots[1..].iter().for_each(|snapshot| effect.restore(snapshot).unwrap());
    assert_eq!(effect.to_bytes().unwrap(), first);
    assert_eq!(dlse(&effect).action(action).unwrap().id, 424242);
    assert!(dlse(&effect).action(calls[0]).is_none() && dlse(&effect).call(action).is_none());
    assert_eq!(dlse(&effect).call(calls[1]), Some(&dlse(&effect).params(action).unwrap().params[1]));
}

/// The ids in another effect can be the same.
#[test]
fn a_snapshot_of_another_action_is_refused() {
    let number = Param::from(ParamBody::Param1 { int: 1 });
    let call = Param::from(ParamBody::Param38 { action_id: 2, param_list: ParamList::default() });
    let color = Param::from(ParamBody::Param15 { color: PrimitiveColor::default() });
    let lists = [vec![number.clone(), call], vec![number.clone()], vec![number.clone(), color], vec![number; 2]];
    let effects = lists.map(with_params);
    for (i, (from, action)) in effects.iter().enumerate() {
        let snapshot = from.snapshot(*action).unwrap();
        for (j, (to, _)) in effects.iter().enumerate() {
            let mut to = to.clone();
            let first = to.to_bytes().unwrap();
            assert_eq!(to.restore(&snapshot).is_ok(), i == j, "{i} {j}");
            assert_eq!(to.to_bytes().unwrap(), first);
        }
    }
}

/// The keys that differ after a change.
fn differences(effect: &FxEffect, change: impl FnOnce(&mut Effect)) -> Vec<String> {
    let mut file = dlse(effect).file().clone();
    change(&mut file.effect);
    let differences = fx_model::diff(effect, &open_own(file).into());
    differences.into_iter().map(|difference| difference.key).collect()
}

#[test]
fn the_comparison_sees_every_change() {
    let list = ParamList::new(vec![ParamBody::Param7 { float: 1.0 }.into()]);
    let (effect, _) = with_params(vec![
        wrapped(ParamBody::Param79 { int1: 1, int2: 16777217 }, 1.0),
        ParamBody::Param5 { tick_ints: vec![TickInt { tick: 0.0, int: 16777217 }] }.into(),
        ParamBody::Param37 { effect_id: 5, param_list: list }.into(),
    ]);
    fn params(effect: &mut Effect) -> &mut Vec<Param> {
        &mut effect.state_map.states[0].actions[0].param_list.params
    }
    assert_eq!(differences(&effect, |_| {}), [""; 0]);
    assert_eq!(differences(&effect, |e| e.param_list2.unk04 += 1), ["Root/Action -2/Header"]);
    let float = differences(&effect, |e| {
        let ParamBody::Param82 { float, .. } = &mut params(e)[0].body else { panic!() };
        *float = 2.0;
    });
    assert_eq!(float, ["State 0/Action 424242/0 param00"]);
    let pair = differences(&effect, |e| params(e)[0] = wrapped(ParamBody::Param79 { int1: 1, int2: 16777219 }, 1.0));
    assert_eq!(pair, ["State 0/Action 424242/0 param00", "State 0/Action 424242/0 param00/Exact"]);
    let int = differences(&effect, |e| {
        params(e)[1] = ParamBody::Param5 { tick_ints: vec![TickInt { tick: 0.0, int: 16777216 }] }.into();
    });
    assert_eq!(int, ["State 0/Action 424242/1 param01/Exact"]);
    let call = differences(&effect, |e| {
        let ParamBody::Param37 { effect_id, .. } = &mut params(e)[2].body else { panic!() };
        *effect_id = 6;
    });
    assert!(call.contains(&"State 0/Action 424242/2 param02".to_string()), "{call:?}");

    let wrapper = FxEffect::from(open_own(file("ffxdlse-des_wrapper")));
    fn variant(effect: &mut Effect) -> &mut Variant {
        &mut effect.variants.as_mut().unwrap()[1]
    }
    assert_eq!(differences(&wrapper, |e| variant(e).hash ^= 1), ["Variant 1/Root/Variant"]);
    assert_eq!(differences(&wrapper, |e| variant(e).unk00 ^= 1), ["Variant 1/Root/Variant"]);
    // An effect with another id is no different for that
    assert_eq!(differences(&wrapper, |e| variant(e).effect.id ^= 1), [""; 0]);
}

/// C# can't show files that hold no effects, or such as hold effects themselves.
#[test]
fn files_with_any_number_of_effects_are_shown() {
    let mut empty = FxEffect::from(open_own(file("ffxdlse-des_wrapper_empty")));
    assert!(empty.root().is_none() && empty.states().is_empty() && empty.variants().is_empty());
    assert!(fx_model::flatten(&empty).len() <= 1 && usage::actions(&empty).is_empty());
    let first = empty.to_bytes().unwrap();
    empty.update_lists();
    assert_eq!(empty.to_bytes().unwrap(), first);
    empty.set_effect_id(12);
    assert_eq!(empty.effect_id(), 12);

    let mut nested = FxEffect::from(open_own(file("ffxdlse-des_wrapper_nested")));
    let variants = nested.variants();
    assert_eq!(nested.root(), variants[0].root);
    assert_eq!(nested.states(), variants[0].states);
    let roots: HashSet<_> = variants.iter().map(|variant| variant.root.unwrap()).collect();
    assert_eq!(roots.len(), variants.len());
    for (i, variant) in variants.iter().enumerate() {
        assert_eq!(dlse(&nested).place(variant.root.unwrap()).unwrap().index, i);
        let state = dlse_mut(&mut nested).add_state(variant.root.unwrap()).unwrap();
        assert_eq!(nested.variants()[i].states.last().unwrap().id, state);
    }
    nested.set_effect_id(12);
    assert!(nested.variants().iter().all(|variant| variant.effect_id == 12));
    let again = open_own(FfxDlse::from_bytes(&nested.to_bytes().unwrap()).unwrap()).into();
    assert_eq!(text::effect(&nested), text::effect(&again));
}

/// C# only finds calls that aren't wrapped.
#[test]
fn wrapped_calls_are_found() {
    let call = |id| ParamBody::Param37 { effect_id: id, param_list: ParamList::default() };
    let (mut effect, action) = with_params(vec![wrapped(call(3), 1.0), call(3).into(), call(4).into()]);
    assert_eq!(effect.action(action).unwrap().calls.len(), 3);
    assert_eq!(dlse_mut(&mut effect).retarget_calls(3, 9), 2);
    let mut targets = usage::targets(&effect);
    targets.sort_unstable();
    assert_eq!(targets, [4, 9]);
    assert_eq!(dlse_mut(&mut effect).complete_lists(), 3);
    let set = &dlse(&effect).file().effect.resource_set;
    assert_eq!((&set.vector4, &set.vector5), (&vec![424242], &vec![4, 9]));

    // As in C#, they aren't counted for what new actions start as
    let action = |id| ParamBody::Param38 { action_id: id, param_list: ParamList::default() };
    let (effect, _) = with_params(vec![wrapped(action(3), 1.0), action(4).into()]);
    let mut templates = DlseTemplates::new(StreamFormat::DS2);
    templates.add(dlse(&effect).file()).unwrap();
    assert_eq!(templates.actions().into_iter().collect::<Vec<_>>(), [(424242, 1), (4, 1)]);
}

#[test]
fn a_restored_file_has_new_items() {
    for name in ["random-1", "random-6", "random-9"] {
        let mut effect = FxEffect::from(open_own(file(name)));
        let ids = |effect: &FxEffect| {
            let mut ids = HashSet::new();
            for one in whole(effect) {
                ids.extend(one.root);
                ids.extend(one.states.iter().map(|s| s.id));
                ids.extend(one.states.iter().flat_map(|s| &s.transitions).map(|t| t.id));
                ids.extend(actions(effect, &one));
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
        assert!(effect.action(action).is_none() && effect.values(action).is_none() && effect.kind_of(action).is_none());
        assert!(effect.restore(&snapshot).is_err());
        assert!(effect.set_numbers(action, 0, &[1.0]).is_err());
    }
}

#[test]
fn wrong_changes_of_values_are_refused() {
    let (mut effect, action) = with_params(vec![
        ParamBody::Param15 { color: PrimitiveColor::default() }.into(),
        ParamBody::Param2 { ints: vec![1] }.into(),
        ParamBody::Param44 { unk04: 1, arg_index: 2 }.into(),
        ParamBody::Param13 { tick_float3s: Vec::new() }.into(),
        ParamBody::Param7 { float: f32::from_bits(0x7F800001) }.into(),
        ParamBody::Param9 { tick_floats: vec![TickFloat { tick: 0.0, float: f32::from_bits(0x7F800001) }] }.into(),
    ]);
    let first = effect.to_bytes().unwrap();
    for numbers in [&[1.0; 3][..], &[1.0; 5], &[]] {
        assert!(effect.set_numbers(action, 0, numbers).is_err());
    }
    for index in [1, 2, 3, 5, 6, usize::MAX] {
        assert!(effect.set_numbers(action, index, &[1.0]).is_err());
    }
    assert!(effect.set_numbers(action, ValuePath { index: 0, inner: 1 }, &[1.0; 4]).is_err());
    let shown = curve(&effect, action, 3);
    let vector = sb_fx::fxr3::FxrCurve { value_type: sb_fx::fxr3::FxrValueType::Vector4, ..shown.clone() };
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
}

#[test]
fn wrong_changes_of_exits_are_refused() {
    use sb_fx::ffxdlse::BinaryOperator::{And, LT};
    let condition = EvaluatableBody::binary(
        And,
        EvaluatableBody::not(EvaluatableBody::Evaluatable2 { unk00: 1, arg_index: 2 }),
        EvaluatableBody::binary(LT, EvaluatableBody::CurrentTick, EvaluatableBody::Constant { value: 3 }),
    );
    let mut file = FfxDlse::default();
    let state = State { triggers: vec![Trigger::new(-1, condition)], ..State::default() };
    file.effect.state_map.states = vec![state, State::default()];
    let mut effect = FxEffect::from(open_own(file));
    let exit = effect.states()[0].transitions[0].id;
    let first = effect.to_bytes().unwrap();

    let mut parts = Vec::new();
    edit::add_parts(&effect.exit(exit).unwrap().condition, Vec::new(), &mut parts);
    parts.extend([vec![2], vec![0, 1], vec![1, 1, 0], vec![usize::MAX]].map(|part| (FxExpressionKind::Unknown, part)));
    for (kind, part) in &parts {
        let is_binary = matches!(kind, FxExpressionKind::And | FxExpressionKind::Compare);
        assert_eq!(effect.clone().set_exit_operator(exit, part, "&&").is_ok(), *kind == FxExpressionKind::And);
        assert_eq!(effect.clone().set_exit_operator(exit, part, "!=").is_ok(), *kind == FxExpressionKind::Compare);
        assert!(effect.clone().set_exit_operator(exit, part, "").is_err());
        assert_eq!(effect.clone().set_exit_constant(exit, part, 1).is_ok(), *kind == FxExpressionKind::Constant);
        let is_argument = *kind == FxExpressionKind::ArgumentA;
        assert_eq!(effect.clone().set_exit_argument(exit, part, 1, 2).is_ok(), is_argument && !is_binary);
    }
    for state in [2, usize::MAX, u32::MAX as usize] {
        assert!(effect.set_exit_target(exit, state).is_err());
    }
    let action = effect.node(effect.root().unwrap()).unwrap().actions[0];
    assert!(effect.set_exit_target(action, 0).is_err() && effect.set_exit_constant(action, &[], 0).is_err());
    assert_eq!(effect.to_bytes().unwrap(), first);
    effect.set_exit_target(exit, 1).unwrap();
    assert_eq!(effect.exit(exit).unwrap().target_state, 1);
}

#[test]
fn wrong_changes_of_structure_are_refused() {
    let call = Param::from(ParamBody::Param38 { action_id: 7, param_list: ParamList::default() });
    let number = Param::from(ParamBody::Param1 { int: 1 });
    let mut file = with_action(StreamFormat::DS2, 1, ParamList::new(vec![call.clone()]));
    file.effect.param_list1.params = vec![call.clone(), call.clone()];
    file.effect.state_map.states[0].actions.push(Action::new(2, vec![call.clone(), number.clone()]));
    let mut effect = open_own(file);
    let model = FxEffect::from(effect.clone());
    let (state, root) = (model.states()[0].clone(), model.root().unwrap());
    let own_list = model.node(root).unwrap().actions[0];
    let [calls, mixed] = state.actions[..] else { panic!() };
    let first = effect.file().clone();

    assert!(effect.is_call_list(calls));
    assert!([own_list, mixed, root, state.id].into_iter().all(|id| !effect.is_call_list(id)));
    let only_call = model.action(calls).unwrap().calls[0];
    let of_own_list = model.action(own_list).unwrap().calls[0];
    for id in [only_call, own_list, of_own_list, model.action(mixed).unwrap().calls[0], state.id, root] {
        assert!(effect.remove_action(id).is_err());
    }
    for id in [own_list, of_own_list, state.id, root] {
        assert!(effect.duplicate_action(id).is_err() && effect.move_action(id, 0).is_err());
    }
    assert!(effect.insert_call(calls, 0, number.clone()).is_err());
    assert!(effect.insert_call(calls, 0, wrapped(call.body.clone(), 1.0)).is_err());
    assert!(effect.insert_call(mixed, 0, call.clone()).is_err());
    assert!(effect.insert_call(state.id, 0, call.clone()).is_err());
    assert!(effect.insert_action(calls, 0, Action::default()).is_err());
    assert!(effect.insert_exit(root, 0, Trigger::new(-1, EvaluatableBody::CurrentTick)).is_err());
    assert!(effect.add_state(state.id).is_err() && effect.duplicate_state(root).is_err());
    assert!(effect.remove_state(state.id).is_err() && effect.exits_into(root).is_err());
    assert!(effect.duplicate_exit(calls).is_err() && effect.remove_exit(state.id).is_err());
    assert!(effect.type_choices(root, 0).is_empty() && effect.type_choices(calls, 9).is_empty());
    assert!(effect.change_type(mixed, 2, 1).is_err() && effect.change_type(mixed, 1, 7).is_err());
    assert!(effect.change_type(root, 0, 1).is_err() && !effect.can_change_type(root, 0, 1));
    assert_eq!(effect.file(), &first);

    // A call that is the only one can still get another beside it
    let added = effect.insert_call(calls, 0, call).unwrap();
    assert_eq!(effect.place(added).unwrap().index, 0);
    assert_eq!(effect.place(only_call).unwrap().index, 1);
    effect.move_action(added, usize::MAX).unwrap();
    assert_eq!(effect.place(only_call).unwrap().index, 0);
    effect.remove_action(only_call).unwrap();
    assert_eq!(FxEffect::from(effect.clone()).action(calls).unwrap().calls, [added]);

    let wrapper = make::random(6);
    let mut effect = open_own(wrapper);
    let variants = FxEffect::from(effect.clone()).variants();
    let states: Vec<ItemId> = variants.iter().filter_map(|variant| Some(variant.states.first()?.id)).collect();
    assert!(effect.swap_states(states[0], states[1]).is_err());
}

fn deep_call(depth: usize) -> Param {
    let innermost = Param::from(ParamBody::Param1 { int: 1 });
    (0..depth)
        .fold(innermost, |param, _| ParamBody::Param38 { action_id: 1, param_list: ParamList::new(vec![param]) }.into())
}

/// A file only has so many levels, so nothing gets more of them.
#[test]
fn what_is_too_deep_is_refused() {
    let depth = (1..).find(|&depth| {
        let mut file = FfxDlse::default();
        file.effect.param_list1.params = vec![deep_call(depth + 1)];
        file.to_bytes().is_err()
    });
    let depth = depth.unwrap();
    assert!(depth < MAX_DEPTH);
    let mut effect = open_own(with_action(StreamFormat::DS2, 1, ParamList::new(vec![deep_call(depth - 1)])));
    let model = FxEffect::from(effect.clone());
    text::effect(&model);
    fx_model::flatten(&model);
    let state = model.states()[0].clone();
    let mut deepest = state.actions[0];
    while effect.is_call_list(deepest) {
        let call = FxEffect::from(effect.clone()).action(deepest).unwrap().calls[0];
        if !effect.is_call_list(call) {
            break;
        }
        deepest = call;
    }
    let first = effect.file().clone();
    assert!(effect.insert_call(deepest, 0, deep_call(5)).is_err());
    assert!(effect.insert_call(state.actions[0], 0, deep_call(200)).is_err());
    assert!(effect.insert_action(state.id, 0, Action::new(1, vec![deep_call(200)])).is_err());
    let condition =
        (0..200).fold(EvaluatableBody::CurrentTick, |body, _| EvaluatableBody::not(Evaluatable::from(body)));
    assert!(effect.insert_exit(state.id, 0, Trigger::new(-1, condition)).is_err());
    assert_eq!(effect.file(), &first);
    assert_eq!(FxEffect::from(effect.clone()).states()[0], state);
    effect.insert_call(deepest, 0, deep_call(1)).unwrap();
    effect.file().to_bytes().unwrap();
}

/// DES doesn't have all types of DS2, and has its own numbers for them.
#[test]
fn types_of_the_other_game_are_refused() {
    let list = ParamList::new(vec![ParamBody::Param7 { float: 1.0 }.into()]);
    let mut effect = open_own(with_action(StreamFormat::DES, 1, list));
    let model = FxEffect::from(effect.clone());
    let (state, action) = (model.states()[0].id, model.states()[0].actions[0]);
    for file_type in [12, 15, 0, -1, i32::MAX] {
        assert!(effect.change_type(action, 0, file_type).is_err(), "{file_type}");
    }
    assert!(effect.insert_action(state, 0, Action::new(1, vec![wrapped(ParamBody::Param1 { int: 1 }, 1.0)])).is_err());
    let color = ParamBody::Param15 { color: PrimitiveColor::default() };
    let added = effect.insert_action(state, 0, Action::new(1, vec![color.into()])).unwrap();
    assert_eq!(effect.params(added).unwrap().params[0].file_type, Some(13));
    assert_eq!(FxEffect::from(effect.clone()).kind_of(added), Some(FxItemKind::Action));
}

/// Files that can only be read when asserts are ignored. Then they can also be changed, copied from and put back.
#[test]
fn unusual_files_are_shown_and_changed() {
    let names = (0..6).map(|i| format!("ds2_versions{i}")).chain(["ds2_header", "des_header"].map(String::from));
    for name in names {
        let mut effect = FxEffect::from(open_own(file(&format!("ffxdlse_lenient-{name}"))));
        let lines = text::effect(&effect);
        fx_model::flatten(&effect);
        let first = effect.to_bytes().unwrap();
        let mut rng = Rng(1);
        for action in actions(&effect, &whole(&effect)[0]) {
            let before = effect.snapshot(action).unwrap();
            for index in 0..effect.values(action).unwrap().len() {
                edit::value(&mut rng, &mut effect, action, index);
            }
            effect.restore(&before).unwrap();
        }
        assert_eq!(effect.to_bytes().unwrap(), first, "{name}");
        for state in effect.states() {
            state.actions.iter().for_each(|&id| _ = dlse_mut(&mut effect).duplicate_action(id).unwrap());
            state.transitions.iter().for_each(|t| _ = dlse_mut(&mut effect).duplicate_exit(t.id).unwrap());
        }
        effect.restore_file(&first).unwrap();
        assert_eq!(text::effect(&effect), lines);
    }
}

#[test]
fn everything_can_be_sent_as_json() {
    for seed in 0..12 {
        let effect = FxEffect::from(open_own(make::random(seed)));
        serde_json::to_string(&effect.variants()).unwrap();
        for one in whole(&effect) {
            serde_json::to_string(&one).unwrap();
            serde_json::to_string(&effect.node(one.root.unwrap())).unwrap();
            for action in actions(&effect, &one) {
                serde_json::to_string(&effect.action(action)).unwrap();
                serde_json::to_string(&effect.values(action)).unwrap();
            }
        }
    }
}
