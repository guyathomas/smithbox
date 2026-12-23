//! Changes of structure, against C# and for what stays of the items.

use crate::build::{fxr1, fxr1_mut};
use crate::older::items::{copy, Change, Items};
use crate::older::{assert_is_fixture, bytes, rows, text as texts, undo};
use crate::support::{check, hash, Rng};
use crate::text::{self, actions, nodes};
use crate::{file, open_own, random, stored};
use sb_fx::fxr1::Fxr1;
use sb_fxmodel::fx_model::{FxContent, FxEffect, FxNode, Fxr1Effect, Fxr1Templates, ItemId};
use sb_io::{Result, SoulsFile};
use std::collections::HashSet;

#[test]
fn changes_random_effects() {
    let mut done = [0; 15];
    let rows = rows("structure.txt");
    assert!(rows.len() > 50);
    for row in rows {
        let number: usize = row[0].parse().unwrap();
        let mut effect = open_own(random(number % 30));
        let mut templates = Fxr1Templates::new();
        templates.add(effect.file()).unwrap();
        let mut rng = Rng(500 + number as u64);
        let (last, steps) = row[1..].split_last().unwrap();
        assert_eq!(steps.len(), 24);
        for (i, expected) in steps.iter().enumerate() {
            let before = items(&effect);
            let change = change(&mut effect, &templates, &mut rng);
            let after = items(&effect);
            match change {
                Some(change) => {
                    done[change.kind] += 1;
                    assert_eq!(&bytes(&effect.clone().into()), expected, "{number}, step {i}, {change:?}");
                    before.check(&after, &change);
                }
                None => assert_eq!(expected, "-", "{number}, step {i}"),
            }
            // What was read again has the same shape
            let again = Fxr1::from_bytes(&effect.file().to_bytes().unwrap()).unwrap();
            assert_eq!(items(&open_own(again)).shape, after.shape, "{number}, step {i}");
        }
        check(&format!("fxr1-structure-{number}"), last, &text::effect(&effect.into()));
    }
    assert!(done.iter().all(|&count| count > 5), "{done:?}");
}

/// One change, the same as the C# generator makes. None if there is nothing to change so.
pub fn change(effect: &mut Fxr1Effect, templates: &Fxr1Templates, rng: &mut Rng) -> Option<Change> {
    let kind = rng.below(15);
    let model = FxEffect::from(effect.clone());
    let roots: Vec<FxNode> = nodes(&model).into_iter().filter(|node| node.states.is_some()).collect();
    let root = &roots[rng.below(roots.len())];
    let states = root.states.as_ref()?;
    let [a, b, c] = [(); 3].map(|()| rng.below(1000));
    // It doesn't get larger and larger
    if effect.file().to_bytes().unwrap().len() > 40000 && matches!(kind, 1 | 4 | 6 | 7 | 8 | 11 | 12) {
        return None;
    }
    if states.is_empty() {
        effect.add_state(root.id).unwrap();
        return Some(Change { added: 1, ..Change::new(0) });
    }

    let index = a % states.len();
    let state = &states[index];
    let exit = |i: usize| state.transitions.get(i % state.transitions.len().max(1)).map(|exit| exit.id);
    let action = |i: usize| state.actions.get(i % state.actions.len().max(1)).copied();
    let lists: Vec<ItemId> = actions(&model).into_iter().filter(|&id| effect.is_call_list(id)).collect();
    // The action and how many calls it has
    let list = lists.get(a % lists.len().max(1)).map(|&id| (id, model.values(id).unwrap().len()));
    let mut change = Change::new(kind);
    let mut add = |result: Result<ItemId>, added| {
        change.added = added;
        result.unwrap();
    };
    match kind {
        0 => add(effect.add_state(root.id), 1),
        1 => add(copy(effect, state.id, Fxr1Effect::duplicate_state, Fxr1Effect::place), 1),
        2 if states.len() == 1 => {
            effect.remove_state(state.id).unwrap_err();
            return None;
        }
        2 => {
            let into = states.iter().flat_map(|s| &s.transitions).filter(|t| t.target_state == index as i32);
            assert_eq!(effect.exits_into(state.id).unwrap(), into.count());
            add(effect.remove_state(state.id).map(|()| state.id), -1);
        }
        3 if index == b % states.len() => return None,
        3 => effect.swap_states(state.id, states[b % states.len()].id).unwrap(),
        4 => add(copy(effect, exit(b)?, Fxr1Effect::duplicate_exit, Fxr1Effect::place), 1),
        5 => add(effect.remove_exit(exit(b)?).map(|()| state.id), -1),
        6 => add(effect.insert_exit(state.id, b % (state.transitions.len() + 1), &templates.new_exit()?), 1),
        7 => {
            let types = templates.actions();
            let (&id, _) = types.get_index(b % types.len().max(1))?;
            let new = templates.new_action(id).unwrap();
            add(effect.insert_action(state.id, c % (state.actions.len() + 1), &new), 1);
        }
        8 => add(copy(effect, action(b)?, Fxr1Effect::duplicate_action, Fxr1Effect::place), 1),
        9 => add(effect.remove_action(action(b)?).map(|()| state.id), -1),
        10 => effect.move_action(action(b)?, c % state.actions.len()).unwrap(),
        11 | 12 => {
            let (list, count) = list?;
            add(effect.duplicate_call(list, b % count), 1);
        }
        13 if list?.1 == 1 => {
            effect.remove_call(list?.0, 0).unwrap_err();
            return None;
        }
        13 => {
            let (list, count) = list?;
            add(effect.remove_call(list, b % count).map(|()| list), -1);
        }
        _ => {
            let (list, count) = list?;
            effect.move_call(list, b % count, c % count).unwrap();
        }
    }
    Some(change)
}

/// All items. None of the file's objects is two of them.
fn items(effect: &Fxr1Effect) -> Items {
    let model = FxEffect::from(effect.clone());
    let mut items = Items::default();
    for node in nodes(&model) {
        items.add(&model, effect.place(node.id), node.id, format!("{:?}", node.kind));
        items.add_states(&model, &node.states.unwrap_or_default(), |id| effect.place(id));
    }
    for id in actions(&model) {
        let action = model.action(id).unwrap();
        let values = if effect.is_call_list(id) { Vec::new() } else { texts::action(&model, id) };
        items.add(&model, effect.place(id), id, format!("{} {}", action.type_id, values.join("\n")));
        check_calls(effect, &model, id);
    }
    let objects = items.contents.keys().map(|&id| (model.kind_of(id), effect.object(id).unwrap()));
    assert_eq!(objects.collect::<HashSet<_>>().len(), items.contents.len());
    items
}

/// The calls of an action are those of its values, then its records.
fn check_calls(effect: &Fxr1Effect, model: &FxEffect, id: ItemId) {
    let values = model.values(id).unwrap();
    let of_values: Vec<ItemId> = values.iter().filter_map(texts::called).collect();
    let calls = model.action(id).unwrap().calls;
    assert!(calls.starts_with(&of_values) && calls.len() <= of_values.len() + 2);
    // The records are after them
    for (i, place) in calls[of_values.len()..].iter().map(|&record| effect.place(record).unwrap()).enumerate() {
        assert!(place.index == values.len() + i || place.parent != Some(id));
    }
    for (i, value) in values.iter().enumerate() {
        // It is found here unless it is also somewhere before
        if let Some(place) = texts::called(value).and_then(|call| effect.place(call)) {
            assert!(place.index <= i || place.parent != Some(id));
        }
        assert!(!effect.is_call_list(id) || matches!(value.content, FxContent::Call(_)));
    }
}

/// In any order, with changes of values between them.
#[test]
fn changes_are_undone_and_redone() {
    let mut done = [0; 2];
    for seed in 0..30 {
        let effect = open_own(random(seed));
        let mut templates = Fxr1Templates::new();
        templates.add(effect.file()).unwrap();
        let format = undo::Format {
            change: &|effect, rng| change(fxr1_mut(effect), &templates, rng).is_some(),
            items: |effect| items(fxr1(effect)),
            actions,
            exits: text::exits,
        };
        let counts = undo::check(&mut Rng(seed as u64), effect.into(), &format);
        done = [done[0] + counts[0], done[1] + counts[1]];
    }
    assert!(done.iter().all(|&count| count > 100), "{done:?}");
}

/// What new actions and exits start as after all the files.
#[test]
fn new_items_are_the_most_common() {
    for game in ["DS1", "DS1R", "BB"] {
        let rows = rows(&format!("templates_{game}.txt"));
        let base = open_own(stored(&format!("base_{game}")));
        let mut templates = Fxr1Templates::new();
        let names: HashSet<&String> = rows[0].iter().collect();
        rows[0].iter().for_each(|name| templates.add(&file(name)).unwrap());
        for name in self::rows("references.txt").iter().map(|row| &row[0]).filter(|name| !names.contains(name)) {
            let other = file(name);
            let is_same = (other.version, other.wide) == (base.file().version, base.file().wide);
            assert_eq!(templates.clone().add(&other).is_ok(), is_same, "{name}");
        }

        let state = FxEffect::from(base.clone()).states()[0].id;
        let mut lines = vec![rows[0].join(" ")];
        for (id, count) in templates.actions() {
            let mut effect = base.clone();
            let action = effect.insert_action(state, 9, &templates.new_action(id).unwrap()).unwrap();
            assert_eq!(FxEffect::from(effect.clone()).action(action).unwrap().type_id, id);
            lines.push(format!("{id} {count} {}", bytes(&effect.into())));
        }
        let mut effect = base.clone();
        let exit = effect.insert_exit(state, 9, &templates.new_exit().unwrap()).unwrap();
        let effect = FxEffect::from(effect);
        assert_eq!(effect.exit(exit).unwrap().target_state, -1);
        lines.push(format!("exit {} {}", templates.exit_count(), bytes(&effect)));
        assert_is_fixture(&lines, &format!("templates_{game}.txt"));
        assert!(templates.new_action(424242).is_none());
    }
    let empty = Fxr1Templates::new();
    assert!(empty.new_exit().is_none() && empty.exit_count() == 0 && empty.actions().is_empty());
}

/// Everything that can be copied, put into another effect: it is as it was, and has nothing of the first effect.
#[test]
fn copies_are_put_into_other_effects() {
    let mut count = 0;
    for seed in 0..30 {
        let from = open_own(random(seed));
        let model = FxEffect::from(from.clone());
        let base = open_own(stored(["base_DS1", "base_DS1R", "base_BB"][seed % 3]));
        let state = FxEffect::from(base.clone()).states()[0].id;
        for state_of in nodes(&model).into_iter().flat_map(|node| node.states.unwrap_or_default()) {
            for exit in state_of.transitions {
                let mut effect = base.clone();
                let new = effect.insert_exit(state, 0, &from.copy_item(exit.id).unwrap()).unwrap();
                let new = FxEffect::from(effect).exit(new).unwrap();
                assert_eq!((new.condition, new.target_state), (exit.condition, -1));
                count += 1;
            }
        }
        let list = |effect: &mut Fxr1Effect| {
            let part = from.copy_item(actions(&model).into_iter().find(|&id| from.is_call_list(id))?);
            effect.insert_action(state, 0, &part?).ok()
        };
        for id in actions(&model) {
            let Some(part) = from.copy_item(id) else { continue };
            let mut effect = base.clone();
            let Ok(new) = effect.insert_action(state, 0, &part) else {
                // A call has to be in an action that has some
                let Some(list) = list(&mut effect) else { continue };
                let new = effect.insert_call(list, 1, &part).unwrap();
                assert_eq!(effect.place(new).unwrap().index, 1);
                assert_eq!(all_below(&effect.into(), new), all_below(&model, id));
                count += 1;
                continue;
            };
            assert_eq!(all_below(&effect.clone().into(), new), all_below(&model, id));
            let first = hash(&effect.file().to_bytes().unwrap());
            let mut again = base.clone();
            again.insert_action(state, 0, &effect.copy_item(new).unwrap()).unwrap();
            assert_eq!(bytes(&again.into()), first);
            count += 1;
        }
    }
    assert!(count > 200, "{count}");
}

/// The texts of an action and of all that it calls.
fn all_below(effect: &FxEffect, id: ItemId) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut lines = Vec::new();
    let mut stack = vec![id];
    while let Some(id) = stack.pop() {
        if seen.insert(id) {
            lines.extend(texts::action(effect, id));
            stack.extend(effect.action(id).unwrap().calls);
        }
    }
    lines
}
