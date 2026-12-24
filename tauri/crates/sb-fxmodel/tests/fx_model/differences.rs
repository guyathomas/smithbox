//! Merging takes two effects for the same if the comparison finds nothing. So it has to find a change of anything that a
//! file stores, but for what is named here.

use crate::support::{fxr_schema, Rng};
use crate::{file, game_of, one, raw_action};
use sb_fx::fxr3::{Fxr, FxrCurve, FxrGame, FxrProperty, FxrPropertyFunction as Function};
use sb_fxmodel::fx_model::{diff, FxEffect, FxrEffect};
use sb_io::SoulsFile;
use serde_json::{json, Value};

/// The paths to all values, with the lists and records that they are in.
fn paths(value: &Value, path: &str, found: &mut Vec<String>) {
    found.push(path.into());
    match value {
        Value::Array(items) => {
            items.iter().enumerate().for_each(|(i, item)| paths(item, &format!("{path}/{i}"), found));
        }
        Value::Object(fields) => fields.iter().for_each(|(name, field)| paths(field, &format!("{path}/{name}"), found)),
        _ => (),
    }
}

/// What can be there instead of a value. Not all of them have the right type.
fn others(value: &Value) -> Vec<Value> {
    match value {
        Value::Number(number) => {
            let number = number.as_i64().unwrap();
            vec![json!(number + 1), json!(number - 1), json!(number ^ 1 << 22)]
        }
        Value::Bool(value) => vec![json!(!value)],
        Value::Array(items) if items.is_empty() => vec![json!([0])],
        Value::Array(items) => {
            let longer: Vec<_> = items.iter().chain(items.last()).collect();
            vec![json!(items[1..]), json!(items[..items.len() - 1]), json!(longer)]
        }
        Value::String(_) => {
            let names = ["Scalar", "Vector2", "Vector3", "Zero", "One", "Constant", "Linear", "DarkSouls3", "Sekiro"];
            names.iter().map(|name| json!(name)).filter(|other| other != value).collect()
        }
        _ => Vec::new(),
    }
}

fn is_ignored(file: &Value, path: &str) -> bool {
    // Files are found by their id, saving makes the lists anew, and the others are how it is stored
    let of_file = ["/id", "/sfx_references", "/external_values", "/zero_empty_offsets", "/component_bounds_from_last"];
    of_file.iter().any(|name| path.starts_with(name)) || path.ends_with("/type_enum_b") || is_bound(file, path)
}

/// Whether this is a bound of a curve, which follows from the rest. Those of modifiers are compared with all they store.
fn is_bound(file: &Value, path: &str) -> bool {
    let Some((property, index)) = path.rsplit_once("/fields/") else { return false };
    let property: FxrProperty = serde_json::from_value(file.pointer(property).unwrap().clone()).unwrap_or_default();
    if path.contains("/modifiers/") || FxrCurve::decode(&property).is_err() {
        return false;
    }
    let components = property.value_type.components();
    let first = match property.function {
        Function::Zero | Function::One | Function::Constant | Function::Unknown(_) => return false,
        Function::ComponentHermite => 1 + components,
        _ => 1,
    };
    (first..first + 2 * components).contains(&index.parse().unwrap())
}

/// The changes that the comparison should find and doesn't, or the other way round.
fn unexpected(fxr: &Fxr, game: FxrGame) -> Vec<String> {
    let effect = |fxr: &Fxr| FxEffect::from(FxrEffect::new(fxr.clone(), fxr_schema(), game));
    let same = effect(fxr);
    let file = serde_json::to_value(fxr).unwrap();
    // Without what is remembered of how it was stored, as the changed ones
    let bytes = serde_json::from_value::<Fxr>(file.clone()).unwrap().to_bytes().ok();
    let mut found = Vec::new();
    paths(&file, "", &mut found);

    let mut unexpected = Vec::new();
    let mut changed = file.clone();
    for path in found {
        let is_ignored = is_ignored(&file, &path);
        let old = changed.pointer(&path).unwrap().clone();
        for other in others(&old) {
            let text = format!("{path} {old} -> {other}");
            *changed.pointer_mut(&path).unwrap() = other;
            let Ok(changed) = serde_json::from_value::<Fxr>(changed.clone()) else { continue };
            let is_stored = bytes.is_none() || changed.to_bytes().ok() != bytes;
            if is_stored && diff(&same, &effect(&changed)).is_empty() != is_ignored {
                unexpected.push(text);
            }
        }
        *changed.pointer_mut(&path).unwrap() = old;
    }
    unexpected
}

#[test]
fn finds_a_change_of_anything() {
    for name in ["small_DS3", "mixed_NR", "modifiers_AC6", "operands_3FFD", "operands_3FFF"] {
        assert_eq!(unexpected(&Fxr::from_bytes(&file(name)).unwrap(), game_of(name)), [""; 0], "{name}");
    }
    for seed in 0..2 {
        let (FxEffect::Fxr(effect), _) = one(FxrGame::Er, raw_action(&mut Rng(seed), FxrGame::Er, 9999)) else {
            panic!()
        };
        assert_eq!(unexpected(effect.fxr(), FxrGame::Er), [""; 0], "{seed}");
    }

    // A value that isn't stored is the same as its default, and one NaN the same as another
    let effect = Fxr::from_bytes(&file("bounds_nan")).unwrap();
    let expected = [
        "/root/actions/0/fields2 [] -> [0]",
        "/root/actions/0/properties1/0/fields/7 4290772992 -> 4290772993",
        "/root/actions/0/properties1/0/fields/7 4290772992 -> 4290772991",
    ];
    assert_eq!(unexpected(&effect, FxrGame::Er), expected);
}
