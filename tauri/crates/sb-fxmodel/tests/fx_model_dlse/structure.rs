//! Changes of structure, against C# and for what stays of the items.

use crate::support::{check, hash, Rng};
use crate::text::{self, actions, whole};
use crate::{bytes, file, fixture, make, open, open_own, rows};
use sb_fx::ffxdlse::{FfxDlse, FfxGame, Param, ParamList, State, StreamFormat, DES_BODY_TYPES};
use sb_fxmodel::fx_model::{DlseEffect, DlseTemplates, FxEffect, FxVariant, ItemId, Place};
use sb_io::{Result, SoulsFile};
use std::collections::HashMap;

#[test]
fn changes_random_effects() {
    let mut done = [0; 16];
    for row in rows("structure.txt") {
        let seed: u64 = row[0].parse().unwrap();
        let mut effect = open_own(make::random(seed));
        let mut templates = DlseTemplates::new(effect.file().format);
        templates.add(effect.file()).unwrap();
        let mut rng = Rng(500 + seed);
        let (last, steps) = row[1..].split_last().unwrap();
        for (i, expected) in steps.iter().enumerate() {
            let before = Items::of(&effect);
            let change = change(&mut effect, &templates, &mut rng);
            let after = Items::of(&effect);
            match change {
                Some(change) => {
                    done[change.kind] += 1;
                    let effect = FxEffect::from(effect.clone());
                    assert_eq!(&bytes(&effect), expected, "{seed}, step {i}, {change:?}");
                    before.check(&after, &change);
                }
                None => assert_eq!(expected, "-", "{seed}, step {i}"),
            }
            // What was read again has the same shape
            let again = Items::of(&open_own(effect.file().clone()));
            assert_eq!(again.shape, after.shape, "{seed}, step {i}");
        }
        check(&format!("dlse-structure-{seed}"), last, &text::effect(&effect.into()));
    }
    assert!(done.iter().all(|&count| count > 5), "{done:?}");
}

#[derive(Debug)]
pub struct Change {
    kind: usize,
    /// How many items of its own kind there are more, without those in it.
    added: i32,
    /// The action with a value of another type.
    retyped: Option<ItemId>,
}

/// One change, the same as the C# generator makes. None if there is nothing to change so.
pub fn change(effect: &mut DlseEffect, templates: &DlseTemplates, rng: &mut Rng) -> Option<Change> {
    let kind = rng.below(16);
    let model = FxEffect::from(effect.clone());
    let all = whole(&model);
    let one = &all[rng.below(all.len())];
    let [a, b, c] = [(); 3].map(|()| rng.below(1000));
    // It doesn't get larger and larger
    if model.to_bytes().unwrap().len() > 40000 && matches!(kind, 1 | 4 | 6 | 7 | 8 | 11 | 12 | 14) {
        return None;
    }
    let root = one.root.unwrap();
    if one.states.is_empty() {
        effect.add_state(root).unwrap();
        return Some(Change { kind: 0, added: 1, retyped: None });
    }

    let index = a % one.states.len();
    let state = &one.states[index];
    let exit = |i: usize| state.transitions.get(i % state.transitions.len().max(1)).map(|exit| exit.id);
    let action = |i: usize| state.actions.get(i % state.actions.len().max(1)).copied();
    let with_calls = actions(&model, one).into_iter().filter(|&id| effect.is_call_list(id));
    let lists: Vec<Vec<ItemId>> = with_calls.map(|id| model.action(id).unwrap().calls).collect();
    let calls = lists.get(a % lists.len().max(1));
    let call = |i: usize| calls.map(|calls| calls[i % calls.len()]);
    let mut change = Change { kind, added: 0, retyped: None };
    let mut add = |result: Result<ItemId>, added| {
        change.added = added;
        result.unwrap();
    };
    match kind {
        0 => add(effect.add_state(root), 1),
        1 => add(copy(effect, state.id, DlseEffect::duplicate_state), 1),
        2 if one.states.len() == 1 => {
            effect.remove_state(state.id).unwrap_err();
            return None;
        }
        2 => {
            let into = one.states.iter().flat_map(|s| &s.transitions).filter(|t| t.target_state == index as i32);
            assert_eq!(effect.exits_into(state.id).unwrap(), into.count());
            add(effect.remove_state(state.id).map(|()| state.id), -1);
        }
        3 if index == b % one.states.len() => return None,
        3 => effect.swap_states(state.id, one.states[b % one.states.len()].id).unwrap(),
        4 => add(copy(effect, exit(b)?, DlseEffect::duplicate_exit), 1),
        5 => add(effect.remove_exit(exit(b)?).map(|()| state.id), -1),
        6 => add(effect.insert_exit(state.id, usize::MAX, templates.new_exit()?), 1),
        7 => {
            let types = templates.actions();
            let (&id, _) = types.get_index(b % types.len().max(1))?;
            add(effect.insert_action(state.id, usize::MAX, templates.new_action(id).unwrap()), 1);
        }
        8 => add(copy(effect, action(b)?, DlseEffect::duplicate_action), 1),
        9 => add(effect.remove_action(action(b)?).map(|()| state.id), -1),
        10 | 14 => {
            let list = if kind == 10 { &state.actions } else { calls? };
            let (from, to) = (b % list.len().max(1), c % list.len().max(1));
            if from == to {
                return None;
            }
            effect.move_action(list[from], to).unwrap();
        }
        11 | 12 => add(copy(effect, call(b)?, DlseEffect::duplicate_action), 1),
        13 if calls?.len() == 1 => {
            effect.remove_action(call(b)?).unwrap_err();
            return None;
        }
        13 => add(effect.remove_action(call(b)?).map(|()| state.id), -1),
        _ => change.retyped = Some(change_type(effect, &actions(&model, one), b, c)?),
    }
    Some(change)
}

/// Duplicates an item. The copy has to be after it.
fn copy(
    effect: &mut DlseEffect,
    id: ItemId,
    duplicate: fn(&mut DlseEffect, ItemId) -> Result<ItemId>,
) -> Result<ItemId> {
    let place = effect.place(id).unwrap();
    let copy = duplicate(effect, id)?;
    assert_eq!(effect.place(id), Some(place));
    assert_eq!(effect.place(copy), Some(Place { index: place.index + 1, ..place }));
    Ok(copy)
}

fn change_type(effect: &mut DlseEffect, actions: &[ItemId], number: usize, file_type: usize) -> Option<ItemId> {
    let types = make::types(effect.file().format);
    let mut places = Vec::new();
    for &action in actions {
        for index in 0..effect.params(action)?.params.len() {
            let types = types.iter().copied().filter(|&t| effect.can_change_type(action, index, t));
            places.push((action, index, types.collect::<Vec<_>>()));
        }
    }
    places.retain(|(.., types)| !types.is_empty());
    let (action, index, types) = places.get(number % places.len().max(1))?;
    effect.change_type(*action, *index, types[file_type % types.len()]).unwrap();
    Some(*action)
}

/// All items, each with what a change of something else doesn't change.
struct Items {
    contents: HashMap<ItemId, String>,
    /// The kinds of the items and where they are, without the ids.
    shape: Vec<String>,
}

impl Items {
    fn of(effect: &DlseEffect) -> Self {
        let model = FxEffect::from(effect.clone());
        let mut contents = HashMap::new();
        let mut shape = Vec::new();
        let mut add = |id, content: String| {
            let place = effect.place(id).unwrap();
            assert_eq!(model.kind_of(id), Some(place.kind));
            shape.push(format!("{:?} {} {content}", place.kind, place.index));
            assert!(contents.insert(id, content).is_none(), "an id is there twice");
        };
        for one in whole(&model) {
            add(one.root.unwrap(), String::new());
            for state in &one.states {
                assert_eq!(model.state(state.id).as_ref(), Some(state));
                add(state.id, String::new());
                for exit in &state.transitions {
                    assert_eq!(model.exit(exit.id).as_ref(), Some(exit));
                    add(exit.id, format!("{:?}", exit.condition));
                }
            }
            add_actions(effect, &model, &one, &mut add);
        }
        Self { contents, shape }
    }

    /// Those that are still there are the same, and only as many came or went as should.
    fn check(&self, after: &Self, change: &Change) {
        let kept = self.contents.keys().filter(|id| after.contents.contains_key(id)).count();
        for (id, content) in &self.contents {
            let now = after.contents.get(id);
            assert!(now.is_none_or(|now| now == content || change.retyped == Some(*id)), "{content} became {now:?}");
        }
        let (before, after) = (self.contents.len(), after.contents.len());
        match change.added {
            0 => assert_eq!((before, after), (kept, kept)),
            1 => assert!(before == kept && after > kept),
            _ => assert!(before > kept && after == kept),
        }
    }
}

fn add_actions(effect: &DlseEffect, model: &FxEffect, one: &FxVariant, add: &mut impl FnMut(ItemId, String)) {
    for id in actions(model, one) {
        let type_id = model.action(id).unwrap().type_id;
        let values = if effect.is_call_list(id) { Vec::new() } else { text::action(model, id) };
        add(id, format!("{type_id} {}", values.join("\n")));
        for (i, call) in model.values(id).unwrap().iter().enumerate() {
            let call = text::called(call);
            assert_eq!(
                call.map(|call| (effect.place(call).unwrap().parent, effect.place(call).unwrap().index)),
                call.map(|_| (Some(id), i))
            );
        }
    }
}

/// An effect whose first list has one value.
fn with_param(param: Param, format: StreamFormat) -> DlseEffect {
    let mut file = FfxDlse { format, ..FfxDlse::default() };
    file.effect.param_list1 = ParamList::new(vec![param]);
    open_own(file)
}

/// Every type changed to every other.
#[test]
fn changes_types() {
    let rows = rows("types.txt");
    assert!(rows.len() > 60);
    let mut rows = rows.into_iter().peekable();
    for (name, format) in [("DES", StreamFormat::DES), ("DS2", StreamFormat::DS2)] {
        for from in make::types(format) {
            for seed in 0..3 {
                let param = make::param(&mut Rng(seed * 100 + from as u64), format, from, 3);
                let mut changed = vec![name.to_string(), from.to_string(), seed.to_string()];
                for to in -1..89 {
                    let mut effect = with_param(param.clone(), format);
                    let action = FxEffect::from(effect.clone()).node(FxEffect::from(effect.clone()).root().unwrap());
                    let action = action.unwrap().actions[0];
                    let can_change = effect.can_change_type(action, 0, to);
                    assert_eq!(effect.change_type(action, 0, to).is_ok(), can_change);
                    let is_known = format == StreamFormat::DS2 || DES_BODY_TYPES.iter().any(|(des, _)| *des == to);
                    if can_change {
                        assert!(is_known);
                        let param = &effect.params(action).unwrap().params[0];
                        assert_eq!((param.file_type(), param.body.type_id()), (to, make::body_type(to, format)));
                        changed.push(format!("{to}:{}", hash(&effect.file().to_bytes().unwrap())));
                    }
                }
                if changed.len() > 3 {
                    assert_eq!(rows.next(), Some(changed));
                }
            }
        }
    }
    assert_eq!(rows.next(), None);
}

/// What new actions and exits start as after all the files.
#[test]
fn new_items_are_the_most_common() {
    for (name, format) in [("DES", StreamFormat::DES), ("DS2", StreamFormat::DS2)] {
        let mut templates = DlseTemplates::new(format);
        for row in rows("references.txt") {
            let file = file(&row[0]);
            assert_eq!(templates.add(&file).is_ok(), file.format == format);
        }
        let alone = |state| {
            let mut file = FfxDlse { format, ..FfxDlse::default() };
            file.effect.state_map.states.push(state);
            hash(&file.to_bytes().unwrap())
        };
        let new_action = |id| State { actions: vec![templates.new_action(id).unwrap()], ..State::default() };
        let mut lines: Vec<String> = templates
            .actions()
            .into_iter()
            .map(|(id, count)| format!("{id} {count} {}", alone(new_action(id))))
            .collect();
        let exit = templates.new_exit().unwrap();
        assert_eq!(exit.state_index, -1);
        lines.push(format!(
            "exit {} {}",
            templates.exit_count(),
            alone(State { triggers: vec![exit], ..State::default() })
        ));
        assert_eq!(lines.join("\n") + "\n", fixture(&format!("templates_{name}.txt")));
        assert!(templates.new_action(424242).is_none());
    }
    let empty = DlseTemplates::new(StreamFormat::DES);
    assert!(empty.new_exit().is_none() && empty.exit_count() == 0);
}

/// The types that the schema has for a value and that it can be changed to, with its own.
#[test]
fn choices_are_those_of_the_layout() {
    let schema = crate::schema();
    let mut found = 0;
    for (game, format) in [(FfxGame::DES, StreamFormat::DES), (FfxGame::DS2S, StreamFormat::DS2)] {
        for &id in schema.actions.keys() {
            let Some(layout) = schema.layout(id, game) else { continue };
            let count = layout.param_counts[0] as usize;
            let slots = layout.for_count(count);
            let params = slots.iter().take(count);
            let params = params.map(|def| make::param(&mut Rng(id as u64), format, *def.types.last().unwrap(), 3));
            let list = ParamList::new(params.collect());
            let effect = open(crate::with_action(format, id, list), game);
            let action = FxEffect::from(effect.clone()).states()[0].actions[0];
            for (index, def) in slots.iter().take(count).enumerate() {
                let choices = effect.type_choices(action, index);
                let own = effect.params(action).unwrap().params[index].file_type();
                for &file_type in &def.types {
                    let is_choice = choices.iter().any(|choice| choice.id == file_type);
                    let can_change = effect.can_change_type(action, index, file_type);
                    assert_eq!(is_choice, can_change || file_type == own);
                    if can_change {
                        found += 1;
                        let mut effect = effect.clone();
                        effect.change_type(action, index, file_type).unwrap();
                        assert!(FxEffect::from(effect).action(action).unwrap().is_typed);
                    }
                }
                assert!(choices.len() <= def.types.len());
            }
        }
    }
    assert!(found > 50, "{found}");
}
