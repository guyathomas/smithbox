//! Files that differ in one thing, to see that the comparison misses nothing. They are made from the file's structure as
//! JSON, so that no field can be forgotten here.

use sb_fxmodel::fx_model::{self, FxEffect};
use sb_io::SoulsFile;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

/// Changes everything in a file, one thing at a time, but only the first two of a kind. Gives how many changes there were, and where those are that the
/// comparison doesn't show.
pub fn unseen<F>(file: &F, open: fn(F) -> FxEffect) -> (usize, BTreeSet<String>)
where
    F: SoulsFile + Serialize + DeserializeOwned,
{
    // Some files aren't written as they were read
    let file = F::from_bytes(&file.to_bytes().unwrap()).unwrap();
    let bytes = file.to_bytes().unwrap();
    let whole = serde_json::to_value(&file).unwrap();
    let first = fx_model::flatten(&open(F::from_bytes(&bytes).unwrap()));
    let mut places = Vec::new();
    add_places(&whole, String::new(), &mut places);
    let names = names(&whole);
    let mut done: HashMap<String, usize> = HashMap::new();

    let mut count = 0;
    let mut unseen = BTreeSet::new();
    for place in places {
        let kind = without_numbers(&place);
        let times = done.entry(kind.clone()).or_default();
        *times += 1;
        if *times > 2 {
            continue;
        }
        for other in others(whole.pointer(&place).unwrap(), &names) {
            let mut changed = whole.clone();
            *changed.pointer_mut(&place).unwrap() = other;
            // Not everything can be there, and what isn't written makes no difference
            let Ok(changed) = serde_json::from_value::<F>(changed) else { continue };
            let Ok(written) = changed.to_bytes() else { continue };
            if written == bytes {
                continue;
            }
            let Ok(read) = F::from_bytes(&written) else { continue };
            count += 1;
            if fx_model::flatten(&open(read)) == first {
                unseen.insert(kind.clone());
            }
        }
    }
    (count, unseen)
}

/// Everything in a value, as JSON pointers.
fn add_places(value: &Value, place: String, places: &mut Vec<String>) {
    match value {
        Value::Array(items) => {
            items.iter().enumerate().for_each(|(i, item)| add_places(item, format!("{place}/{i}"), places));
        }
        Value::Object(fields) => {
            fields.iter().for_each(|(name, field)| add_places(field, format!("{place}/{name}"), places));
        }
        _ => {}
    }
    places.push(place);
}

/// The names of the types in a file, in order.
fn names(value: &Value) -> Vec<String> {
    fn add(value: &Value, names: &mut BTreeSet<String>) {
        match value {
            Value::String(name) => _ = names.insert(name.clone()),
            Value::Array(items) => items.iter().for_each(|item| add(item, names)),
            Value::Object(fields) => {
                if fields.len() == 1 {
                    names.extend(fields.keys().cloned());
                }
                fields.values().for_each(|field| add(field, names));
            }
            _ => {}
        }
    }
    let mut names_in = BTreeSet::new();
    add(value, &mut names_in);
    names_in.into_iter().collect()
}

/// What could be in the place of a value.
fn others(value: &Value, names: &[String]) -> Vec<Value> {
    // A few of the other types: which of them has the same fields isn't known here
    let others_than = |name: &str| {
        let after = names.iter().position(|other| other == name).map_or(0, |i| i + 1);
        names.iter().cycle().skip(after).take(names.len().min(5) - 1).cloned().collect::<Vec<_>>()
    };
    match value {
        Value::Null => vec![json!(0)],
        Value::Bool(value) => vec![json!(!value)],
        Value::Number(number) => match number.as_i64() {
            Some(int) => vec![json!(int + 1), json!(int - 1), Value::Null],
            None => vec![json!(number.as_f64().unwrap() + 1.0), Value::Null],
        },
        Value::String(name) => others_than(name).into_iter().map(Value::String).collect(),
        Value::Array(items) => {
            let mut lists = vec![items.iter().rev().cloned().collect()];
            if let [first, .., last] = &items[..] {
                lists.push(items[1..].to_vec());
                lists.push([&items[..], std::slice::from_ref(first)].concat());
                lists.push([std::slice::from_ref(last), &items[1..]].concat());
            }
            lists.into_iter().map(Value::Array).collect()
        }
        Value::Object(fields) if fields.len() == 1 => {
            let (name, content) = fields.iter().next().unwrap();
            others_than(name).into_iter().map(|name| json!({ name: content })).collect()
        }
        Value::Object(_) => Vec::new(),
    }
}

/// A place without the indices in lists.
fn without_numbers(place: &str) -> String {
    place.split('/').filter(|part| part.parse::<usize>().is_err()).collect::<Vec<_>>().join("/")
}
