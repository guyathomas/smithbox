//! Values that are found by name, that don't change, or that can't be.

use crate::support::{fxr_schema, random_curve, value_type, Rng};
use crate::{action_ids, one, open, GAMES};
use sb_fx::fxr3::{Fxr, FxrAction, FxrGame, FxrPropertyFunction as Function};
use sb_fxmodel::fx_model::{FxContent, FxEffect, FxFormat, FxItemKind, FxrEffect, ItemId, ValuePath};

fn typed(r#type: i16) -> (FxEffect, ItemId) {
    one(FxrGame::Er, FxrAction { r#type, ..FxrAction::default() })
}

fn fxr(effect: &FxEffect) -> &FxrEffect {
    match effect {
        FxEffect::Fxr(effect) => effect,
        _ => panic!(),
    }
}

#[test]
fn values_are_found_by_name() {
    let (effect, action) = typed(603);
    for (i, value) in effect.values(action).unwrap().into_iter().enumerate() {
        assert_eq!(effect.find_value(action, &value.name), Some(ValuePath::from(i)));
        assert_eq!(effect.value(action, i), Some(value));
    }
    assert_eq!(effect.find_value(action, "nothing"), None);
}

#[test]
fn numbers_that_stay_keep_their_words() {
    // An angle in radians in the file, and a vector of which one component changes
    for r#type in fxr_schema().actions.iter().map(|action| action.r#type as i16) {
        let (mut effect, action) = typed(r#type);
        for (i, value) in effect.values(action).unwrap().iter().enumerate() {
            let FxContent::Numbers(shown) = &value.content else { continue };
            effect.set_numbers(action, i, shown).unwrap();
            assert!(fxr(&effect).action(action).unwrap().fields1.is_empty(), "nothing changes, so nothing is stored");
            let mut changed: Vec<f64> = shown.iter().map(|_| 0.1).collect();
            let before = effect.snapshot(action).unwrap();
            effect.set_numbers(action, i, &changed).unwrap();
            let words = fxr(&effect).action(action).unwrap().clone();
            changed[0] = 0.7;
            effect.set_numbers(action, i, &changed).unwrap();
            let now = fxr(&effect).action(action).unwrap();
            let differing = words.fields1.iter().chain(&words.fields2).zip(now.fields1.iter().chain(&now.fields2));
            assert!(differing.filter(|(a, b)| a != b).count() <= 1);
            effect.restore(&before).unwrap();
        }
    }
}

#[test]
fn a_change_that_fails_changes_nothing() {
    let (mut effect, action) = typed(603);
    let first = effect.to_bytes().unwrap();
    let values = effect.values(action).unwrap();
    let find = |is: fn(&FxContent) -> bool| values.iter().rposition(|value| is(&value.content)).unwrap();
    let number = find(|content| matches!(content, FxContent::Numbers(_)));
    let curve = find(|content| matches!(content, FxContent::Curve(_)));

    assert!(effect.set_numbers(action, number, &[1.0, 2.0, 3.0, 4.0, 5.0]).is_err());
    assert!(effect.set_numbers(action, number, &[]).is_err());
    assert!(effect.set_numbers(action, curve, &[1.0]).is_err());
    assert!(effect.set_list(action, number, &[1]).is_err());
    let mut bad = random_curve(&mut Rng(1), Function::Linear, value_type(0));
    assert!(effect.set_curve(action, number, &bad).is_err());
    bad.keyframes[0].value.clear();
    assert!(effect.set_curve(action, curve, &bad).is_err());
    let good = random_curve(&mut Rng(1), Function::Linear, value_type(0));
    assert!(effect.set_curve(action, ValuePath { index: curve, inner: 1 }, &good).is_err());
    assert!(effect.value(action, ValuePath { index: curve, inner: 1 }).is_none());
    assert!(effect.set_numbers(action, 100_000, &[1.0]).is_err());
    assert_eq!(effect.to_bytes().unwrap(), first);
    effect.set_curve(action, curve, &good).unwrap();
    assert_ne!(effect.to_bytes().unwrap(), first);
}

#[test]
fn items_that_do_not_exist_give_nothing() {
    let mut effect = open("small_ER", FxrGame::Er);
    let config = effect.insert_config(effect.node_ids().id, 0, Default::default()).unwrap().0;
    let _undo = effect.remove_config(config).unwrap();
    let root = effect.node_ids().id;
    let action = action_ids(&effect)[0];
    let mut effect = FxEffect::from(effect);
    let first = effect.to_bytes().unwrap();
    for (id, is) in [(config, None), (root, Some(FxItemKind::Node)), (action, Some(FxItemKind::Action))] {
        assert_eq!(effect.kind_of(id), is);
        assert_eq!(effect.node(id).is_some(), is == Some(FxItemKind::Node));
        assert_eq!(effect.action(id).is_some(), is == Some(FxItemKind::Action));
        assert_eq!(effect.snapshot(id).is_some(), is == Some(FxItemKind::Action));
        assert!(effect.config(id).is_none() && effect.state(id).is_none() && effect.exit(id).is_none());
        if is != Some(FxItemKind::Action) {
            assert!(effect.values(id).is_none() && effect.value(id, 0).is_none());
            assert!(effect.set_numbers(id, 0, &[1.0]).is_err());
            assert!(effect.set_list(id, 0, &[1]).is_err());
        }
        // The exits of this format are changed in other ways
        assert!(effect.set_exit_target(id, 0).is_err());
        assert!(effect.set_exit_operator(id, &[], "==").is_err());
        assert!(effect.set_exit_constant(id, &[0], 1).is_err());
        assert!(effect.set_exit_argument(id, &[1], 1, 1).is_err());
    }
    assert_eq!(effect.to_bytes().unwrap(), first);
}

#[test]
fn the_items_of_a_state_are_found() {
    let effect = FxEffect::from(open("small_ER", FxrGame::Er));
    let states = effect.states();
    assert_eq!(states.len(), 3);
    for state in &states {
        assert_eq!(effect.state(state.id).as_ref(), Some(state));
        assert_eq!(effect.kind_of(state.id), Some(FxItemKind::State));
        for exit in &state.transitions {
            assert_eq!(effect.exit(exit.id).as_ref(), Some(exit));
            assert_eq!(effect.kind_of(exit.id), Some(FxItemKind::Exit));
        }
    }
    let node = effect.node(effect.root().unwrap()).unwrap();
    for config in node.configs.unwrap() {
        assert_eq!(effect.config(config.id), Some(config));
    }
}

#[test]
fn the_id_and_the_lists_are_set() {
    for game in GAMES {
        let mut effect = FxEffect::from(open(&format!("small_{}", game.name()), game));
        assert_eq!(effect.format(), FxFormat::Fxr3);
        assert!(effect.variants().is_empty());
        effect.set_effect_id(77);
        assert_eq!(effect.effect_id(), 77);
        let proxies = effect.clone();
        effect.update_lists();
        let fxr = fxr(&effect).fxr();
        if game == FxrGame::Ds3 {
            assert!(fxr.sfx_references.is_empty());
        } else {
            assert_eq!(fxr.sfx_references, fxr.compute_references().sfx);
        }
        assert_eq!(effect.states(), proxies.states());
    }
}

/// The items are new, even those that are the same in the file.
#[test]
fn putting_back_a_file_gives_new_ids() {
    let mut effect = FxEffect::from(open("small_AC6", FxrGame::Ac6));
    let bytes = effect.to_bytes().unwrap();
    let old = action_ids(fxr(&effect));
    let states = effect.states();
    let snapshot = effect.snapshot(old[0]).unwrap();
    assert!(effect.restore_file(&bytes[..100]).is_err());
    assert_eq!(action_ids(fxr(&effect)), old);

    effect.restore_file(&bytes).unwrap();
    assert_eq!(effect.to_bytes().unwrap(), bytes);
    assert!(old.iter().all(|&id| effect.kind_of(id).is_none() && effect.action(id).is_none()));
    assert!(states.iter().all(|state| effect.state(state.id).is_none()));
    assert!(effect.restore(&snapshot).is_err());
    let new = action_ids(fxr(&effect));
    assert_eq!(new.len(), old.len());
    assert!(new.iter().all(|&id| effect.action(id).is_some()));
}

#[test]
fn a_snapshot_of_another_format_is_refused() {
    let schema = sb_fx::ffxdlse::FfxSchema::parse(&crate::support::schema_text("ffx_schema.json")).unwrap();
    let game = sb_fx::ffxdlse::FfxGame::DS2;
    let file = sb_fx::FfxDlse::default();
    let mut other = FxEffect::from(sb_fxmodel::fx_model::DlseEffect::new(file, schema.into(), game));
    let (effect, action) = typed(603);
    assert_eq!(other.format(), FxFormat::Dlse);
    assert!(other.restore(&effect.snapshot(action).unwrap()).is_err());
}

#[test]
fn an_effect_serialises_for_the_interface() {
    let effect = FxEffect::from(open("small_NR", FxrGame::Nr));
    let node = serde_json::to_value(effect.node(effect.root().unwrap()).unwrap()).unwrap();
    assert_eq!(node["kind"], "Root");
    assert!(node["id"].is_u64());
    let path: ValuePath = serde_json::from_str(r#"{"index": 3}"#).unwrap();
    assert_eq!(path, ValuePath::from(3));
    assert_eq!(fxr(&effect).fxr(), &Fxr::clone(fxr(&effect).fxr()));
}

/// Any NaN is the same as another one, but its bits stay.
#[test]
fn numbers_set_to_themselves_keep_their_bits() {
    let mut count = 0;
    for def in &fxr_schema().actions {
        let words = vec![0x7F80_0001; 40];
        let action = FxrAction { r#type: def.r#type as i16, fields1: words, ..FxrAction::default() };
        let (mut effect, id) = one(FxrGame::Er, action);
        let before = effect.to_bytes().unwrap();
        for (i, value) in effect.values(id).unwrap().into_iter().enumerate() {
            if let FxContent::Numbers(numbers) = value.content {
                effect.set_numbers(id, i, &numbers).unwrap();
                count += usize::from(numbers.iter().any(|number| number.is_nan()));
                assert_eq!(effect.to_bytes().unwrap(), before, "{} {}", def.name, value.name);
            }
        }
    }
    assert!(count > 50, "{count}");
}
