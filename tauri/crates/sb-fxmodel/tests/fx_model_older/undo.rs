//! Changes of values and of structure, undone and redone in order as an editor does it: values with snapshots, and the
//! structure with clones of the effect.

use super::edit;
use super::items::Items;
use crate::support::Rng;
use sb_fxmodel::fx_model::{FxEffect, ItemId, Snapshot};

/// What is different by format.
pub struct Format<'a> {
    /// Changes the structure at random. Gives whether anything was changed.
    pub change: &'a dyn Fn(&mut FxEffect, &mut Rng) -> bool,
    pub items: fn(&FxEffect) -> Items,
    pub actions: fn(&FxEffect) -> Vec<ItemId>,
    pub exits: fn(&FxEffect) -> Vec<(ItemId, usize)>,
}

/// What there was before and after a change.
enum Step {
    /// An action or exit.
    Item([Snapshot; 2]),
    /// The whole effect.
    Structure(Box<[FxEffect; 2]>),
}

/// An effect as the file has it, and its items with their ids.
fn state(format: &Format, effect: &FxEffect) -> (Vec<u8>, Items) {
    (effect.to_bytes().unwrap(), (format.items)(effect))
}

/// Gives how many of the changes were of an item, and how many of the structure.
pub fn check(rng: &mut Rng, mut effect: FxEffect, format: &Format) -> [usize; 2] {
    let mut states = vec![state(format, &effect)];
    let mut steps = Vec::new();
    for _ in 0..40 {
        let step = if rng.below(4) == 0 { change_structure(rng, &mut effect, format) } else { None };
        let Some(step) = step.or_else(|| change_item(rng, &mut effect, format)) else { continue };
        steps.push(step);
        states.push(state(format, &effect));
    }

    for _ in 0..2 {
        for (step, before) in steps.iter().zip(&states).rev() {
            match step {
                Step::Item([before, _]) => effect.restore(before).unwrap(),
                Step::Structure(effects) => effect.clone_from(&effects[0]),
            }
            assert!(state(format, &effect) == *before);
        }
        for (step, after) in steps.iter().zip(&states[1..]) {
            match step {
                Step::Item([_, after]) => effect.restore(after).unwrap(),
                Step::Structure(effects) => effect.clone_from(&effects[1]),
            }
            assert!(state(format, &effect) == *after);
        }
    }
    let of_items = steps.iter().filter(|step| matches!(step, Step::Item(_))).count();
    [of_items, steps.len() - of_items]
}

fn change_structure(rng: &mut Rng, effect: &mut FxEffect, format: &Format) -> Option<Step> {
    let before = effect.clone();
    (format.change)(effect, rng).then(|| Step::Structure(Box::new([before, effect.clone()])))
}

fn change_item(rng: &mut Rng, effect: &mut FxEffect, format: &Format) -> Option<Step> {
    let (actions, exits) = ((format.actions)(effect), (format.exits)(effect));
    let is_exit = rng.below(2) == 0 && !exits.is_empty();
    let (id, state_count) =
        if is_exit { exits[rng.below(exits.len())] } else { (actions[rng.below(actions.len())], 0) };
    let before = effect.snapshot(id).unwrap();
    if is_exit {
        edit::exit(rng, effect, id, state_count);
    } else {
        let count = effect.values(id).unwrap().len();
        if count == 0 {
            return None;
        }
        let index = rng.below(count);
        edit::value(rng, effect, id, index);
    }
    Some(Step::Item([before, effect.snapshot(id).unwrap()]))
}
