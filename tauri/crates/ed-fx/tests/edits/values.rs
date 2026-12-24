//! Values, curves, what varies them, and the exits of states.

use super::*;
use ed_fx::edits::CurveData;
use sb_fxmodel::fx_model::{modifiers, FxContent, FxCurveContent};
use sb_settings::Settings;

fn world() -> (World, DocId) {
    let world = world_of(ProjectType::ER, &[(300, &sample("view_ER.fxr"))]);
    let doc = world.main(300);
    (world, doc)
}

fn actions(ids: &NodeIds) -> Vec<ItemId> {
    let own = ids.actions.iter().chain(ids.configs.iter().flat_map(|config| &config.actions)).copied();
    own.chain(ids.children.iter().flat_map(actions)).collect()
}

/// The first value whose content is right.
fn find<R>(world: &World, doc: DocId, wanted: impl Fn(&FxContent) -> Option<R>) -> (ItemId, usize, R) {
    let effect = effect(world, doc);
    let found = actions(fxr(&effect).node_ids()).into_iter().find_map(|action| {
        let values = effect.values(action)?;
        values.iter().enumerate().find_map(|(index, value)| Some((action, index, wanted(&value.content)?)))
    });
    found.expect("the sample has one")
}

fn curve(content: &FxContent) -> Option<FxCurveContent> {
    match content {
        FxContent::Curve(content) => Some(content.clone()),
        _ => None,
    }
}

fn plain(content: &FxContent) -> Option<FxCurveContent> {
    let has_modifiers = |content: &FxCurveContent| !content.modifier_types.is_empty();
    curve(content).filter(|content| !has_modifiers(content) && content.curve.value_type.components() == 4)
}

/// A step does something, can be undone, and done again.
fn check(world: &World, doc: DocId, step: impl FnOnce()) {
    let before = bytes(world, doc);
    step();
    let after = bytes(world, doc);
    assert_ne!(before, after);
    world.undo();
    assert_eq!(bytes(world, doc), before);
    redo(world);
    assert_eq!(bytes(world, doc), after);
}

#[test]
fn values_are_set_as_they_are_shown() {
    let (world, doc) = world();
    let (action, index, old) = find(&world, doc, |content| match content {
        FxContent::Numbers(numbers) if numbers.len() == 1 => Some(numbers[0]),
        _ => None,
    });
    let set = |value: Value, is_live: bool| {
        let args = json!({ "view": 0, "doc": doc, "action": action, "path": { "index": index }, "value": value, "isLive": is_live });
        call::<Value>(&world, "fx/value/set", args)
    };
    let new = if old == 1.0 { 0.0 } else { 1.0 };
    let now = || effect(&world, doc).value(action, index).unwrap().content;
    check(&world, doc, || drop(set(json!({ "kind": "Numbers", "value": [new] }), false).unwrap()));
    assert_eq!(now(), FxContent::Numbers(vec![new]));
    world.undo();

    let live = |is_on| {
        world.host.shared.update(|settings: &mut Settings| settings.fx_editor.FxEditor_Live_Preview = is_on);
    };
    live(true);
    // What is only dragged is no step, and is gone with the next
    let before = bytes(&world, doc);
    assert_ne!(set(json!({ "kind": "Numbers", "value": [new] }), true).unwrap(), Value::Null);
    assert_eq!(now(), FxContent::Numbers(vec![new]));
    let root = fxr(&effect(&world, doc)).node_ids().id;
    assert!(edit(&world, doc, &TreeEdit::Delete { item: root }).is_err());
    assert_eq!(bytes(&world, doc), before);
    live(false);
    assert_eq!(set(json!({ "kind": "Numbers", "value": [new] }), true).unwrap(), Value::Null);
    assert_eq!(bytes(&world, doc), before);

    // Of another kind
    assert!(set(json!({ "kind": "List", "value": [1] }), false).is_err());
    assert!(set(json!({ "kind": "Constant", "value": [1] }), false).is_err());
    assert_eq!(bytes(&world, doc), before);
}

#[test]
fn a_curve_is_set_whole() {
    let (world, doc) = world();
    let (action, index, old) = find(&world, doc, plain);
    let set = |value: Value| {
        let args = json!({ "view": 0, "doc": doc, "action": action, "path": { "index": index }, "value": value });
        call::<Value>(&world, "fx/value/set", args)
    };
    let now = || curve(&effect(&world, doc).value(action, index).unwrap().content).unwrap().curve;
    let before = bytes(&world, doc);
    let same = serde_json::to_value(CurveData::new(&old.curve).unwrap()).unwrap();
    set(json!({ "kind": "Curve", "value": same })).unwrap();
    assert_eq!(bytes(&world, doc), before);

    let key = |position: f32, value: f32| json!({ "position": position, "value": [value, 0.5, 0.25, 1] });
    let new = json!({ "function": "Linear", "components": 4, "repeats": true, "keys": [key(0.0, 0.0), key(1.5, 1.0)] });
    check(&world, doc, || drop(set(json!({ "kind": "Curve", "value": new })).unwrap()));
    assert_eq!((now().keyframes.len(), now().r#loop), (2, true));
    check(&world, doc, || drop(set(json!({ "kind": "Constant", "value": [0.5, 0.5, 0.75, 1.0] })).unwrap()));
    assert_eq!(now().constant, Some(vec![0.5, 0.5, 0.75, 1.0]));

    let after = bytes(&world, doc);
    let damaged = [
        json!({ "function": "Linear", "components": 4, "repeats": false, "keys": [{ "position": 0, "value": [1] }] }),
        json!({ "function": "Constant", "components": 2, "repeats": false, "constant": [1] }),
        json!({ "function": "Zero", "components": 5, "repeats": false }),
    ];
    for curve in damaged {
        assert!(set(json!({ "kind": "Curve", "value": curve })).is_err());
    }
    assert!(set(json!({ "kind": "Constant", "value": [1] })).is_err());
    assert_eq!(bytes(&world, doc), after);
}

#[test]
fn modifiers_vary_a_curve() {
    let (world, doc) = world();
    let (action, index, _) = find(&world, doc, plain);
    let run = |edit: Value| {
        let args = json!({ "view": 0, "doc": doc, "action": action, "path": { "index": index }, "edit": edit });
        call::<Value>(&world, "fx/value/modifier", args)
    };
    let types = || curve(&effect(&world, doc).value(action, index).unwrap().content).unwrap().modifier_types;
    check(&world, doc, || drop(run(json!({ "kind": "add", "modifierType": modifiers::RANDOM_DELTA })).unwrap()));
    check(&world, doc, || drop(run(json!({ "kind": "add", "modifierType": modifiers::EXTERNAL_VALUE1 })).unwrap()));
    assert_eq!(types(), [modifiers::RANDOM_DELTA, modifiers::EXTERNAL_VALUE1]);
    let range = json!({ "kind": "range", "index": 0, "range": 0, "values": [0.5, 0.25, 0.125, 0] });
    check(&world, doc, || drop(run(range).unwrap()));
    check(&world, doc, || drop(run(json!({ "kind": "seed", "index": 0, "component": 1, "seed": 77 })).unwrap()));
    check(&world, doc, || drop(run(json!({ "kind": "externalValue", "index": 1, "id": 2000 })).unwrap()));
    let factor = json!({ "function": "Linear", "components": 4, "repeats": false, "keys": [
        { "position": 0, "value": [0, 0, 0, 0] }, { "position": 1, "value": [1, 1, 1, 1] }] });
    let result = run(json!({ "kind": "factor", "index": 1, "curve": factor }));
    assert!(result.is_ok(), "{result:?}");

    let before = bytes(&world, doc);
    for wrong in [
        json!({ "kind": "remove", "index": 2 }),
        json!({ "kind": "externalValue", "index": 0, "id": 1 }),
        json!({ "kind": "seed", "index": 0, "component": 4, "seed": 1 }),
        json!({ "kind": "add", "modifierType": 1 }),
    ] {
        assert!(run(wrong.clone()).is_err(), "{wrong}");
        assert_eq!(bytes(&world, doc), before);
    }
    check(&world, doc, || drop(run(json!({ "kind": "remove", "index": 0 })).unwrap()));
    assert_eq!(types(), [modifiers::EXTERNAL_VALUE1]);
}

#[test]
fn exits_change_as_a_whole_or_in_part() {
    let (world, doc) = world();
    let state = effect(&world, doc).states()[0].id;
    let exit = edit(&world, doc, &TreeEdit::AddExit { state }).unwrap().unwrap();
    let run = |edit: Value| {
        call::<Value>(&world, "fx/exit/set", json!({ "view": 0, "doc": doc, "exit": exit, "edit": edit }))
    };
    let now = || fxr(&effect(&world, doc)).exit(exit).unwrap().clone();
    assert_eq!((now().operator, now().target_state, now().left.float_value(), now().right.r#type), (3, -1, 1.0, -1));
    check(&world, doc, || drop(run(json!({ "kind": "target", "state": 0 })).unwrap()));
    check(&world, doc, || drop(run(json!({ "kind": "operator", "part": [], "operator": "!=" })).unwrap()));
    check(&world, doc, || drop(run(json!({ "kind": "constant", "part": [0], "value": 2.5 })).unwrap()));
    check(&world, doc, || drop(run(json!({ "kind": "operand", "part": [1], "operandType": -3 })).unwrap()));
    check(&world, doc, || drop(run(json!({ "kind": "externalValue", "part": [1], "id": 42 })).unwrap()));
    assert_eq!((now().operator, now().target_state, now().left.float_value()), (1, 0, 2.5));
    assert_eq!((now().right.r#type, now().right.has_value, now().right.int_value()), (-3, true, 42));

    let before = bytes(&world, doc);
    let states = effect(&world, doc).states().len();
    for wrong in [
        json!({ "kind": "target", "state": states }),
        json!({ "kind": "target", "state": -2 }),
        json!({ "kind": "operator", "part": [0], "operator": "<" }),
        json!({ "kind": "operator", "part": [], "operator": ">" }),
        json!({ "kind": "constant", "part": [1], "value": 1 }),
        json!({ "kind": "constant", "part": [2], "value": 1 }),
        json!({ "kind": "argument", "part": [0], "index": 1, "unknown": 1 }),
    ] {
        assert!(run(wrong.clone()).is_err(), "{wrong}");
        assert_eq!(bytes(&world, doc), before);
    }
}

#[test]
fn a_slot_gets_the_first_example_of_an_action() {
    let case: Value = serde_json::from_str(include_str!("../fixtures/edits/er.json")).unwrap();
    let data = |name: &str| world::from_base64(case[name].as_str().unwrap());
    let world = world_of(ProjectType::ER, &[(100, &data("Host")), (200, &data("Target"))]);
    let doc = world.main(200);
    let config = node_at(&effect(&world, doc), "0").configs[0].id;
    let slots = || call::<Value>(&world, "fx/tree/slots", json!({ "doc": doc, "item": config })).unwrap();
    let before = slots();
    // The config has the first 5 slots only
    let choices = |slot: &Value| slot["choices"].as_array().unwrap().clone();
    let (slot, wanted) = before
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .skip(6)
        .find_map(|(slot, info)| {
            let known = choices(info).into_iter().find(|choice| choice["example"] != Value::Null)?;
            Some((slot, known["actionType"].as_i64().unwrap() as i32))
        })
        .unwrap();
    let set = |slot, action_type| edit(&world, doc, &TreeEdit::SetSlot { config, slot, action_type });
    let mut new = None;
    check(&world, doc, || new = set(slot, Some(wanted)).unwrap());
    assert_eq!(slots()[slot]["actionType"], wanted);
    assert_eq!(i32::from(fxr(&effect(&world, doc)).action(new.unwrap()).unwrap().r#type), wanted);
    let after = bytes(&world, doc);
    assert!(set(99, None).is_err());
    assert!(set(slot + 1, Some(wanted)).is_err());
    assert_eq!(set(slot, Some(12345)).unwrap_err().code, ErrorCode::Refused);
    assert_eq!(bytes(&world, doc), after);

    // An action goes over one of its slot only
    let paste = |action| edit(&world, doc, &TreeEdit::PasteOver { action });
    let copied = new.unwrap();
    assert_eq!(paste(copied).unwrap_err().code, ErrorCode::Refused, "nothing is copied yet");
    call::<()>(&world, "fx/tree/copy", json!({ "doc": doc, "item": copied })).unwrap();
    assert_eq!(call::<Value>(&world, "fx/tree/clipboard", json!(null)).unwrap()["action"], "f000000200");
    paste(copied).unwrap();
    assert_eq!(bytes(&world, doc), after);
    let other = fxr(&effect(&world, doc)).action_ids(config).unwrap()[0];
    assert_eq!(paste(other).unwrap_err().code, ErrorCode::Refused);

    // The second state uses the other config
    let map = || fxr(&effect(&world, doc)).fxr().root.children[0].actions[0].section10s[0].clone();
    assert_eq!(map(), [1, 0]);
    check(&world, doc, || assert!(edit(&world, doc, &TreeEdit::UseConfig { config, state: 0 }).is_ok()));
    assert_eq!(map(), [0, 0]);
    assert!(edit(&world, doc, &TreeEdit::UseConfig { config, state: 2 }).is_err());
}
