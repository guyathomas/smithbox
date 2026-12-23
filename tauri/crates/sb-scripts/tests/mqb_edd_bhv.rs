//! Compares cutscenes, ESD descriptions and behavior state machines with fixtures of the C# library (tauri/parity), and
//! reads damaged ones.

use sb_io::{Error, Reader, Result, SoulsFile};
use sb_scripts::bhv::{BhvKind, State, StructD, Transition};
use sb_scripts::edd::CommandDesc;
use sb_scripts::mqb::{
    Cut, DataType, Event, MqbVersion, Parameter, ParameterValue, Point, PointValue, Resource, Sequence, Timeline,
    Transform,
};
use sb_scripts::{Bhv, Edd, Mqb};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::HashSet;
use std::fmt::Debug;
use std::path::PathBuf;

const MEMORY_BASE: usize = 1 << 20;
const MEMORY_FACTOR: usize = 64;

/// Counts the memory each thread has in use, and the most it had.
struct Counting;

thread_local! {
    static IN_USE: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
}

fn track(change: isize) {
    let in_use = IN_USE.get() + change;
    IN_USE.set(in_use);
    PEAK.set(PEAK.get().max(in_use));
}

// SAFETY: only passes on to the system allocator, and the counters don't allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        track(layout.size() as isize);
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        track(-(layout.size() as isize));
        System.dealloc(pointer, layout);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn path(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", name].iter().collect()
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The files C# made for a format, without the extension.
fn cases(folder: &str) -> Vec<String> {
    let files = std::fs::read_dir(path(folder)).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<String> =
        files.filter_map(|f| f.strip_suffix(".bin").map(|name| format!("{folder}/{name}"))).collect();
    names.sort();
    names
}

fn read<T: SoulsFile>(data: &[u8], lenient: bool) -> Result<T> {
    let mut br = Reader::new(false, data);
    br.ignore_asserts = lenient;
    T::read_from(&mut br)
}

/// Where the values differ. Floats are compared as f32, whose digits the two sides write differently.
fn differences(place: &str, expected: &Value, actual: &Value, found: &mut Vec<String>) {
    match (expected, actual) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, a) in a {
                differences(&format!("{place}.{key}"), a, b.get(key).unwrap_or(&Value::Null), found);
            }
            found.extend(b.keys().filter(|&k| !a.contains_key(k)).map(|k| format!("{place}.{k} isn't in the fixture")));
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (i, (a, b)) in a.iter().zip(b).enumerate() {
                differences(&format!("{place}[{i}]"), a, b, found);
            }
        }
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            if a.as_f64().unwrap() as f32 != b.as_f64().unwrap() as f32 {
                found.push(format!("{place}: {a} in C#, {b} here"));
            }
        }
        _ if expected == actual => {}
        _ => found.push(format!("{place}: {expected} in C#, {actual} here")),
    }
}

/// Compares every file of a format with what C# reads, and returns them.
fn check_values<T>(folder: &str, expected_count: usize) -> Vec<(String, T)>
where
    T: SoulsFile + Serialize + DeserializeOwned + PartialEq + Debug,
{
    let names = cases(folder);
    assert_eq!(names.len(), expected_count);
    let check = |name: String| {
        let file = read::<T>(&fixture(&format!("{name}.bin")), false).unwrap_or_else(|e| panic!("{name}: {e}"));
        let json = fixture(&format!("{name}.json"));
        let mut found = Vec::new();
        differences("", &serde_json::from_slice(&json).unwrap(), &serde_json::to_value(&file).unwrap(), &mut found);
        assert!(found.is_empty(), "{name}: {} differences:\n{}", found.len(), found[..found.len().min(20)].join("\n"));
        assert!(serde_json::from_slice::<T>(&json).unwrap() == file, "{name}: the values differ");
        (name, file)
    };
    names.into_iter().map(check).collect()
}

fn assert_bytes(name: &str, expected: &[u8], actual: &[u8]) {
    if expected != actual {
        let at = expected.iter().zip(actual).position(|(a, b)| a != b).unwrap_or(expected.len().min(actual.len()));
        panic!("{name}: {} bytes in C#, {} here, first difference at 0x{at:X}", expected.len(), actual.len());
    }
}

/// The same, and compares what is written with what C# writes.
fn check_files<T>(folder: &str, expected_count: usize) -> Vec<T>
where
    T: SoulsFile + Serialize + DeserializeOwned + PartialEq + Debug,
{
    let check = |(name, file): (String, T)| {
        // Not always what was read
        let written = path(&format!("{name}.written"));
        let expected = std::fs::read(written).unwrap_or_else(|_| fixture(&format!("{name}.bin")));
        assert_bytes(&name, &expected, &file.to_bytes().unwrap());
        assert!(T::is(&expected), "{name}");
        file
    };
    check_values(folder, expected_count).into_iter().map(check).collect()
}

/// Makes the same change as the C# generator.
fn check_edit<T: SoulsFile>(folder: &str, name: &str, edit: impl FnOnce(&mut T)) {
    let mut file: T = read(&fixture(&format!("{folder}/{name}.bin")), false).unwrap();
    edit(&mut file);
    assert_bytes(name, &fixture(&format!("{folder}/edited.{name}")), &file.to_bytes().unwrap());
}

/// C# cuts 64-bit offsets and counts to their lower half, and so reads files that point to nowhere.
fn is_beyond_32_bits(error: &str) -> bool {
    error.split([' ', ')']).any(|word| {
        let number = match word.strip_prefix("0x") {
            Some(hex) => i128::from_str_radix(hex, 16),
            None => word.parse(),
        };
        number.is_ok_and(|n| n.unsigned_abs() > i32::MAX as u128)
    })
}

/// Makes the same changes as the C# generator, and compares what comes of them.
fn check_damaged<T: SoulsFile>(folder: &str, expected_readable: usize, result: impl Fn(&T) -> Result<Vec<u8>>) {
    let list = String::from_utf8(fixture(&format!("{folder}/damaged.txt"))).unwrap();
    let (mut name, mut data) = ("", Vec::new());
    let mut wrong = Vec::new();
    let mut readable = 0;
    for line in list.lines() {
        if let Some(next) = line.strip_prefix('>') {
            name = next;
            data = fixture(&format!("{folder}/{name}.bin"));
            continue;
        }
        let words: Vec<&str> = line.split(' ').collect();
        let position = usize::from_str_radix(words[0], 16).unwrap();
        let mut damaged = data.clone();
        match words[1] {
            "cut" => damaged.truncate(position),
            value => damaged[position] = u8::from_str_radix(value, 16).unwrap(),
        }
        let (actual, error) = match read(&damaged, words.len() == 4).and_then(|file| result(&file)) {
            Ok(written) => {
                let hash = written.iter().fold(2166136261u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(16777619));
                (format!("{hash:08X}"), String::new())
            }
            Err(e) => ("error".to_owned(), e.to_string()),
        };
        readable += usize::from(words[2] != "error");
        if words[2] != actual && !(actual == "error" && is_beyond_32_bits(&error)) {
            wrong.push(format!("{name} {line}: {actual} {error}"));
        }
    }
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong.join("\n"));
    assert!(readable > expected_readable, "only {readable} files could be read");
}

/// Changes the files all over, much more than C# compared. Nothing may panic or take up a lot of memory.
fn check_fails_cleanly<T: SoulsFile>(folder: &str) {
    // Xorshift, so every run makes the same changes
    let mut state = 0x9E3779B97F4A7C15u64;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 16) as usize % below
    };
    for name in cases(folder) {
        let data = fixture(&format!("{name}.bin"));
        for i in 0..300 {
            let mut damaged = data.clone();
            for _ in 0..=random(4) {
                let length = damaged.len();
                // Most counts and offsets are at the start
                let near_start = random(2) == 0;
                let start = random(if near_start { length.min(0x180) } else { length }) / 4 * 4;
                let end = (start + 4).min(length);
                match random(4) {
                    0 => damaged[start] ^= 1 << random(8),
                    1 => damaged[start] = random(256) as u8,
                    2 => {
                        let value = [0, 1, 0x7FFFFFFF, -1, i32::MIN, 0x00FFFFFF, 0x10000][random(7)];
                        let bytes = if random(2) == 0 { value.to_le_bytes() } else { value.to_be_bytes() };
                        damaged[start..end].copy_from_slice(&bytes[..end - start]);
                    }
                    // Another value of the file, such as an offset of something else
                    _ => {
                        let from = random(length) / 4 * 4;
                        damaged.copy_within(from..(from + end - start).min(length), start);
                    }
                }
            }
            if i % 8 == 0 {
                damaged.truncate(random(data.len()));
            }

            let before = IN_USE.get();
            PEAK.set(before);
            let _ = read::<T>(&damaged, i % 5 == 0).and_then(|file| file.to_bytes());
            let used = (PEAK.get() - before) as usize;
            assert!(used <= MEMORY_BASE + MEMORY_FACTOR * data.len(), "{name} change {i} takes {used} bytes");
        }
    }
}

// ----------------------------------------------------------------------------------------------------------------- MQB

fn parameters(mqb: &Mqb) -> impl Iterator<Item = &Parameter> {
    let timelines = || mqb.cuts.iter().flat_map(|cut| &cut.timelines);
    let events = timelines().flat_map(|timeline| timeline.events.iter().flat_map(|event| &event.parameters));
    let resources = mqb.resources.iter().flat_map(|resource| &resource.parameters);
    resources.chain(events).chain(timelines().flat_map(|timeline| &timeline.parameters))
}

#[test]
fn mqb_matches() {
    let files = check_files::<Mqb>("mqb", 25);

    // Nothing was missed by chance
    let mut values = HashSet::new();
    let mut points = HashSet::new();
    for parameter in files.iter().flat_map(parameters) {
        values.insert((std::mem::discriminant(&parameter.value), parameter.sequences.is_empty()));
        for sequence in &parameter.sequences {
            points.insert((sequence.value_type, sequence.point_type, sequence.points.is_empty()));
        }
    }
    assert_eq!((values.len(), points.len()), (14 * 2, 3 * 3 * 2));
}

#[test]
fn edited_mqb_matches() {
    check_edit("mqb", "DarkSouls3_le", |mqb: &mut Mqb| {
        mqb.unused_timeline_slots = 1;
        mqb.resources[0].path = None;
        mqb.resources[1].path = Some("N:\\added".into());
        mqb.cuts.remove(0);
        mqb.cuts[0].timelines[0].events.reverse();
        mqb.cuts[0].timelines[0].parameters.insert(0, Parameter { name: "New".into(), ..Parameter::default() });
    });
}

#[test]
fn unusual_mqb_values_match() {
    check_edit("mqb", "DarkSouls2Scholar_be", |mqb: &mut Mqb| {
        mqb.name = "長".repeat(40);
        mqb.resources[0].name = "cut\0off".into();
        let point = Point { unk10: 1.0, unk14: 2.0, ..Point::default() };
        let parameter = Parameter {
            name: "p".into(),
            member_count: -1,
            value: ParameterValue::String("nul\0inside".into()),
            sequences: vec![Sequence { point_type: 3, value_index: -8, points: vec![point], ..Sequence::default() }],
        };
        mqb.resources[1].parameters.insert(0, parameter);
        mqb.cuts[1].timelines[0].events[0].unk20 = 5;
    });
}

#[test]
fn mqb_headers_and_lengths_are_checked() {
    let text = ParameterValue::String("text".into());
    let data = mqb_with(Parameter { name: "name".into(), value: text, ..Parameter::default() }).to_bytes().unwrap();
    let name: Vec<u8> = "name".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let length = data.windows(8).position(|w| w == name).unwrap() + 0x48;
    assert_eq!(get(&data, length), 0x10);
    // The long format of another version, a header size, and strings of no or an odd length. None of these are asserts
    for (position, value) in [(4, 0xFF0000), (0xC, 0x28), (length, 0), (length, 0xE)] {
        let mut damaged = data.clone();
        put(&mut damaged, position, &[value]);
        assert!(read::<Mqb>(&damaged, true).is_err(), "{position:X} {value:X}");
    }
}

#[test]
fn damaged_mqb_matches() {
    check_damaged("mqb", 700, |mqb: &Mqb| mqb.to_bytes());
    check_fails_cleanly::<Mqb>("mqb");
}

/// A file with one of everything, and the parameter.
fn mqb_with(parameter: Parameter) -> Mqb {
    let event = Event { transforms: vec![Transform::default()], ..Event::default() };
    let timeline = Timeline { events: vec![event], parameters: vec![parameter], parent_index: -1 };
    Mqb {
        resources: vec![Resource::default()],
        cuts: vec![Cut { timelines: vec![timeline], ..Cut::default() }],
        ..Mqb::new(MqbVersion::DarkSouls3)
    }
}

#[test]
fn mqb_values_that_do_not_fit_fail() {
    let write = |parameter| mqb_with(parameter).to_bytes();
    assert!(write(Parameter::default()).is_ok());

    let parameter = |member_count, value| Parameter { member_count, value, ..Parameter::default() };
    let vector = ParameterValue::Vector2(Default::default());
    assert!(write(parameter(2, vector.clone())).is_ok());
    assert!(write(parameter(3, vector)).is_err());
    assert!(write(parameter(1, ParameterValue::Custom(vec![0; 3]))).is_err());

    let sequence = |value_type, value| Parameter {
        sequences: vec![Sequence {
            value_type,
            points: vec![Point { value, ..Point::default() }],
            ..Sequence::default()
        }],
        ..Parameter::default()
    };
    assert!(write(sequence(DataType::Float, PointValue::Float(1.0))).is_ok());
    assert!(write(sequence(DataType::Float, PointValue::Byte(1))).is_err());
    assert!(write(sequence(DataType::Int, PointValue::UInt(1))).is_err());
    assert!(Mqb { unused_timeline_slots: usize::MAX, ..Mqb::new(MqbVersion::DarkSouls3) }.to_bytes().is_err());
}

/// Reads a file whose lists were made to overlap, which would take up many times its size.
fn check_overlapping<T: SoulsFile>(data: &[u8]) {
    let before = IN_USE.get();
    PEAK.set(before);
    assert!(read::<T>(data, false).is_err_and(|e| e.to_string().contains("overlap")));
    let used = (PEAK.get() - before) as usize;
    assert!(used <= MEMORY_BASE + MEMORY_FACTOR * data.len(), "{used} bytes");
}

fn put(data: &mut [u8], position: usize, values: &[u32]) {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    data[position..position + bytes.len()].copy_from_slice(&bytes);
}

fn get(data: &[u8], position: usize) -> u32 {
    u32::from_le_bytes(data[position..position + 4].try_into().unwrap())
}

#[test]
fn overlapping_mqb_lists_fail() {
    let sequence = |points| Sequence { points: vec![Point::default(); points], ..Sequence::default() };
    let mut sequences = vec![sequence(0); 99];
    sequences.push(sequence(500));
    let mut parameters = vec![Parameter::default(); 99];
    parameters.push(Parameter { sequences, ..Parameter::default() });
    let mqb =
        Mqb { resources: vec![Resource { parameters, ..Resource::default() }], ..Mqb::new(MqbVersion::DarkSouls3) };
    let mut data = mqb.to_bytes().unwrap();
    assert!(read::<Mqb>(&data, false).unwrap() == mqb);

    // Every parameter gets the sequences of the last, and every sequence the points of the last
    let sequence_info = |i: usize| 0xD4 + i * 0x60 + 0x50;
    let sequences = get(&data, sequence_info(99));
    for i in 0..99 {
        put(&mut data, sequence_info(i), &[sequences, 100]);
    }
    let sequences = sequences as usize;
    let points = get(&data, sequences + 99 * 0x1C + 0x14);
    for i in 0..99 {
        put(&mut data, sequences + i * 0x1C + 4, &[500]);
        put(&mut data, sequences + i * 0x1C + 0x14, &[points]);
    }
    check_overlapping::<Mqb>(&data);
}

// ----------------------------------------------------------------------------------------------------------------- EDD

/// Everything in the file, as the C# generator puts it together too.
fn edd_text(edd: &Edd) -> String {
    let join = |commands: &[CommandDesc]| commands.iter().map(|c| format!("{},", c.name)).collect::<String>();
    let [b0, b1, b2, b3] = edd.unk_b0;
    let long_format = if edd.long_format { "True" } else { "False" };
    let mut text = format!("{long_format} {} {} {b0} {b1} {b2} {b3}\n", edd.version, edd.unk80);
    for f in &edd.function_specs {
        text += &format!("{} {} {} {}\n", f.id, f.name, f.unk06, f.unk07);
    }
    for c in &edd.command_specs {
        text += &format!("{} {} {}\n", c.id, c.name, c.unk0e);
    }
    for m in &edd.machines {
        let params: Vec<&str> = m.param_names.iter().map(|p| p.as_deref().unwrap_or("-")).collect();
        text += &format!("{} {} {} {}\n", m.id, m.name, m.unk06, params.join(","));
        for s in &m.states {
            let pass: String = s.pass_commands.iter().map(|p| join(&p.pass_commands) + ";").collect();
            let (entry, exit, r#while) = (join(&s.entry_commands), join(&s.exit_commands), join(&s.while_commands));
            text += &format!("{} {} {entry}/{exit}/{while}/{pass} {}\n", s.id, s.name, s.condition_count);
        }
    }
    text
}

#[test]
fn edd_matches() {
    let files = check_values::<Edd>("edd", 9);
    assert!(files.iter().all(|(_, edd)| edd.to_bytes().is_err()));
    assert!(files.iter().any(|(_, edd)| edd.machines.iter().any(|m| m.states.iter().any(|s| s.condition_count == 2))));
}

#[test]
fn edd_versions_and_unused_descriptions_are_checked() {
    let data = fixture("edd/v2_short.bin");
    let edd = read::<Edd>(&data, false).unwrap();
    // As in C#, later versions are read like the second without asserts
    let mut later = data.clone();
    put(&mut later, 8, &[3, 3]);
    assert!(read::<Edd>(&later, false).is_err());
    assert!(read::<Edd>(&later, true).unwrap() == Edd { version: 3, ..edd });

    // The first state's numbers of pass commands and conditions
    let is_count = |i: &usize| (4..=16).step_by(4).map(|n| get(&data, i + n)).eq([get(&data, i + 4), 2, u32::MAX, 0]);
    let conditions = (0..data.len() - 20).step_by(4).filter(|i| get(&data, *i) == 2).find(is_count).unwrap();
    for position in [conditions, conditions + 8] {
        let mut unused = data.clone();
        put(&mut unused, position, &[1]);
        assert!(read::<Edd>(&unused, false).is_err_and(|e| e.to_string().contains("nothing uses")));
    }
}

#[test]
fn damaged_edd_matches() {
    check_damaged("edd", 200, |edd: &Edd| Ok(edd_text(edd).into_bytes()));
    check_fails_cleanly::<Edd>("edd");
}

// ----------------------------------------------------------------------------------------------------------------- BHV

#[test]
fn bhv_matches() {
    let files = check_files::<Bhv>("bhv", 16);
    let kinds: HashSet<BhvKind> = files.iter().map(Bhv::kind).collect();
    assert_eq!(kinds.len(), 4);
}

#[test]
fn default_bhv_matches() {
    assert_bytes("default", &fixture("bhv/default.bin"), &Bhv::default().to_bytes().unwrap());
}

#[test]
fn edited_bhv_matches() {
    check_edit("bhv", "12_base", |bhv: &mut Bhv| {
        bhv.states.remove(1);
        bhv.states[0].transitions.insert(0, Transition { target_state_index: 2, ..Transition::default() });
        bhv.states[1].data.clear();
        bhv.states.push(State::default());
        bhv.strings.as_mut().unwrap().push("追加".into());
        bhv.struct_ds.remove(0);
    });
}

#[test]
fn bhv_of_a_version_in_between_matches() {
    check_edit("bhv", "6_base", |bhv: &mut Bhv| {
        bhv.version = 7;
        bhv.animations = vec![vec![0; bhv.animation_size()]];
        bhv.struct_c_size = -1;
        bhv.struct_cs.clear();
        bhv.strings = None;
    });
}

#[test]
fn bhv_with_struct_ds_but_no_preamble_matches() {
    check_edit("bhv", "5_empty", |bhv: &mut Bhv| bhv.struct_ds.push(StructD { unk10: 1, ..StructD::default() }));
}

#[test]
fn bhv_is_told_by_its_header() {
    let data = Bhv::default().to_bytes().unwrap();
    assert!(Bhv::is(&data));
    // The version, the value after it and the length
    for position in [0, 2, 4] {
        let mut other = data.clone();
        other[position] ^= 0x80;
        assert!(!Bhv::is(&other));
    }
    assert!(!Bhv::is(&data[..0x3F]));
}

#[test]
fn damaged_bhv_matches() {
    check_damaged("bhv", 700, |bhv: &Bhv| bhv.to_bytes());
    check_fails_cleanly::<Bhv>("bhv");
}

#[test]
fn overlapping_bhv_lists_fail() {
    const STATES: usize = 0x80;
    // Every state gets the transitions of the last, and every transition the conditions of the last
    let transition = |conditions| Transition {
        conditions: vec![Default::default(); conditions],
        params: Vec::new(),
        ..Transition::default()
    };
    let mut bhv = Bhv { states: vec![State::default(); 100], ..Bhv::default() };
    bhv.states[99].transitions = vec![transition(0); 100];
    bhv.states[99].transitions[99] = transition(1000);
    let mut data = bhv.to_bytes().unwrap();
    assert!(read::<Bhv>(&data, false).unwrap() == bhv);
    let transitions = get(&data, STATES + 99 * 0xA0 + 8);
    for i in 0..99 {
        put(&mut data, STATES + i * 0xA0 + 8, &[transitions, 100]);
    }
    let transitions = transitions as usize + 0x20;
    let conditions = get(&data, transitions + 99 * 0x20 + 4);
    for i in 0..99 {
        put(&mut data, transitions + i * 0x20 + 4, &[conditions, 1000]);
    }
    check_overlapping::<Bhv>(&data);

    // Every struct D gets the struct DAs of the last
    let mut struct_ds = vec![StructD::default(); 1000];
    struct_ds[999].struct_das = vec![vec![0; 0x30]; 1000];
    let mut data = Bhv { struct_ds, ..Bhv::default() }.to_bytes().unwrap();
    let struct_das = get(&data, STATES + 999 * 0x20);
    for i in 0..999 {
        put(&mut data, STATES + i * 0x20, &[struct_das, 1000]);
    }
    check_overlapping::<Bhv>(&data);

    // Every string is the last
    let mut strings = vec![String::new(); 10000];
    strings[9999] = "a".repeat(20000);
    let mut data = Bhv { strings: Some(strings), ..Bhv::default() }.to_bytes().unwrap();
    let offsets = STATES + 2;
    let last: [u8; 2] = data[offsets + 9999 * 2..][..2].try_into().unwrap();
    data[offsets..][..10000 * 2].as_chunks_mut().0.fill(last);
    check_overlapping::<Bhv>(&data);
}

#[test]
fn bhv_records_must_have_their_size() {
    let of = |edit: &dyn Fn(&mut Bhv)| {
        let mut bhv = Bhv::default();
        edit(&mut bhv);
        bhv.to_bytes()
    };
    assert!(of(&|bhv| bhv.states.push(State::default())).is_ok());
    assert!(matches!(of(&|bhv| bhv.states.push(State::new(0x80))), Err(Error::InvalidOperation(_))));
    assert!(of(&|bhv| bhv.animations.push(vec![0; 0x50])).is_err());
    assert!(of(&|bhv| bhv.struct_cs.push(vec![0; 1])).is_err());
    assert!(of(&|bhv| bhv.struct_cs = vec![Vec::new(); 0x8000]).is_err());
    assert!(of(&|bhv| bhv.strings = Some(vec!["a".repeat(0x7FFF); 2])).is_err());
}
