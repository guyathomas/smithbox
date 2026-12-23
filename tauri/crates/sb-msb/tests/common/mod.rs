//! Checks that every game shares, against the fixtures of `parity/MsbFixtures.cs`. Not every test uses all of them.
#![allow(dead_code)]

use sb_fields::{Access, ObjectValue, Value};
use sb_io::SoulsFile;
use sb_msb::Msb;
use serde_json::Value as Json;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fmt::Debug;
use std::path::PathBuf;

/// Counts what each thread holds, to notice when a damaged count takes far more memory than the file has.
struct Counting;

thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
    static MOST: Cell<isize> = const { Cell::new(0) };
}

fn count(size: isize) {
    // Fails while the thread ends, which doesn't matter
    let _ = HELD.try_with(|held| {
        held.set(held.get() + size);
        let _ = MOST.try_with(|most| most.set(most.get().max(held.get())));
    });
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn most_memory(action: impl FnOnce()) -> isize {
    let before = HELD.get();
    MOST.set(before);
    action();
    MOST.get() - before
}

/// A map file that can be checked.
pub trait MapFile: SoulsFile + Msb + Default + Debug + PartialEq + Clone {}

impl<T: SoulsFile + Msb + Default + Debug + PartialEq + Clone> MapFile for T {}

pub fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    std::fs::read(path).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn json(name: &str) -> Json {
    serde_json::from_slice(&fixture(name)).unwrap()
}

/// Reads a map, compares it with what the C# reads, and writes it to the same bytes. Also takes every entry out and puts
/// it back in as JSON.
pub fn check<M: MapFile>(name: &str) -> M {
    check_except(name, &[])
}

/// `different` are properties that are deliberately other than in the C#.
pub fn check_except<M: MapFile>(name: &str, different: &[&str]) -> M {
    let bytes = fixture(&format!("{name}.msb"));
    let msb = M::from_bytes(&bytes).unwrap_or_else(|error| panic!("{name}: {error}"));
    let expected = json(&format!("{name}.json"));
    let types = &expected["types"];
    let params = expected["params"].as_array().unwrap();
    assert_eq!(msb.params().len(), params.len(), "{name}: number of params");
    for param in params {
        let label = param["name"].as_str().unwrap();
        let read = msb.param(label).unwrap_or_else(|| panic!("{name}: no param {label}"));
        if !param["version"].is_null() {
            assert_eq!(Json::from(read.version()), param["version"], "{name} {label}: version");
        }
        let lists = param["lists"].as_object().unwrap();
        let count: usize = lists.values().map(|list| list.as_array().unwrap().len()).sum();
        assert_eq!(read.len(), count, "{name} {label}: number of entries");
        for (list, entries) in lists {
            let of_kind = (0..read.len()).filter_map(|i| read.entry(i)).filter(|entry| entry.kind().list == list);
            let of_kind: Vec<_> = of_kind.collect();
            let entries = entries.as_array().unwrap();
            assert_eq!(of_kind.len(), entries.len(), "{name} {label}.{list}: number of entries");
            for (i, (entry, expected)) in of_kind.into_iter().zip(entries).enumerate() {
                let value = Value::Object(Box::new(sb_fields::snapshot(entry)));
                compare(&format!("{name} {label}.{list}[{i}]"), types, &value, expected, different);
            }
        }
    }
    assert_same(name, &msb.to_bytes().unwrap(), &bytes);
    assert_eq!(M::from_bytes_with(&bytes, true).unwrap(), msb, "{name}: ignoring asserts changes something");
    assert_eq!(msb.missing_references().unwrap(), []);

    let mut rebuilt = msb.clone();
    for (_, param) in rebuilt.params_mut() {
        for i in 0..param.len() {
            let entry = param.remove(i).unwrap();
            let json = serde_json::to_string(&entry).unwrap();
            let mut read = ObjectValue::from_json(&entry.ty, &serde_json::from_str(&json).unwrap()).unwrap();
            restore_hidden(&mut read, &entry);
            param.insert(i, &read).unwrap();
        }
    }
    assert!(rebuilt == msb, "{name}: JSON changes something");
    msb
}

/// Hidden fields aren't in JSON.
fn restore_hidden(read: &mut ObjectValue, entry: &ObjectValue) {
    for (index, field) in entry.ty.fields.iter().enumerate() {
        match (&mut read.fields[index], &entry.fields[index]) {
            (read, value) if field.access == Access::Hidden => {
                assert_eq!(*read, field.default);
                *read = value.clone();
            }
            (Value::Object(read), Value::Object(value)) => restore_hidden(read, value),
            _ => {}
        }
    }
}

/// Compares new entries of every kind with those of the C#. `different` are properties that are deliberately other.
pub fn check_new<M: MapFile>(name: &str, different: &[&str]) {
    let expected = json(&format!("{name}.json"));
    let mut left = expected["new"].as_object().unwrap().clone();
    for (label, param) in M::default().params() {
        for (i, kind) in param.kinds().iter().enumerate() {
            let entry = ObjectValue::new(param.describe_kind(i).unwrap());
            let list = format!("{label}.{}", kind.list);
            let values = left.shift_remove(&list).unwrap_or_else(|| panic!("{name}: the C# has no {list}"));
            compare(&list, &expected["types"], &entry.into(), &values, different);
        }
    }
    assert!(left.is_empty(), "{name}: {:?} are missing", left.keys());
}

fn assert_same(name: &str, written: &[u8], expected: &[u8]) {
    let position = written.iter().zip(expected).position(|(a, b)| a != b);
    assert!(position.is_none(), "{name}: first difference at {:#x}", position.unwrap_or_default());
    assert_eq!(written.len(), expected.len(), "{name}: length");
}

/// Compares a value, and the names and the order of the properties of an object.
fn compare(path: &str, types: &Json, value: &Value, expected: &Json, different: &[&str]) {
    if different.iter().any(|name| path.ends_with(name)) {
        return;
    }
    let numbers = |values: &[f32]| values.iter().map(|&value| Value::F32(value)).collect::<Vec<_>>();
    let same = match (value, expected) {
        (Value::Object(object), Json::Array(items)) => {
            let ty = types[items[0].as_u64().unwrap() as usize].as_array().unwrap();
            assert_eq!(Json::from(&*object.ty.name), ty[0], "{path}: type");
            let names: Vec<_> = object.ty.visible().map(|(_, field)| Json::from(&*field.name)).collect();
            assert_eq!(names, ty[1..], "{path}: properties");
            for ((index, field), expected) in object.ty.visible().zip(&items[1..]) {
                compare(&format!("{path}.{}", field.name), types, &object.fields[index], expected, different);
            }
            return;
        }
        (Value::Null, expected) => expected.is_null(),
        (Value::Bool(value), expected) => expected == value,
        (Value::String(value), expected) => expected == value.as_str(),
        (Value::F32(value), Json::Number(expected)) => expected.as_f64().unwrap() as f32 == *value,
        (Value::F64(value), Json::Number(expected)) => expected.as_f64().unwrap() == *value,
        (Value::F32(value), Json::String(expected)) => match expected.as_str() {
            "NaN" => value.is_nan(),
            "Infinity" => *value == f32::INFINITY,
            _ => *value == f32::NEG_INFINITY,
        },
        (Value::Vector2(v), expected) => return compare_all(path, types, &numbers(&[v.x, v.y]), expected),
        (Value::Vector3(v), expected) => return compare_all(path, types, &numbers(&[v.x, v.y, v.z]), expected),
        (Value::Vector4(v), expected) => return compare_all(path, types, &numbers(&[v.x, v.y, v.z, v.w]), expected),
        (Value::Color(c), expected) => return compare_all(path, types, &[c.r, c.g, c.b, c.a].map(Value::U8), expected),
        (value, expected) => match value.len() {
            Some(len) => {
                let items: Vec<_> = (0..len).filter_map(|i| value.item(i)).collect();
                return compare_all(path, types, &items, expected);
            }
            None => value.as_integer().map(|value| value.to_string()) == Some(expected.to_string()),
        },
    };
    assert!(same, "{path}: {value} instead of {expected}");
}

fn compare_all(path: &str, types: &Json, values: &[Value], expected: &Json) {
    let expected = expected.as_array().unwrap_or_else(|| panic!("{path}: {values:?} instead of {expected}"));
    assert_eq!(values.len(), expected.len(), "{path}: length");
    for (i, (value, expected)) in values.iter().zip(expected).enumerate() {
        compare(&format!("{path}[{i}]"), types, value, expected, &[]);
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % limit
    }
}

/// Reads damaged copies of a map: it may fail or not, but must not panic, hang or take far more memory than the file.
/// Whatever can be read is also written.
pub fn check_damaged<M: MapFile>(name: &str, times: usize) {
    let data = fixture(&format!("{name}.msb"));
    let mut random = Random(times as u64);
    let read = |damaged: &[u8], what: &str| {
        for ignore_asserts in [false, true] {
            let mut result = None;
            let memory = most_memory(|| result = M::from_bytes_with(damaged, ignore_asserts).ok());
            // An entry is larger in memory than in the file, mostly by its names and empty arrays
            let limit = 0x10000 + damaged.len() as isize * 40;
            assert!(memory < limit, "{name}, {what}: {memory} bytes for a file of {}", damaged.len());
            if let Some(msb) = result {
                let _ = msb.missing_references();
                let _ = msb.to_bytes();
            }
        }
    };
    for i in 0..times {
        let length = if i < 0x40 { i.min(data.len()) } else { random.below(data.len()) };
        read(&data[..length], &format!("cut to {length}"));
    }
    for i in 0..times {
        let mut damaged = data.clone();
        for _ in 0..1 + random.below(3) {
            let position = random.below(data.len());
            if random.below(2) == 0 {
                damaged[position] = random.below(0x100) as u8;
            } else {
                // Numbers that are likely to be counts, kinds and offsets
                let position = position & !3;
                let from = random.below(data.len()) & !3;
                let value = match random.below(4) {
                    0 => [0xFF; 4],
                    1 => (random.below(0x100) as u32).to_le_bytes(),
                    2 => (random.below(data.len()) as u32).to_le_bytes(),
                    _ => std::array::from_fn(|i| data.get(from + i).copied().unwrap_or_default()),
                };
                let end = damaged.len().min(position + 4);
                damaged[position..end].copy_from_slice(&value[..end - position]);
            }
        }
        read(&damaged, &format!("damage {i}"));
    }
}

/// The C# cuts an offset to its lower half, and so reads from elsewhere.
fn is_cut_in_csharp(error: &str) -> bool {
    let number = |word: &str| match word.strip_prefix("0x") {
        Some(hex) => u128::from_str_radix(hex, 16).ok(),
        None => word.parse().ok(),
    };
    error.split(|c: char| !c.is_ascii_alphanumeric()).filter_map(number).any(|number| number > i32::MAX as u128)
}

/// Makes the same changes as `MsbFixtures.WriteDamaged` and compares what comes of them. `excused` gets the error and the
/// damaged file where only the Rust fails, and says whether it should.
pub fn check_damaged_like_csharp<M: MapFile>(folder: &str, excused: impl Fn(&str, &[u8]) -> bool) {
    check_damaged_except::<M>(folder, excused, |_, _, _| false);
}

/// `lose` takes out of a map what is deliberately kept and C# loses.
pub fn check_damaged_with<M: MapFile>(folder: &str, lose: impl Fn(&mut M), excused: impl Fn(&str, &[u8]) -> bool) {
    check_damaged_except::<M>(folder, excused, |msb, _, _| {
        lose(msb);
        false
    });
}

/// The same for a game where the Rust deliberately does something else. `different` gets each map that could be read and
/// what the C# made of it, and whether asserts are ignored. It can change the map to what the C# has then, or say that they don't have to be the same.
pub fn check_damaged_except<M: MapFile>(
    folder: &str,
    excused: impl Fn(&str, &[u8]) -> bool,
    different: impl Fn(&mut M, &str, bool) -> bool,
) {
    let list = String::from_utf8(fixture(&format!("{folder}/damaged.txt"))).unwrap();
    let (mut name, mut data) = ("", Vec::new());
    let (mut count, mut written) = (0, 0);
    let mut wrong = Vec::new();
    for line in list.lines() {
        if let Some(next) = line.strip_prefix('>') {
            name = next;
            data = fixture(&format!("{name}.msb"));
            continue;
        }
        let words: Vec<_> = line.split(' ').collect();
        let position = usize::from_str_radix(words[0], 16).unwrap();
        let mut damaged = data.clone();
        if words[1] == "cut" {
            damaged.truncate(position);
        } else {
            for (i, digits) in words[1].as_bytes().chunks(2).enumerate() {
                damaged[position + i] = u8::from_str_radix(std::str::from_utf8(digits).unwrap(), 16).unwrap();
            }
        }
        let mut deliberate = false;
        let result = M::from_bytes_with(&damaged, words.len() == 4).and_then(|mut msb| {
            deliberate = different(&mut msb, words[2], words.len() == 4);
            msb.to_bytes()
        });
        count += 1;
        let same = match &result {
            Ok(bytes) => {
                written += 1;
                let hash = bytes.iter().fold(2166136261u32, |hash, &b| (hash ^ u32::from(b)).wrapping_mul(16777619));
                format!("{hash:08X}") == words[2]
            }
            Err(error) => {
                words[2].starts_with("un")
                    || is_cut_in_csharp(&error.to_string())
                    || excused(&error.to_string(), &damaged)
            }
        };
        if !same && !deliberate {
            wrong.push(format!("{name} {line}: {:?}", result.map(|bytes| bytes.len())));
        }
    }
    assert!(wrong.is_empty(), "{} of {count} differ:\n{}", wrong.len(), wrong.join("\n"));
    assert!(written * 4 > count, "only {written} of {count} could be read");
}
