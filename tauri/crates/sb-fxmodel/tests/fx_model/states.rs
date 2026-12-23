//! Changes of the states and their exits: the same files as C#, and the same ids after undoing them.

use crate::structure::{changed, everything, state_ids, undo_and_redo};
use crate::support::{fxr_schema, hash, rows, Rng};
use crate::{action_ids, game, open};
use sb_fx::fxr3::{FxrAction, FxrGame, FxrOperand, FxrState, FxrStateCondition};
use sb_fxmodel::fx_model::{FxrChange, FxrEffect};
use sb_io::SoulsFile;

fn new_exit(target_state: i32) -> FxrStateCondition {
    let mut left = FxrOperand { r#type: -4, has_value: true, ..FxrOperand::default() };
    left.set_float_value(1.0);
    FxrStateCondition { operator: 3, target_state, left, ..FxrStateCondition::default() }
}

fn change_states(effect: &mut FxrEffect, rng: &mut Rng) -> Option<FxrChange> {
    let kind = rng.below(5);
    let states = state_ids(effect);
    let (a, b) = (rng.below(states.len()), rng.below(states.len()));
    match kind {
        0 => {
            let (id, undo) = effect.add_state();
            assert_eq!(effect.place(id).unwrap().index, states.len());
            Some(undo)
        }
        1 => {
            let (id, undo) = effect.duplicate_state(states[a].0).unwrap();
            assert_eq!(effect.place(id).unwrap().index, a + 1);
            Some(undo)
        }
        2 => effect.remove_state(states[a].0).ok(),
        3 => Some(effect.swap_states(states[a].0, states[b].0).unwrap()),
        _ => Some(effect.insert_exit(states[a].0, 0, new_exit(b as i32)).unwrap().1),
    }
}

#[test]
fn changes_states_as_csharp_does() {
    for row in rows("states.txt") {
        let mut effect = open(&format!("small_{}", row[0]), game(&row[0]));
        let seed: u64 = row[1].parse().unwrap();
        let mut rng = Rng(seed);
        if seed % 2 == 1 {
            let empty = FxrAction { r#type: 199, ..FxrAction::default() };
            let _undo = effect.insert_actions(effect.node_ids().id, 0, vec![empty]).unwrap();
        }
        for id in action_ids(&effect) {
            let action = effect.action(id).unwrap();
            if action.r#type == 199 && !action.section10s.is_empty() {
                let map = (0..rng.below(6)).map(|_| rng.below(3) as i32).collect();
                let _undo = effect.edit_action(id, |action| {
                    action.section10s[0] = map;
                    Ok(())
                });
            }
        }
        let mut before = Vec::new();
        let mut undos = Vec::new();
        for (i, expected) in row[2..].iter().enumerate() {
            let now = everything(&effect);
            let Some(undo) = change_states(&mut effect, &mut rng) else {
                assert_eq!(expected, "refused");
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

/// An effect with exits between its states, and the config that its root uses in each.
fn with_states(targets: &[&[i32]], map: &[i32]) -> FxrEffect {
    let mut fxr = sb_fx::Fxr::new(FxrGame::Er, 1);
    let state = |targets: &&[i32]| FxrState { conditions: targets.iter().map(|&target| new_exit(target)).collect() };
    fxr.states = targets.iter().map(state).collect();
    fxr.root.actions.push(FxrAction { r#type: 199, section10s: vec![map.to_vec()], ..FxrAction::default() });
    FxrEffect::new(fxr, fxr_schema(), FxrGame::Er)
}

fn targets(effect: &FxrEffect) -> Vec<Vec<i32>> {
    effect.fxr().states.iter().map(|state| state.conditions.iter().map(|exit| exit.target_state).collect()).collect()
}

fn map(effect: &FxrEffect) -> &[i32] {
    &effect.fxr().root.actions[0].section10s[0]
}

#[test]
fn a_state_is_inserted_before_others() {
    let make = || with_states(&[&[0, 1, -1], &[2], &[i32::MAX, i32::MIN]], &[5, 6, 7]);
    let mut effect = make();
    let state = FxrState { conditions: vec![new_exit(3)] };
    let (id, _undo) = effect.insert_state(1, state.clone());
    assert_eq!(targets(&effect), [vec![0, 2, -1], vec![3], vec![3], vec![i32::MAX, i32::MIN]]);
    assert_eq!(map(&effect), [5, 5, 6, 7]);
    assert_eq!(effect.place(id).unwrap().index, 1);
    let mut effect = make();
    changed(&mut effect, |effect| effect.insert_state(0, state.clone()).1);
    // Only the entries that are there move
    let mut effect = with_states(&[&[], &[], &[]], &[5]);
    let _undo = effect.insert_state(1, state.clone());
    assert_eq!(map(&effect), [5]);
    let mut effect = with_states(&[&[], &[], &[]], &[5, 6, 7, 8, 9]);
    let _undo = effect.insert_state(9, state.clone());
    assert_eq!(map(&effect), [5, 6, 7, 8, 9]);
    let mut effect = with_states(&[], &[]);
    let _undo = effect.insert_state(9, state);
    assert_eq!(map(&effect), [0]);
}

#[test]
fn a_state_that_is_removed_ends_the_effect_instead() {
    let mut effect = with_states(&[&[0, 1, 2, -1], &[], &[i32::MIN, i32::MAX]], &[5, 6, 7]);
    let id = state_ids(&effect)[1].0;
    let undo = effect.remove_state(id).unwrap();
    assert_eq!(targets(&effect), [vec![0, -1, 1, -1], vec![i32::MIN, i32::MAX - 1]]);
    assert_eq!(map(&effect), [5, 7]);
    assert!(effect.state(id).is_none());
    let _redo = effect.apply(undo).unwrap();
    assert!(effect.state(id).is_some());

    let mut effect = with_states(&[&[0]], &[5]);
    let id = state_ids(&effect)[0].0;
    assert!(effect.remove_state(id).is_err());
}

#[test]
fn states_and_exits_are_replaced_in_place() {
    let mut effect = open("small_ER", FxrGame::Er);
    let states = state_ids(&effect);
    let (state, exits) = &states[0];
    assert!(exits.len() >= 2);
    let contents = FxrState { conditions: vec![new_exit(2), new_exit(1)] };
    changed(&mut effect, |effect| effect.replace_state(*state, &contents).unwrap());
    let undo = effect.replace_state(*state, &contents).unwrap();
    assert_eq!(effect.state(*state).unwrap(), &contents);
    assert!(effect.exit(exits[0]).is_none());
    let _redo = effect.apply(undo).unwrap();
    assert!(effect.exit(exits[0]).is_some());

    changed(&mut effect, |effect| {
        effect
            .edit_exit(exits[0], |exit| {
                *exit = new_exit(1);
                Ok(())
            })
            .unwrap()
    });
    changed(&mut effect, |effect| effect.move_exit(exits[0], 9).unwrap());
    let _undo = effect.move_exit(exits[0], 1).unwrap();
    assert_eq!(effect.place(exits[0]).unwrap().index, 1);
    changed(&mut effect, |effect| effect.remove_exit(exits[1]).unwrap());
    changed(&mut effect, |effect| effect.insert_exit(*state, 99, new_exit(0)).unwrap().1);
    let undo = effect.remove_exit(exits[1]).unwrap();
    assert!(effect.exit(exits[1]).is_none());
    let _redo = effect.apply(undo).unwrap();

    let before = everything(&effect);
    let failing = effect.edit_exit(exits[0], |exit| {
        exit.operator = 1;
        Err(sb_io::Error::invalid_operation("no"))
    });
    assert!(failing.is_err());
    assert!(effect.edit_exit(*state, |_| Ok(())).is_err());
    assert!(effect.remove_exit(*state).is_err());
    assert!(effect.duplicate_state(exits[0]).is_err());
    assert!(everything(&effect) == before);
}

#[test]
fn states_are_not_undone_without_the_maps_they_had() {
    let mut effect = open("empty_ER", FxrGame::Er);
    let map = FxrAction { r#type: 199, section10s: vec![vec![0]], ..FxrAction::default() };
    let (ids, _) = effect.insert_actions(effect.node_ids().id, 0, vec![map]).unwrap();
    let (_, undo) = effect.add_state();
    let cleared = effect.edit_action(ids[0], |action| {
        action.section10s.clear();
        Ok(())
    });
    let before = everything(&effect);
    assert!(effect.apply(undo.clone()).is_err());
    assert_eq!(everything(&effect), before);
    let _ = effect.apply(cleared.unwrap()).unwrap();
    let _ = effect.apply(undo).unwrap();
    assert_eq!(effect.fxr().states.len(), 1);
}
