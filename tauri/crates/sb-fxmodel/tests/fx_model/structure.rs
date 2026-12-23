//! Changes of what an effect consists of: the same files as C#, and the same items and ids after undoing them.

use crate::support::{fxr_schema, hash, rows, Rng};
use crate::{action_ids, file, game, game_of, open, GAMES};
use sb_fx::fxr3::{FxrAction, FxrConfig, FxrGame, FxrNode};
use sb_fxmodel::fx_model::{FxEffect, FxItemKind, FxrChange, FxrEffect, ItemId, NodeIds};
use sb_io::{Result, SoulsFile};
use std::collections::HashSet;

/// All there is to know of an effect: undoing has to bring all of it back.
pub type Everything = (Vec<u8>, NodeIds, Vec<(ItemId, Vec<ItemId>)>);

pub fn everything(effect: &FxrEffect) -> Everything {
    check_ids(effect);
    (effect.fxr().to_bytes().unwrap(), effect.node_ids().clone(), state_ids(effect))
}

pub fn state_ids(effect: &FxrEffect) -> Vec<(ItemId, Vec<ItemId>)> {
    let states = FxEffect::from(effect.clone()).states();
    states.into_iter().map(|state| (state.id, state.transitions.iter().map(|exit| exit.id).collect())).collect()
}

/// Every item has an id of its own, which leads to it.
fn check_ids(effect: &FxrEffect) {
    let mut seen = HashSet::new();
    let mut check = |id: ItemId, kind, parent: Option<ItemId>, index| {
        assert!(seen.insert(id), "{id:?} is there twice");
        let place = effect.place(id).unwrap();
        assert_eq!((place.kind, place.parent, place.index), (kind, parent, index));
    };
    let mut stack = vec![(&effect.fxr().root, effect.node_ids(), None, 0)];
    while let Some((node, ids, parent, index)) = stack.pop() {
        check(ids.id, FxItemKind::Node, parent, index);
        assert!(std::ptr::eq(effect.node(ids.id).unwrap(), node));
        assert_eq!(ids.actions.len(), node.actions.len());
        for (i, &id) in ids.actions.iter().enumerate() {
            check(id, FxItemKind::Action, Some(ids.id), i);
            assert!(std::ptr::eq(effect.action(id).unwrap(), &node.actions[i]));
        }
        assert_eq!(ids.configs.len(), node.configs.len());
        for (i, (ids_in, config)) in ids.configs.iter().zip(&node.configs).enumerate() {
            check(ids_in.id, FxItemKind::Config, Some(ids.id), i);
            assert!(std::ptr::eq(effect.config(ids_in.id).unwrap(), config));
            assert_eq!(ids_in.actions.len(), config.actions.len());
            for (i, &id) in ids_in.actions.iter().enumerate() {
                check(id, FxItemKind::Action, Some(ids_in.id), i);
                assert!(std::ptr::eq(effect.action(id).unwrap(), &config.actions[i]));
            }
        }
        assert_eq!(ids.children.len(), node.children.len());
        let children = node.children.iter().zip(&ids.children).enumerate();
        stack.extend(children.map(|(i, (child, child_ids))| (child, child_ids, Some(ids.id), i)));
    }
    let states = state_ids(effect);
    assert_eq!(states.len(), effect.fxr().states.len());
    for (i, ((id, exits), state)) in states.iter().zip(&effect.fxr().states).enumerate() {
        check(*id, FxItemKind::State, None, i);
        assert!(std::ptr::eq(effect.state(*id).unwrap(), state));
        assert_eq!(exits.len(), state.conditions.len());
        for (i, &exit) in exits.iter().enumerate() {
            check(exit, FxItemKind::Exit, Some(*id), i);
            assert!(std::ptr::eq(effect.exit(exit).unwrap(), &state.conditions[i]));
        }
    }
}

/// Undoes changes in the opposite order and does them again, twice, with what each step gives.
pub fn undo_and_redo(effect: &mut FxrEffect, before: &[Everything], undos: Vec<FxrChange>) {
    let mut after: Vec<Everything> = before[1..].to_vec();
    after.push(everything(effect));
    let mut undos = undos;
    for _ in 0..2 {
        let mut redos = Vec::new();
        for (undo, before) in undos.into_iter().zip(before).rev() {
            redos.push(effect.apply(undo).unwrap());
            assert!(everything(effect) == *before, "undoing isn't exact");
        }
        undos = Vec::new();
        for (redo, after) in redos.into_iter().rev().zip(&after) {
            undos.push(effect.apply(redo).unwrap());
            assert!(everything(effect) == *after, "doing it again isn't exact");
        }
    }
    let _done = effect.apply(FxrChange::group(undos)).unwrap();
    assert!(everything(effect) == before[0], "undoing all at once isn't exact");
}

fn nodes(effect: &FxrEffect) -> Vec<(ItemId, FxrNode)> {
    let mut nodes = Vec::new();
    let mut stack = vec![effect.node_ids()];
    while let Some(ids) = stack.pop() {
        nodes.push((ids.id, effect.node(ids.id).unwrap().clone()));
        stack.extend(ids.children.iter().rev());
    }
    nodes
}

fn configs(effect: &FxrEffect) -> Vec<ItemId> {
    nodes(effect).iter().flat_map(|(id, _)| configs_of(effect, *id)).collect()
}

fn configs_of(effect: &FxrEffect, node: ItemId) -> Vec<ItemId> {
    let node = FxEffect::from(effect.clone()).node(node).unwrap();
    node.configs.unwrap().iter().map(|config| config.id).collect()
}

/// Fills a config up to a slot, and gives that contents.
fn set_slot(effect: &mut FxrEffect, config: ItemId, slot: usize, contents: &FxrAction) -> Result<FxrChange> {
    let count = effect.config(config).unwrap().actions.len();
    let mut undos = Vec::new();
    if count <= slot {
        undos.push(effect.insert_actions(config, count, vec![FxrAction::default(); slot + 1 - count])?.1);
    }
    let target = effect_actions(effect, config)[slot];
    undos.push(effect.replace_action(target, contents)?);
    Ok(FxrChange::group(undos))
}

fn effect_actions(effect: &FxrEffect, config: ItemId) -> Vec<ItemId> {
    FxEffect::from(effect.clone()).config(config).unwrap().actions
}

/// A random change, as the generator does it. None if it can't be done.
pub fn change(effect: &mut FxrEffect, rng: &mut Rng) -> Option<FxrChange> {
    let nodes = nodes(effect);
    let actions = action_ids(effect);
    let configs = configs(effect);
    let kind = rng.below(8);
    let (node, other) = (&nodes[rng.below(nodes.len())], &nodes[rng.below(nodes.len())]);
    let (action, source) = (actions[rng.below(actions.len())], actions[rng.below(actions.len())]);
    let source = effect.action(source).unwrap().clone();
    let number = rng.below(6);
    let is_root = node.0 == effect.node_ids().id;
    let own_configs = configs_of(effect, node.0);
    match kind {
        0 if nodes.len() < 40 => Some(effect.insert_node(other.0, number, node.1.as_new()).unwrap().1),
        1 => effect.remove_node(node.0).ok(),
        2 => effect.move_node(node.0, other.0, number).ok(),
        3 if !is_root && nodes.len() < 40 => {
            let copy = |(_, node): &(ItemId, FxrNode)| FxrNode {
                r#type: node.r#type,
                actions: node.actions.iter().map(FxrAction::as_new).collect(),
                ..FxrNode::default()
            };
            let (ids, undo) = effect.replace_node(node.0, nodes.iter().take(number % 3).map(copy).collect()).unwrap();
            assert_eq!(ids.len(), number % 3);
            assert!(effect.node(node.0).is_none());
            Some(undo)
        }
        4 => {
            let config = FxrConfig { r#type: 1005, actions: vec![source.as_new()] };
            let (id, undo) = effect.insert_config(node.0, usize::MAX, config).unwrap();
            assert_eq!(effect.place(id).unwrap().index, own_configs.len());
            Some(undo)
        }
        5 if !own_configs.is_empty() => Some(effect.remove_config(own_configs[number % own_configs.len()]).unwrap()),
        6 if !configs.is_empty() => Some(set_slot(effect, configs[number % configs.len()], number, &source).unwrap()),
        7 => Some(effect.replace_action(action, &source).unwrap()),
        _ => None,
    }
}

#[test]
fn changes_the_structure_as_csharp_does() {
    for row in rows("structure.txt") {
        let mut effect = open(&format!("small_{}", row[0]), game(&row[0]));
        let mut rng = Rng(100 + row[1].parse::<u64>().unwrap());
        let mut before = Vec::new();
        let mut undos = Vec::new();
        for (i, expected) in row[2..].iter().enumerate() {
            let now = everything(&effect);
            let Some(undo) = change(&mut effect, &mut rng) else {
                assert_eq!(expected, "-", "{} {} {i}", row[0], row[1]);
                assert!(everything(&effect) == now);
                continue;
            };
            assert_eq!(hash(&effect.fxr().to_bytes().unwrap()), *expected, "{} {} {i}", row[0], row[1]);
            before.push(now);
            undos.push(undo);
        }
        undo_and_redo(&mut effect, &before, undos);
    }
}

/// Files whose records share data keep what they share after an undo.
#[test]
fn undoing_is_exact_in_files_that_share_data() {
    for name in ["shared_ER", "shared_AC6", "shared_NR", "mixed_ER", "mixed_NR", "memory", "unused_ER", "modifiers_ER"]
    {
        for seed in 0..6 {
            let mut effect = open(name, game_of(name));
            let mut rng = Rng(seed);
            let mut before = Vec::new();
            let mut undos = Vec::new();
            for _ in 0..8 {
                let now = everything(&effect);
                if let Some(undo) = change(&mut effect, &mut rng) {
                    before.push(now);
                    undos.push(undo);
                }
            }
            undo_and_redo(&mut effect, &before, undos);
        }
    }
}

/// An action that is replaced is still the same record, so it shares what it did if its fields are the same.
#[test]
fn a_replaced_action_shares_its_fields() {
    for row in rows("replaced.txt") {
        let mut effect = open(&row[0], game_of(&row[0]));
        let mut before = Vec::new();
        let mut undos = Vec::new();
        // C# has other lists then, which no longer share their numbers
        let mut actions = action_ids(&effect);
        actions.retain(|&id| effect.action(id).unwrap().section10s.is_empty());
        assert_eq!(actions.len(), row.len() - 1);
        for (action, expected) in actions.into_iter().zip(&row[1..]) {
            before.push(everything(&effect));
            let contents = effect.action(action).unwrap().clone();
            undos.push(effect.replace_action(action, &contents).unwrap());
            assert_eq!(hash(&effect.fxr().to_bytes().unwrap()), *expected, "{}", row[0]);
        }
        undo_and_redo(&mut effect, &before, undos);
    }
}

pub fn changed(effect: &mut FxrEffect, change: impl FnOnce(&mut FxrEffect) -> FxrChange) {
    let before = everything(effect);
    let undo = change(effect);
    assert!(everything(effect) != before, "nothing changed");
    undo_and_redo(effect, &[before], vec![undo]);
}

#[test]
fn moves_nodes() {
    let mut effect = open("small_ER", FxrGame::Er);
    let root = effect.node_ids().id;
    let node = |r#type| FxrNode { r#type, ..FxrNode::default() };
    let (a, _undo) = effect.insert_node(root, 0, node(2200)).unwrap();
    let (b, _undo) = effect.insert_node(a, 9, node(2202)).unwrap();
    let (c, _undo) = effect.insert_node(a, 0, node(2001)).unwrap();
    let place = |effect: &FxrEffect, id| (effect.place(id).unwrap().parent, effect.place(id).unwrap().index);
    assert_eq!(place(&effect, c), (Some(a), 0));
    assert_eq!(place(&effect, b), (Some(a), 1));

    // The index is the one it has afterwards
    let undo = effect.move_node(c, a, 1).unwrap();
    assert_eq!((place(&effect, c), place(&effect, b)), ((Some(a), 1), (Some(a), 0)));
    let _redo = effect.apply(undo).unwrap();
    assert_eq!((place(&effect, c), place(&effect, b)), ((Some(a), 0), (Some(a), 1)));
    // To a parent that moves itself because of it
    let (d, _undo) = effect.insert_node(root, 1, node(2002)).unwrap();
    let undo = effect.move_node(a, d, 5).unwrap();
    assert_eq!((place(&effect, d), place(&effect, a)), ((Some(root), 0), (Some(d), 0)));
    let _redo = effect.apply(undo).unwrap();
    assert_eq!(place(&effect, a), (Some(root), 0));
    changed(&mut effect, |effect| effect.move_node(b, root, 99).unwrap());

    let before = everything(&effect);
    assert!(effect.move_node(a, b, 0).is_err(), "below itself");
    assert!(effect.move_node(a, a, 0).is_err());
    assert!(effect.move_node(root, a, 0).is_err());
    assert!(effect.move_node(no_item(), a, 0).is_err());
    assert!(effect.move_node(a, no_item(), 0).is_err());
    assert!(effect.remove_node(root).is_err());
    assert!(effect.replace_node(root, Vec::new()).is_err());
    assert!(everything(&effect) == before);
}

#[test]
fn nodes_are_only_as_deep_as_a_file_can_have_them() {
    let mut effect = FxrEffect::new(sb_fx::Fxr::new(FxrGame::Er, 1), fxr_schema(), FxrGame::Er);
    let root = effect.node_ids().id;
    let branch = |count: usize| {
        let mut node = FxrNode::default();
        for _ in 1..count {
            node = FxrNode { children: vec![node], ..FxrNode::default() };
        }
        node
    };
    assert!(effect.insert_node(root, 0, branch(512)).is_err());
    let (top, _undo) = effect.insert_node(root, 0, branch(511)).unwrap();
    effect.fxr().to_bytes().unwrap();
    check_ids(&effect);
    let deepest = nodes(&effect).last().unwrap().0;
    assert!(effect.insert_node(deepest, 0, FxrNode::default()).is_err());
    let (other, _undo) = effect.insert_node(root, 0, FxrNode::default()).unwrap();
    assert!(effect.move_node(top, other, 0).is_err());
    let _undo = effect.move_node(other, root, 1).unwrap();
}

/// The config that each state uses stays the same one.
#[test]
fn configs_keep_their_states() {
    let mut effect = open("small_ER", FxrGame::Er);
    let root = effect.node_ids().id;
    let map = |effect: &FxrEffect| {
        let action = effect.node(effect.node_ids().id).unwrap().actions.iter().find(|a| a.r#type == 199).unwrap();
        action.section10s[0].clone()
    };
    let action = *effect.node_ids().actions.iter().find(|&&id| effect.action(id).unwrap().r#type == 199).unwrap();
    while effect.node(root).unwrap().configs.len() < 4 {
        let _undo = effect.insert_config(root, 0, FxrConfig::default()).unwrap();
    }
    let _undo = effect.edit_action(action, |action| {
        action.section10s[0] = vec![0, 1, 2, 3, 1, 9, -1];
        Ok(())
    });

    // The last index changes nothing, not even an entry that is out of range
    let (_, undo) = effect.insert_config(root, 4, FxrConfig::default()).unwrap();
    assert_eq!(map(&effect), [0, 1, 2, 3, 1, 9, -1]);
    let _redo = effect.apply(undo).unwrap();
    let (_, undo) = effect.insert_config(root, 1, FxrConfig::default()).unwrap();
    assert_eq!(map(&effect), [0, 2, 3, 4, 2, 10, -1]);
    let _redo = effect.apply(undo).unwrap();
    assert_eq!(map(&effect), [0, 1, 2, 3, 1, 9, -1]);
    let second = configs_of(&effect, root)[1];
    let undo = effect.remove_config(second).unwrap();
    assert_eq!(map(&effect), [0, 0, 1, 2, 0, 8, -1]);
    let _redo = effect.apply(undo).unwrap();
    assert_eq!(map(&effect), [0, 1, 2, 3, 1, 9, -1]);
    assert_eq!(configs_of(&effect, root)[1], second);
    changed(&mut effect, |effect| effect.remove_config(second).unwrap());
}

#[test]
fn inserts_and_removes_actions() {
    let mut effect = open("small_ER", FxrGame::Er);
    let root = effect.node_ids().id;
    let config = configs_of(&effect, root)[0];
    let action = |r#type| FxrAction { r#type, ..FxrAction::default() };
    for owner in [root, config] {
        changed(&mut effect, |effect| effect.insert_actions(owner, 0, vec![action(1), action(2)]).unwrap().1);
        changed(&mut effect, |effect| effect.insert_actions(owner, 99, vec![action(3)]).unwrap().1);
        let (ids, _undo) = effect.insert_actions(owner, 0, vec![action(1), action(2), action(3)]).unwrap();
        assert_eq!(effect.action(ids[1]).unwrap().r#type, 2);
        changed(&mut effect, |effect| effect.remove_actions(owner, 1, 2).unwrap());
    }
    let before = everything(&effect);
    assert!(effect.remove_actions(root, 0, 1000).is_err());
    assert!(effect.remove_actions(root, usize::MAX, 2).is_err());
    assert!(effect.insert_actions(no_item(), 0, Vec::new()).is_err());
    assert!(everything(&effect) == before);
}

#[test]
fn edits_of_an_action_that_fail_change_nothing() {
    let mut effect = open("small_ER", FxrGame::Er);
    let action = action_ids(&effect)[0];
    let before = everything(&effect);
    let fail = || Err(sb_io::Error::invalid_operation("no"));
    let result = effect.edit_action(action, |action| {
        action.fields1.clear();
        action.properties1.clear();
        fail()
    });
    assert!(result.is_err());
    assert!(everything(&effect) == before);
    changed(&mut effect, |effect| {
        effect
            .edit_action(action, |action| {
                action.r#type = 77;
                action.fields1.push(5);
                Ok(())
            })
            .unwrap()
    });
}

/// The change goes back to how it was, and can't be done twice.
#[test]
fn changes_out_of_order_are_refused() {
    let mut effect = open("small_ER", FxrGame::Er);
    let root = effect.node_ids().id;
    let child = effect.node_ids().children[0].id;
    let undo = effect.remove_node(child).unwrap();
    let _redo = effect.apply(undo.clone()).unwrap();
    let before = everything(&effect);
    assert!(effect.apply(undo.clone()).is_err(), "it is already there");
    assert!(everything(&effect) == before);

    // The second step fails, so the first is taken back
    let (id, added) = effect.insert_node(root, 0, FxrNode::default()).unwrap();
    let before = everything(&effect);
    assert!(effect.apply(FxrChange::group(vec![undo, added])).is_err());
    assert!(everything(&effect) == before);
    assert!(effect.node(id).is_some());

    let (inside, added) = effect.insert_node(id, 0, FxrNode::default()).unwrap();
    let _undo = effect.remove_node(id).unwrap();
    assert!(effect.node(inside).is_none());
    assert!(effect.apply(added).is_err());

    // An older copy of a change would bring back a node that has moved on
    let (inside, _undo) = effect.insert_node(child, 0, FxrNode::default()).unwrap();
    let old = effect.remove_node(child).unwrap();
    let _redo = effect.apply(old.clone()).unwrap();
    let _undo = effect.move_node(inside, root, 0).unwrap();
    let _undo = effect.remove_node(child).unwrap();
    let before = everything(&effect);
    assert!(effect.apply(old).is_err());
    assert!(everything(&effect) == before);
}

#[test]
fn every_file_has_an_id_for_each_item() {
    for game in GAMES {
        for name in ["small", "rich", "empty"] {
            check_ids(&open(&format!("{name}_{}", game.name()), game));
        }
    }
    let bytes = file("empty_v5");
    let effect = FxrEffect::from_bytes(&bytes, fxr_schema(), FxrGame::Er).unwrap();
    check_ids(&effect);
}

fn no_item() -> ItemId {
    serde_json::from_str("9999").unwrap()
}

#[test]
fn a_group_that_fails_changes_nothing() {
    let action = |r#type| FxrAction { r#type, ..FxrAction::default() };
    let mut effect = open("empty_ER", FxrGame::Er);
    let root = effect.node_ids().id;
    let _ = effect.insert_actions(root, 0, vec![action(1), action(2)]).unwrap();
    // It can't be applied twice, since the action is there again
    let removed = effect.remove_actions(root, 0, 1).unwrap();
    let _ = effect.apply(removed.clone()).unwrap();

    let (_, first) = effect.insert_actions(root, 0, vec![action(3)]).unwrap();
    let last = effect.node(root).unwrap().actions.len();
    let (_, second) = effect.insert_actions(root, last, vec![action(4)]).unwrap();
    let before = everything(&effect);
    assert!(effect.apply(FxrChange::group(vec![removed, first.clone(), second.clone()])).is_err());
    assert_eq!(everything(&effect), before);
    let _ = effect.apply(FxrChange::group(vec![first, second])).unwrap();
}
