//! Changes of structure, against C# and for what stays of the items.

use crate::support::{check, hash, Rng};
use crate::text::{self, actions, nodes};
use crate::{bytes, file, fixture, open_own, random, rows, stored};
use sb_fx::fxr1::Fxr1;
use sb_fxmodel::fx_model::{FxContent, FxEffect, FxNode, Fxr1Effect, Fxr1Templates, ItemId, Place};
use sb_io::{Result, SoulsFile};
use std::collections::{HashMap, HashSet};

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
            let before = Items::of(&effect);
            let change = change(&mut effect, &templates, &mut rng);
            let after = Items::of(&effect);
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
            assert_eq!(Items::of(&open_own(again)).shape, after.shape, "{number}, step {i}");
        }
        check(&format!("fxr1-structure-{number}"), last, &text::effect(&effect.into()));
    }
    assert!(done.iter().all(|&count| count > 5), "{done:?}");
}

#[derive(Debug)]
pub struct Change {
    kind: usize,
    /// Whether there are more items, fewer, or the same.
    added: i32,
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
        return Some(Change { kind: 0, added: 1 });
    }

    let index = a % states.len();
    let state = &states[index];
    let exit = |i: usize| state.transitions.get(i % state.transitions.len().max(1)).map(|exit| exit.id);
    let action = |i: usize| state.actions.get(i % state.actions.len().max(1)).copied();
    let lists: Vec<ItemId> = actions(&model).into_iter().filter(|&id| effect.is_call_list(id)).collect();
    // The action and how many calls it has
    let list = lists.get(a % lists.len().max(1)).map(|&id| (id, model.values(id).unwrap().len()));
    let mut change = Change { kind, added: 0 };
    let mut add = |result: Result<ItemId>, added| {
        change.added = added;
        result.unwrap();
    };
    match kind {
        0 => add(effect.add_state(root.id), 1),
        1 => add(copy(effect, state.id, Fxr1Effect::duplicate_state), 1),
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
        4 => add(copy(effect, exit(b)?, Fxr1Effect::duplicate_exit), 1),
        5 => add(effect.remove_exit(exit(b)?).map(|()| state.id), -1),
        6 => add(effect.insert_exit(state.id, b % (state.transitions.len() + 1), &templates.new_exit()?), 1),
        7 => {
            let types = templates.actions();
            let (&id, _) = types.get_index(b % types.len().max(1))?;
            let new = templates.new_action(id).unwrap();
            add(effect.insert_action(state.id, c % (state.actions.len() + 1), &new), 1);
        }
        8 => add(copy(effect, action(b)?, Fxr1Effect::duplicate_action), 1),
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

/// Duplicates an item. The copy has to be after it.
fn copy(
    effect: &mut Fxr1Effect,
    id: ItemId,
    duplicate: fn(&mut Fxr1Effect, ItemId) -> Result<ItemId>,
) -> Result<ItemId> {
    let place = effect.place(id).unwrap();
    let copy = duplicate(effect, id)?;
    assert_eq!(effect.place(id), Some(place));
    assert_eq!(effect.place(copy), Some(Place { index: place.index + 1, ..place }));
    Ok(copy)
}

/// All items, each with what a change of something else doesn't change.
#[derive(Default)]
struct Items {
    contents: HashMap<ItemId, String>,
    /// The kinds of the items and where they are, without the ids.
    shape: Vec<String>,
}

impl Items {
    fn of(effect: &Fxr1Effect) -> Self {
        let model = FxEffect::from(effect.clone());
        let mut items = Self::default();
        let mut objects = HashSet::new();
        let mut add = |id, content: String| {
            let place = effect.place(id).unwrap();
            assert_eq!(model.kind_of(id), Some(place.kind));
            assert!(objects.insert((place.kind, effect.object(id).unwrap())), "an item has two ids");
            items.shape.push(format!("{:?} {} {content}", place.kind, place.index));
            assert!(items.contents.insert(id, content).is_none(), "an id is there twice");
        };
        for node in nodes(&model) {
            add(node.id, format!("{:?}", node.kind));
            for state in node.states.iter().flatten() {
                assert_eq!(model.state(state.id).as_ref(), Some(state));
                add(state.id, String::new());
                for exit in &state.transitions {
                    assert_eq!(model.exit(exit.id).as_ref(), Some(exit));
                    add(exit.id, format!("{:?}", exit.condition));
                }
            }
        }
        for id in actions(&model) {
            let action = model.action(id).unwrap();
            let values = if effect.is_call_list(id) { Vec::new() } else { text::action(&model, id) };
            add(id, format!("{} {}", action.type_id, values.join("\n")));
            check_calls(effect, &model, id);
        }
        items
    }

    /// Those that are still there are the same, and some came or went only if they should. What is removed can be left in
    /// another place.
    fn check(&self, after: &Self, change: &Change) {
        for (id, content) in &self.contents {
            let now = after.contents.get(id);
            assert!(now.is_none_or(|now| now == content), "{content} became {now:?}");
        }
        let kept = self.contents.keys().filter(|id| after.contents.contains_key(id)).count();
        let (before, after) = (self.contents.len(), after.contents.len());
        match change.added {
            0 => assert_eq!((before, after), (kept, kept)),
            1 => assert!(before == kept && after > kept),
            _ => assert!(after == kept),
        }
    }
}

/// The calls of an action are those of its values, then its records.
fn check_calls(effect: &Fxr1Effect, model: &FxEffect, id: ItemId) {
    let values = model.values(id).unwrap();
    let of_values: Vec<ItemId> = values.iter().filter_map(text::called).collect();
    let calls = model.action(id).unwrap().calls;
    assert!(calls.starts_with(&of_values) && calls.len() <= of_values.len() + 2);
    // The records are after them
    for (i, place) in calls[of_values.len()..].iter().map(|&record| effect.place(record).unwrap()).enumerate() {
        assert!(place.index == values.len() + i || place.parent != Some(id));
    }
    for (i, value) in values.iter().enumerate() {
        // It is found here unless it is also somewhere before
        if let Some(place) = text::called(value).and_then(|call| effect.place(call)) {
            assert!(place.index <= i || place.parent != Some(id));
        }
        assert!(!effect.is_call_list(id) || matches!(value.content, FxContent::Call(_)));
    }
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
        assert_eq!(lines.join("\n") + "\n", fixture(&format!("templates_{game}.txt")));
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
            lines.extend(text::action(effect, id));
            stack.extend(effect.action(id).unwrap().calls);
        }
    }
    lines
}
