//! Modifiers that several curves share, and what else only an FXR's own properties have.

use crate::structure::{changed, everything};
use crate::support::{fxr_schema, hash, rows};
use crate::{action_ids, game_of, open};
use sb_fx::fxr3::{FxrAction, FxrGame, FxrModifier, FxrProperty};
use sb_fxmodel::fx_model::{FxEffect, FxrEffect, ItemId, ValuePath};
use sb_io::SoulsFile;
use std::sync::Arc;

/// The properties of all actions that have a modifier, as its action, the value and the index.
fn modifier_places(effect: &FxrEffect) -> Vec<(ItemId, ValuePath, usize)> {
    let model = FxEffect::from(effect.clone());
    let mut places = Vec::new();
    for action in action_ids(effect) {
        let curves = model.values(action).unwrap().into_iter().enumerate().filter(|(_, value)| value.kind == CURVE);
        for ((index, _), property) in curves.zip(effect.action(action).unwrap().properties()) {
            places.extend((0..property.modifiers.len()).map(|i| (action, ValuePath::from(index), i)));
        }
    }
    places
}

const CURVE: sb_fxmodel::fx_model::FxValueKind = sb_fxmodel::fx_model::FxValueKind::Curve;

#[test]
fn a_modifier_changes_for_all_that_share_it() {
    for row in rows("modifiers_shared.txt") {
        let name = &row[0];
        let mut effect = open(name, game_of(name));
        let first = effect.fxr().to_bytes().unwrap();
        let places = modifier_places(&effect);
        assert_eq!(places.len() * 2, row.len() - 1, "{name}");
        let mut undos = Vec::new();
        for ((action, path, index), expected) in places.into_iter().zip(row[1..].chunks(2)) {
            let set_seed = |modifier: &mut FxrModifier| sb_fxmodel::fx_model::modifiers::set_seed(modifier, 0, 12345);
            undos.push(effect.edit_modifier(action, path, index, set_seed).unwrap());
            assert_eq!(hash(&effect.fxr().to_bytes().unwrap()), expected[0], "{name}");
            let add = |modifier: &mut FxrModifier| {
                modifier.fields.push(6);
                Ok(())
            };
            undos.push(effect.edit_modifier(action, path, index, add).unwrap());
            assert_eq!(hash(&effect.fxr().to_bytes().unwrap()), expected[1], "{name}");
        }
        for undo in undos.into_iter().rev() {
            let _redo = effect.apply(undo).unwrap();
        }
        assert_eq!(effect.fxr().to_bytes().unwrap(), first, "{name}");
    }
}

/// How often each modifier is there, in order.
fn sharing(effect: &FxrEffect) -> Vec<usize> {
    let modifiers: Vec<&Arc<FxrModifier>> =
        effect.fxr().all_actions().flat_map(FxrAction::properties).flat_map(|p| &p.modifiers).collect();
    modifiers.iter().map(|a| modifiers.iter().filter(|b| Arc::ptr_eq(a, b)).count()).collect()
}

#[test]
fn undo_brings_back_what_shares_a_modifier() {
    let mut effect = open("modifiers_ER", FxrGame::Er);
    let shared = sharing(&effect);
    let places = modifier_places(&effect);
    let index = shared.iter().position(|&count| count > 1).expect("the file has shared modifiers");
    let (action, path, modifier) = places[index];
    let first = everything(&effect);

    let edit = |modifier: &mut FxrModifier| {
        modifier.fields.clear();
        Ok(())
    };
    let undo = effect.edit_modifier(action, path, modifier, edit).unwrap();
    assert_eq!(sharing(&effect), shared);
    let redo = effect.apply(undo).unwrap();
    assert_eq!(sharing(&effect), shared);
    assert!(everything(&effect) == first);
    let undo = effect.apply(redo).unwrap();
    assert_eq!(sharing(&effect), shared);
    let _redo = effect.apply(undo).unwrap();

    // A change of the property itself, and one of the copy that a function made
    let undo = effect
        .edit_property(action, path, |property| {
            Arc::make_mut(&mut property.modifiers[modifier]).fields.clear();
            property.modifiers.push(Arc::default());
            Ok(())
        })
        .unwrap();
    assert_ne!(sharing(&effect), shared);
    let _redo = effect.apply(undo).unwrap();
    assert_eq!(sharing(&effect), shared);
    assert!(everything(&effect) == first);

    // A snapshot from before the change
    let mut effect = FxEffect::from(effect);
    let snapshot = effect.snapshot(action).unwrap();
    let FxEffect::Fxr(fxr) = &mut effect else { panic!() };
    let _undo = fxr.edit_modifier(action, path, modifier, edit).unwrap();
    effect.restore(&snapshot).unwrap();
    let FxEffect::Fxr(fxr) = &effect else { panic!() };
    assert_eq!(sharing(fxr), shared);
    assert!(everything(fxr) == first);
}

/// Two actions that share a modifier: undoing a change of one brings it back for the other too.
#[test]
fn actions_share_a_modifier_again_after_an_undo() {
    let modifier = Arc::new(FxrModifier { type_enum_a: 0xD050, fields: vec![1, 2], ..FxrModifier::default() });
    let property = FxrProperty { modifiers: vec![Arc::clone(&modifier), modifier], ..FxrProperty::default() };
    let mut fxr = sb_fx::Fxr::new(FxrGame::Er, 1);
    for r#type in [9998, 9999] {
        let (properties1, properties2) = (vec![FxrProperty::default()], vec![property.clone()]);
        fxr.root.actions.push(FxrAction { r#type, properties1, properties2, ..FxrAction::default() });
    }
    let effect = FxrEffect::new(fxr, fxr_schema(), FxrGame::Er);
    assert_eq!(sharing(&effect), [4; 4]);
    let [a, b] = effect.node_ids().actions[..] else { panic!() };
    let first = everything(&effect);
    let edit = |modifier: &mut FxrModifier| {
        modifier.fields[1] = 7;
        Ok(())
    };

    let mut changed = effect.clone();
    let undo = changed.edit_modifier(a, 1, 1, edit).unwrap();
    assert_eq!(changed.action(b).unwrap().properties2[0].modifiers[0].fields, [1, 7]);
    let _redo = changed.apply(undo).unwrap();
    assert_eq!(sharing(&changed), [4; 4]);
    assert!(everything(&changed) == first);

    let mut model = FxEffect::from(effect);
    let snapshot = model.snapshot(b).unwrap();
    let FxEffect::Fxr(fxr) = &mut model else { panic!() };
    let _undo = fxr.edit_modifier(a, 1, 0, edit).unwrap();
    model.restore(&snapshot).unwrap();
    let FxEffect::Fxr(fxr) = &model else { panic!() };
    assert_eq!(sharing(fxr), [4; 4]);
    assert!(everything(fxr) == first);
}

#[test]
fn a_property_that_is_not_stored_is_added() {
    let mut fxr = sb_fx::Fxr::new(FxrGame::Er, 1);
    fxr.root.actions.push(FxrAction { r#type: 603, ..FxrAction::default() });
    let mut effect = FxrEffect::new(fxr, fxr_schema(), FxrGame::Er);
    let action = effect.node_ids().actions[0];
    let model = FxEffect::from(effect.clone());
    let path = ValuePath::from(model.values(action).unwrap().iter().rposition(|value| value.kind == CURVE).unwrap());
    assert!(effect.edit_modifier(action, path, 0, |_| Ok(())).is_err());
    assert!(effect.edit_property(action, 0, |_| Ok(())).is_err(), "it isn't a curve");
    let failing = effect.edit_property(action, path, |_| Err(sb_io::Error::invalid_operation("no")));
    assert!(failing.is_err());
    assert_eq!(effect.action(action).unwrap().properties().count(), 0);

    changed(&mut effect, |effect| {
        effect
            .edit_property(action, path, |property| {
                property.modifiers.push(Arc::default());
                Ok(())
            })
            .unwrap()
    });
    let undo = effect.edit_property(action, path, |property| {
        property.modifiers.push(Arc::default());
        Ok(())
    });
    assert!(undo.is_ok());
    let value = FxEffect::from(effect.clone()).value(action, path).unwrap();
    assert!(value.is_stored);
    let stored = effect.action(action).unwrap().properties().last().unwrap();
    assert_eq!(stored.modifiers.len(), 1);
}
