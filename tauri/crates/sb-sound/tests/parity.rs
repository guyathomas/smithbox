//! Compares with what the C# application reads (tauri/parity-app).

mod common;

use common::{files, fixture, hash, read};
use sb_sound::*;
use serde_json::{json, Value};
use std::collections::HashSet;

/// Lists the differences between two JSON values.
fn compare(expected: &Value, actual: &Value, path: &str, differences: &mut Vec<String>) {
    match (expected, actual) {
        (Value::Object(expected), Value::Object(actual)) if expected.keys().eq(actual.keys()) => {
            for ((key, expected), actual) in expected.iter().zip(actual.values()) {
                compare(expected, actual, &format!("{path}.{key}"), differences);
            }
        }
        (Value::Array(expected), Value::Array(actual)) if expected.len() == actual.len() => {
            for (i, (expected, actual)) in expected.iter().zip(actual).enumerate() {
                compare(expected, actual, &format!("{path}[{i}]"), differences);
            }
        }
        (Value::Object(expected), Value::Object(actual)) => {
            let keys = |object: &serde_json::Map<String, Value>| object.keys().cloned().collect::<Vec<_>>().join(", ");
            differences.push(format!("{path}: {} in C#, {} here", keys(expected), keys(actual)));
        }
        _ if expected != actual => differences.push(format!("{path}: {expected} in C#, {actual} here")),
        _ => (),
    }
}

fn assert_same(name: &str, expected: &Value, actual: &Value) {
    let mut differences = Vec::new();
    compare(expected, actual, "", &mut differences);
    differences.truncate(20);
    assert!(differences.is_empty(), "{name}: {differences:#?}");
}

fn json_fixture(name: &str) -> Value {
    serde_json::from_slice(&fixture(name)).unwrap()
}

#[test]
fn files_match() {
    for (folder, at_least) in [("fsb", 25), ("fev", 21), ("bank", 18), ("wem", 38), ("info", 8)] {
        let names = files(folder);
        assert!(names.len() >= at_least, "only {} files in {folder}", names.len());
        for name in names {
            assert_same(&name, &json_fixture(&format!("{name}.json")), &read(&name, &fixture(&format!("{name}.bin"))));
        }
    }
}

/// The values C# reads from damaged files, as the generator turns them into a hash.
fn value_hash(value: &Value) -> u32 {
    fn add(value: &Value, text: &mut String) {
        match value {
            Value::Null => text.push('~'),
            Value::Object(object) => {
                text.push('{');
                for (key, value) in object {
                    text.push_str(key);
                    text.push(':');
                    add(value, text);
                }
                text.push('}');
            }
            Value::Array(items) => {
                text.push('[');
                items.iter().for_each(|item| add(item, text));
                text.push(']');
            }
            Value::String(value) => {
                text.push_str(value);
                text.push(',');
            }
            Value::Bool(value) => *text += &format!("{value},"),
            Value::Number(value) => *text += &format!("{value},"),
        }
    }
    let mut text = String::new();
    add(value, &mut text);
    hash(text.as_bytes())
}

/// Makes the same changes as the generator, and compares what comes of them.
#[test]
fn damaged_files_match() {
    let list = String::from_utf8(fixture("damaged.txt")).unwrap();
    let (mut name, mut data) = ("", Vec::new());
    let mut count = 0;
    let mut wrong = Vec::new();
    for line in list.lines() {
        if let Some(next) = line.strip_prefix('>') {
            name = next;
            data = fixture(&format!("{name}.bin"));
            continue;
        }
        let words: Vec<_> = line.split(' ').collect();
        let position = usize::from_str_radix(words[0], 16).unwrap();
        let mut damaged = data.clone();
        match words[1] {
            "cut" => damaged.truncate(position),
            value => damaged[position] = u8::from_str_radix(value, 16).unwrap(),
        }
        count += 1;
        let actual = read(name, &damaged);
        if value_hash(&actual) != u32::from_str_radix(words[2], 16).unwrap() {
            wrong.push(format!("{name} {line}: {actual}"));
        }
    }
    assert!(count > 3000, "only {count} files");
    assert!(wrong.is_empty(), "{} of {count} differ:\n{}", wrong.len(), wrong.join("\n"));
}

/// What the generator (Changed) tries in every place of some small files: values around the limits, and each bit alone.
fn values() -> Vec<i32> {
    let limits = [32, 64, 127, 256, 1024, 4096, 100_000, 200_000].into_iter().flat_map(|v| v - 1..=v + 1);
    (-2..=20).chain(limits).chain((4..32).map(|bit| 1 << bit)).collect()
}

#[test]
fn changed_files_match() {
    let list = String::from_utf8(fixture("changed.txt")).unwrap();
    let values = values();
    let (mut count, mut wrong) = (0, Vec::new());
    for file in list.split_terminator('>').skip(1) {
        let (name, hashes) = file.split_once('\n').unwrap();
        let data = fixture(&format!("{name}.bin"));
        let mut read_all = |files: &mut dyn Iterator<Item = Vec<u8>>| {
            files.fold(2166136261, |h: u32, file| {
                count += 1;
                (h ^ value_hash(&read(name, &file))).wrapping_mul(16777619)
            })
        };
        let with = |position: usize, value: i32| {
            let mut changed = data.clone();
            changed[position..position + 4].copy_from_slice(&value.to_le_bytes());
            changed
        };
        for (position, line) in hashes.lines().enumerate() {
            let actual = match line.split_once(' ') {
                None => read_all(&mut values.iter().map(|&value| with(position, value))),
                Some(("cut", _)) => read_all(&mut (0..data.len()).map(|length| data[..length].to_vec())),
                Some(_) => {
                    let lgcy = data.windows(4).position(|id| id == b"LGCY").unwrap();
                    read_all(&mut (0..data.len() - lgcy).map(|length| with(lgcy + 4, length as i32)))
                }
            };
            if actual != u32::from_str_radix(line.rsplit(' ').next().unwrap(), 16).unwrap() {
                wrong.push(format!("{name} at {position:X}: {line}"));
            }
        }
    }
    assert!(count > 100_000, "only {count} files");
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn names_match() {
    let names = json_fixture("names.json");
    let names = names.as_array().unwrap();
    assert!(names.len() > 90);
    for expected in names {
        let name = expected["name"].as_str().unwrap();
        let id = parse_sound_id(name);
        let actual = json!({
            "name": name,
            "sound_id": id,
            "play": id.map(|id| event_name("Play", id)),
            "alias": bank_alias(name),
            "language_base": FevFile::language_base(name),
            "hash": WwiseBank::hash(name),
        });
        assert_same(name, expected, &actual);
    }
}

#[test]
fn event_names_match() {
    let cases = json_fixture("event_names.json");
    for case in cases.as_array().unwrap() {
        let strings = |key: &str| case[key].as_array().unwrap().iter().map(|v| v.as_str().unwrap());
        let sounds: Vec<_> = strings("sounds").map(|name| parse_sound_id(name).unwrap()).collect();
        let others = (0..case["others"].as_u64().unwrap() as u32).map(|i| i.wrapping_mul(4294967));
        let unnamed: HashSet<u32> = strings("unnamed").map(WwiseBank::hash).chain(others).collect();
        let bank = case["bank"].as_str().unwrap();
        let found = match_event_names(&unnamed, &sounds, bank);
        assert_same(bank, &case["names"], &json!(found.names));
        assert_same(bank, &case["guessed"], &json!(found.guessed));
    }
}

#[test]
fn plugin_names_match() {
    for plugin in json_fixture("plugins.json").as_array().unwrap() {
        let id = plugin["id"].as_u64().unwrap() as u32;
        assert_eq!(WwiseBank::plugin_name(id), plugin["name"].as_str().unwrap());
    }
}
