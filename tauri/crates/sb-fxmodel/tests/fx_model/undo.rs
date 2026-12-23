//! Undo and redo as the editor does them, for effects of every format: values are put back with snapshots, and what an
//! effect consists of with the effect as it was, kept in an `Arc`.

use crate::structure::change;
use crate::support::{edit, schema_text, Rng};
use crate::{game_of, open};
use sb_fx::ffxdlse::{FfxGame, FfxSchema};
use sb_fx::fxr3::FxrGame;
use sb_fxmodel::fx_model::{DlseEffect, FxEffect, FxItemKind, FxState, Fxr1Effect, ItemId, Snapshot};
use sb_io::Result;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

enum Step {
    Values { before: Snapshot, after: Snapshot },
    Structure { before: Arc<FxEffect>, after: Arc<FxEffect> },
}

/// Every item once, each before those in it.
fn items(effect: &FxEffect) -> Vec<ItemId> {
    fn add_states(stack: &mut Vec<ItemId>, states: &[FxState]) {
        for state in states {
            stack.push(state.id);
            stack.extend(state.transitions.iter().map(|exit| exit.id));
            stack.extend(&state.actions);
        }
    }

    let mut stack = Vec::new();
    add_states(&mut stack, &effect.states());
    for variant in effect.variants() {
        stack.extend(variant.root);
        add_states(&mut stack, &variant.states);
    }
    stack.extend(effect.root());
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        items.push(id);
        if let Some(node) = effect.node(id) {
            stack.extend(node.children.iter().chain(&node.actions));
            for config in node.configs.iter().flatten() {
                stack.push(config.id);
                stack.extend(&config.actions);
            }
            add_states(&mut stack, node.states.as_deref().unwrap_or_default());
        }
        stack.extend(effect.action(id).map_or(Vec::new(), |action| action.calls));
    }
    items
}

/// All that can be told of an effect: its bytes, and each item with its id, its place and what it is.
fn everything(effect: &FxEffect) -> (Vec<u8>, String) {
    let mut text = String::new();
    for id in items(effect) {
        let place = effect.place(id).unwrap_or_else(|| panic!("{id:?} has no place"));
        assert_eq!(Some(place.kind), effect.kind_of(id));
        text += &match place.kind {
            FxItemKind::Node => format!("{place:?} {:?}\n", effect.node(id).unwrap()),
            FxItemKind::Config => format!("{place:?} {:?}\n", effect.config(id).unwrap()),
            FxItemKind::Action => {
                format!("{place:?} {:?} {:?}\n", effect.action(id).unwrap(), effect.values(id).unwrap())
            }
            FxItemKind::State => format!("{place:?} {:?}\n", effect.state(id).unwrap()),
            FxItemKind::Exit => format!("{place:?} {:?}\n", effect.exit(id).unwrap()),
        };
    }
    (effect.to_bytes().unwrap(), text)
}

/// Changes a value of an action, or an exit.
fn change_values(effect: &mut FxEffect, rng: &mut Rng) -> Option<Step> {
    let items = items(effect);
    let id = items[rng.below(items.len())];
    let before = effect.snapshot(id)?;
    if effect.kind_of(id) == Some(FxItemKind::Exit) {
        let number = rng.below(4);
        if let FxEffect::Fxr(fxr) = effect {
            let _undo = fxr
                .edit_exit(id, |exit| {
                    exit.target_state = number as i32;
                    exit.left.raw_value ^= 1;
                    Ok(())
                })
                .unwrap();
        } else {
            let _ = effect.set_exit_target(id, number);
            let _ = effect.set_exit_operator(id, &[], if number == 0 { "<" } else { ">=" });
            let _ = effect.set_exit_constant(id, &[number % 2], 77);
        }
    } else {
        let count = effect.values(id)?.len();
        if count == 0 {
            return None;
        }
        edit(rng, effect, id, rng_index(count, id), FxrGame::Er);
    }
    Some(Step::Values { before, after: effect.snapshot(id).unwrap() })
}

fn rng_index(count: usize, id: ItemId) -> usize {
    let number: usize = serde_json::to_string(&id).unwrap().parse().unwrap();
    number % count
}

/// The same changes of DLSE and FXR1, whose functions have the same names.
macro_rules! change_older {
    ($effect:expr, $kind:expr, $id:expr, $number:expr, $rng:expr) => {{
        let (effect, id, other) = ($effect, $id, $number);
        let done: Result<()> = match ($kind, $rng.below(3)) {
            (FxItemKind::State, 0) => effect.duplicate_state(id).map(drop),
            (FxItemKind::State, 1) => effect.remove_state(id).map(drop),
            (FxItemKind::State, _) => {
                let parent = effect.place(id).unwrap().parent.unwrap();
                effect.add_state(parent).and_then(|new| effect.swap_states(id, new)).map(drop)
            }
            (FxItemKind::Exit, 0) => effect.remove_exit(id).map(drop),
            (FxItemKind::Exit, _) => effect.duplicate_exit(id).map(drop),
            (FxItemKind::Action, 0) => effect.duplicate_action(id).map(drop),
            (FxItemKind::Action, 1) => effect.remove_action(id).map(drop),
            (FxItemKind::Action, _) => effect.move_action(id, other).map(drop),
            _ => return false,
        };
        done.is_ok()
    }};
}

fn change_structure(effect: &mut FxEffect, rng: &mut Rng) -> bool {
    let items = items(effect);
    let (id, number) = (items[rng.below(items.len())], rng.below(4));
    let kind = effect.kind_of(id).unwrap();
    match effect {
        FxEffect::Fxr(effect) if kind == FxItemKind::State => match number {
            0 => effect.duplicate_state(id).is_ok(),
            1 => effect.remove_state(id).is_ok(),
            _ => effect.insert_exit(id, 0, Default::default()).is_ok(),
        },
        FxEffect::Fxr(effect) => change(effect, rng).is_some(),
        FxEffect::Dlse(effect) => change_older!(effect, kind, id, number, rng),
        FxEffect::Fxr1(effect) => change_older!(effect, kind, id, number, rng),
    }
}

/// Changes an effect at random, with what it was before each step.
fn change_all(effect: &mut Arc<FxEffect>, rng: &mut Rng, count: usize) -> (Vec<Step>, Vec<(Vec<u8>, String)>) {
    let (mut steps, mut before) = (Vec::new(), Vec::new());
    for _ in 0..count {
        let now = everything(effect);
        let step = if rng.below(3) == 0 {
            let old = Arc::clone(effect);
            if !change_structure(Arc::make_mut(effect), rng) {
                *effect = old;
                continue;
            }
            Step::Structure { before: old, after: Arc::clone(effect) }
        } else {
            match change_values(Arc::make_mut(effect), rng) {
                Some(step) => step,
                None => continue,
            }
        };
        before.push(now);
        steps.push(step);
    }
    (steps, before)
}

fn undo(effect: &mut Arc<FxEffect>, step: &Step) {
    match step {
        Step::Values { before, .. } => Arc::make_mut(effect).restore(before).unwrap(),
        Step::Structure { before, .. } => *effect = Arc::clone(before),
    }
}

fn redo(effect: &mut Arc<FxEffect>, step: &Step) {
    match step {
        Step::Values { after, .. } => Arc::make_mut(effect).restore(after).unwrap(),
        Step::Structure { after, .. } => *effect = Arc::clone(after),
    }
}

fn check(name: &str, effect: FxEffect) -> usize {
    let mut structure_changes = 0;
    for seed in 0..4 {
        let mut rng = Rng(seed);
        let mut effect = Arc::new(effect.clone());
        let (steps, before) = change_all(&mut effect, &mut rng, 24);
        structure_changes += steps.iter().filter(|step| matches!(step, Step::Structure { .. })).count();
        let last = everything(&effect);
        for _ in 0..2 {
            for (i, step) in steps.iter().enumerate().rev() {
                undo(&mut effect, step);
                assert!(everything(&effect) == before[i], "{name} {seed}: undoing step {i} isn't exact");
            }
            for (i, step) in steps.iter().enumerate() {
                redo(&mut effect, step);
                let after = before.get(i + 1).unwrap_or(&last);
                assert!(everything(&effect) == *after, "{name} {seed}: doing step {i} again isn't exact");
            }
        }

        // Other changes instead of those that were undone: what they add is new
        let mut known: HashSet<ItemId> = items(&effect).into_iter().collect();
        for step in steps.iter().rev() {
            undo(&mut effect, step);
            known.extend(items(&effect));
        }
        let kept: HashSet<ItemId> = items(&effect).into_iter().collect();
        change_all(&mut effect, &mut rng, 24);
        for id in items(&effect) {
            assert!(kept.contains(&id) || !known.contains(&id), "{name} {seed}: {id:?} was another item before");
        }
    }
    structure_changes
}

fn ffx(folder: &str, name: &str, make: impl FnOnce(&[u8], Arc<FfxSchema>) -> Result<FxEffect>) -> FxEffect {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-fx/tests/fixtures").join(folder);
    let bytes = std::fs::read(path.join(format!("{name}.bin"))).unwrap_or_else(|e| panic!("{name}: {e}"));
    make(&bytes, Arc::new(FfxSchema::parse(&schema_text("ffx_schema.json")).unwrap())).unwrap()
}

#[test]
fn fxr3_changes_are_undone_and_done_again() {
    let mut count = 0;
    for name in ["small_DS3", "small_ER", "small_NR", "modifiers_AC6", "shared_ER", "mixed_NR"] {
        count += check(name, open(name, game_of(name)).into());
    }
    assert!(count > 80, "{count}");
}

#[test]
fn dlse_changes_are_undone_and_done_again() {
    let mut count = 0;
    for (name, game) in [("des_random1", FfxGame::DES), ("des_random4", FfxGame::DES), ("ds2_triggers", FfxGame::DS2)] {
        let effect = ffx("ffxdlse", name, |bytes, schema| Ok(DlseEffect::from_bytes(bytes, schema, game)?.into()));
        count += check(name, effect);
    }
    assert!(count > 30, "{count}");
}

#[test]
fn fxr1_changes_are_undone_and_done_again() {
    let mut count = 0;
    for (name, game) in [("ds1_graph1", FfxGame::DS1), ("ds1r_small", FfxGame::DS1R), ("bb_graph1", FfxGame::BB)] {
        let effect = ffx("fxr1", name, |bytes, schema| Ok(Fxr1Effect::from_bytes(bytes, schema, game)?.into()));
        count += check(name, effect);
    }
    assert!(count > 30, "{count}");
}
