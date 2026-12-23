//! Files that are cut or have wrong bytes: they are refused, or can be shown and changed like any other.

use crate::support::Rng;
use crate::text::{self, actions, exits, nodes};
use crate::{edit, random, schema, GAMES};
use sb_fx::fxr1::Fxr1;
use sb_fxmodel::fx_model::{self, usage, FxEffect, Fxr1Effect, Fxr1Templates, ItemId};
use sb_io::{Result, SoulsFile};
use std::path::Path;

/// Does everything with an effect that can be done.
pub fn use_all(file: Fxr1, rng: &mut Rng) {
    let mut templates = Fxr1Templates::new();
    let has_templates = templates.add(&file).is_ok();
    let mut fxr1 = Fxr1Effect::new(file, schema(), GAMES[rng.below(3)]);
    let mut effect = FxEffect::from(fxr1.clone());
    text::effect(&effect);
    fx_model::flatten(&effect);
    usage::resources(&effect);
    usage::targets(&effect);
    let first = effect.to_bytes();
    let actions = actions(&effect);
    for _ in 0..if actions.is_empty() { 0 } else { 4 } {
        let action = actions[rng.below(actions.len())];
        let count = effect.values(action).unwrap().len();
        if count > 0 {
            let before = effect.snapshot(action).unwrap();
            let index = rng.below(count);
            edit::value(rng, &mut effect, action, index);
            effect.restore(&before).unwrap();
        }
    }
    for (exit, state_count) in exits(&effect) {
        let before = effect.snapshot(exit).unwrap();
        edit::exit(rng, &mut effect, exit, state_count);
        effect.restore(&before).unwrap();
    }
    // A damaged file can be one that can't be written
    if let Ok(first) = first {
        assert_eq!(effect.to_bytes().unwrap(), first);
        if has_templates {
            (0..8).for_each(|_| change(&mut fxr1, &templates, rng));
        }
    }
    fxr1.retarget_calls(1, 2);
    let mut effect = FxEffect::from(fxr1);
    effect.set_effect_id(5);
    if let Ok(bytes) = effect.to_bytes() {
        effect.restore_file(&bytes).unwrap();
    }
}

/// Changes the structure at random, which can also be refused here.
fn change(fxr1: &mut Fxr1Effect, templates: &Fxr1Templates, rng: &mut Rng) {
    let effect = FxEffect::from(fxr1.clone());
    let mut items: Vec<ItemId> = nodes(&effect).iter().map(|node| node.id).collect();
    items.extend(nodes(&effect).iter().flat_map(|node| node.states.iter().flatten().map(|state| state.id)));
    items.extend(exits(&effect).iter().map(|(id, _)| id));
    items.extend(actions(&effect));
    if items.is_empty() || effect.to_bytes().is_ok_and(|bytes| bytes.len() > 40000) {
        return;
    }
    let [a, b] = [(); 2].map(|()| items[rng.below(items.len())]);
    let [i, j] = [(); 2].map(|()| rng.below(5));
    let types = templates.actions();
    let new = types.get_index(rng.below(types.len().max(1))).and_then(|(&id, _)| templates.new_action(id));
    let results = [
        fxr1.add_state(a).map(|_| ()),
        fxr1.duplicate_state(a).map(|_| ()),
        fxr1.duplicate_exit(a).map(|_| ()),
        fxr1.duplicate_action(a).map(|_| ()),
        fxr1.duplicate_call(a, i).map(|_| ()),
        fxr1.exits_into(a).map(|_| ()),
        fxr1.swap_states(a, b),
        fxr1.move_action(a, i),
        fxr1.move_call(a, i, j),
        new.map_or(Ok(()), |new| fxr1.insert_action(a, i, &new).map(|_| ())),
        templates.new_exit().map_or(Ok(()), |new| fxr1.insert_exit(a, i, &new).map(|_| ())),
        fxr1.copy_item(b).map_or(Ok(()), |part| fxr1.insert_call(a, i, &part).map(|_| ())),
        fxr1.remove_call(a, j),
        fxr1.remove_action(b),
        fxr1.remove_exit(b),
        fxr1.remove_state(b),
    ];
    assert!(results.iter().any(Result::is_err));
    text::effect(&fxr1.clone().into());
}

/// Changes some bytes, and cuts some files.
fn damaged(bytes: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    for _ in 0..rng.below(4) + 1 {
        let index = rng.below(bytes.len());
        bytes[index] = if rng.below(2) == 0 { rng.next() as u8 } else { [0, 1, 0x7F, 0x80, 0xFF][rng.below(5)] };
    }
    if rng.below(8) == 0 {
        bytes.truncate(rng.below(bytes.len()));
    }
    bytes
}

fn use_damaged(bytes: &[u8], count: usize, rng: &mut Rng) -> usize {
    let files = (0..count).filter_map(|_| Fxr1::from_bytes(&damaged(bytes, rng)).ok());
    let files: Vec<Fxr1> = files.collect();
    let readable = files.len();
    files.into_iter().for_each(|file| use_all(file, rng));
    readable
}

#[test]
fn damaged_files_do_no_harm() {
    let mut rng = Rng(99);
    let mut readable = 0;
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sb-fx/tests/fixtures/fxr1");
    let mut paths: Vec<_> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.retain(|path| path.extension().is_some_and(|extension| extension == "bin"));
    paths.sort();
    assert!(paths.len() > 50);
    for path in paths {
        let bytes = std::fs::read(path).unwrap();
        // As it is first, with the empty nodes that some have
        use_all(Fxr1::from_bytes(&bytes).unwrap(), &mut rng);
        readable += use_damaged(&bytes, 10, &mut rng);
    }
    for seed in 0..36 {
        let bytes = random(seed).to_bytes().unwrap();
        readable += use_damaged(&bytes, 10, &mut rng);
    }
    assert!(readable > 250, "{readable}");
}

/// References that lead anywhere, which no file that is read can have all of.
#[test]
fn objects_that_refer_to_any_other_do_no_harm() {
    let mut rng = Rng(7);
    for number in 0..200 {
        let mut file = random(number % 36);
        let mut objects = file.walk(sb_fx::fxr1::ObjectId::Node(file.root.unwrap()));
        for _ in 0..rng.below(12) + 1 {
            let object = objects[rng.below(objects.len())];
            let changed = rng.below(6);
            let mut index = 0;
            file.map_links(object, |link| {
                index += 1;
                if index != changed + 1 {
                    link
                } else {
                    (rng.below(4) != 0).then(|| objects[rng.below(objects.len())])
                }
            });
        }
        objects.clear();
        use_all(file, &mut rng);
    }
}
