//! Compares with fixtures written by the C# library (tauri/parity).

use sb_io::SoulsFile;
use sb_scripts::emevd::{Emevd, Game, Instruction, Parameter};
use sb_scripts::esd::{CommandCall, Condition, Esd, State};
use sb_scripts::gparam::{FieldValue, FieldValues, Gparam};
use sb_scripts::tae::{AnimMiniHeader, ParamValue, ParameterTemplate, Tae, TaeFormat, Template};
use sb_scripts::{Emeld, Fmg, LuaGnl, LuaInfo};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Debug;
use std::path::{Path, PathBuf};

fn path(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", name].iter().collect()
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The names of the files C# wrote for a format, without the extension.
fn cases(folder: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(path(folder))
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter_map(|f| f.strip_suffix(".bin").map(|name| format!("{folder}/{name}")))
        .collect();
    names.sort();
    names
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

fn assert_bytes(name: &str, expected: &[u8], actual: &[u8]) {
    if expected != actual {
        let at = expected.iter().zip(actual).position(|(a, b)| a != b).unwrap_or(expected.len().min(actual.len()));
        panic!("{name}: {} bytes in C#, {} here, first difference at 0x{at:X}", expected.len(), actual.len());
    }
}

/// Reads every file of a format, compares it with what C# reads, and writes it back.
fn check<T: SoulsFile + Serialize + DeserializeOwned + PartialEq + Debug>(folder: &str, expected_count: usize) {
    let names = cases(folder);
    for name in &names {
        let bytes = fixture(&format!("{name}.bin"));
        let read = T::from_bytes(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));

        let json = fixture(&format!("{name}.json"));
        let mut found = Vec::new();
        differences("", &serde_json::from_slice(&json).unwrap(), &serde_json::to_value(&read).unwrap(), &mut found);
        assert!(found.is_empty(), "{name}: {} differences:\n{}", found.len(), found[..found.len().min(20)].join("\n"));
        assert!(serde_json::from_slice::<T>(&json).unwrap() == read, "{name}: the values differ");

        // Some files C# itself writes differently than it read them
        let written =
            if path(&format!("{name}.written")).exists() { fixture(&format!("{name}.written")) } else { bytes };
        assert_bytes(name, &written, &read.to_bytes().unwrap());
    }
    assert_eq!(names.len(), expected_count);
}

/// Makes the same change as the C# generator.
fn check_edit<T: SoulsFile>(name: &str, source: &str, edit: impl FnOnce(&mut T)) {
    let mut file = T::from_bytes(&fixture(&format!("{source}.bin"))).unwrap();
    edit(&mut file);
    assert_bytes(name, &fixture(&format!("edited/{name}.bin")), &file.to_bytes().unwrap());
}

#[test]
fn fmg() {
    check::<Fmg>("fmg", 18);
    check_edit("fmg", "fmg/DarkSouls3_le_utf16", |fmg: &mut Fmg| {
        fmg.set_text(1000, Some("changed".to_owned()));
        fmg.set_text(999, Some("added".to_owned()));
        fmg.set_text(7001, None);
    });
}

#[test]
fn emevd() {
    check::<Emevd>("emevd", 16);
    check_edit("emevd", "emevd/DarkSouls3", |emevd: &mut Emevd| {
        emevd.events.remove(3);
        let instruction = Instruction { layer: Some(77), ..Instruction::new(2003, 66, vec![1, 0, 0, 0]) };
        emevd.events[0].instructions.insert(0, instruction);
        emevd.events[0].parameters.clear();
        emevd.events[1].parameters.push(Parameter {
            instruction_index: 1,
            target_start_byte: 2,
            source_start_byte: 3,
            byte_count: 4,
            unk_id: 0,
        });
    });
}

#[test]
fn event_names() {
    let mut emevd = Emevd::from_bytes(&fixture("emevd/Sekiro.bin")).unwrap();
    let ids: Vec<i64> = emevd.events.iter().map(|e| e.id).collect();
    let names = |texts: &[&str]| {
        let event = |(i, name): (usize, &&str)| sb_scripts::emeld::Event { id: ids[i % 3], name: name.to_string() };
        Emeld { events: texts.iter().enumerate().map(event).collect(), ..Emeld::new(Game::Sekiro) }
    };
    emevd.import_emeld(&names(&["a", "b", "c", "last"]), false);
    emevd.import_emeld(&names(&["not used"]), false);
    let exported = emevd.export_emeld().to_bytes().unwrap();
    assert_bytes("emeld_exported", &fixture("edited/emeld_exported.bin"), &exported);
    emevd.import_emeld(&names(&["used"]), true);
    let exported = emevd.export_emeld().to_bytes().unwrap();
    assert_bytes("emeld_overwritten", &fixture("edited/emeld_overwritten.bin"), &exported);
}

#[test]
fn emevd_args() {
    #[derive(Deserialize)]
    struct Case {
        big_endian: bool,
        bytes: Vec<u8>,
        types: Vec<String>,
        values: Value,
    }
    let cases: Vec<Case> = serde_json::from_slice(&fixture("emevd_args.json")).unwrap();
    assert_eq!(cases.len(), 60);
    for case in cases {
        let types: Vec<_> = case.types.iter().map(|t| sb_scripts::emevd::ArgType::from_name(t).unwrap()).collect();
        let values = Instruction::new(0, 0, case.bytes.clone()).unpack_args(&types, case.big_endian).unwrap();
        assert_eq!(case.bytes, sb_scripts::emevd::pack_args(&values, case.big_endian).unwrap());

        let mut found = Vec::new();
        differences("", &case.values, &serde_json::to_value(&values).unwrap(), &mut found);
        assert!(found.is_empty(), "{found:#?}");
    }
}

#[test]
fn emeld() {
    check::<Emeld>("emeld", 16);
}

#[test]
fn luainfo() {
    check::<LuaInfo>("luainfo", 12);
}

#[test]
fn luagnl() {
    check::<LuaGnl>("luagnl", 12);
}

#[test]
fn gparam() {
    check::<Gparam>("gparam", 11);
    check_edit("gparam", "gparam/V6", |gparam: &mut Gparam| {
        let field = gparam.params.iter_mut().flat_map(|p| &mut p.fields).find_map(|f| match f.values {
            FieldValues::Float(_) => Some(f),
            _ => None,
        });
        let field = field.unwrap();
        if let FieldValues::Float(values) = &mut field.values {
            values.push(FieldValue { id: 9, time_of_day: 12.0, value: 0.5 });
        }
        field.sync_capacity();
        gparam.params[0].comments.push("comment".to_owned());
        gparam.params.pop();
        gparam.unk_param_extras[0].ids.clear();
    });
    check_edit("gparam_v2", "gparam/V2", |gparam: &mut Gparam| gparam.unk_param_extras[4].ids.push(5));
}

#[test]
fn esd() {
    check::<Esd>("esd", 30);
    check_edit("esd", "esd/long_3_1", |esd: &mut Esd| {
        let group_id = *esd.state_groups.keys().next().unwrap();
        let first_state = *esd.state_groups[&group_id].keys().next().unwrap();
        let shared = esd.state_groups[&group_id].values().find_map(|s| s.conditions.first().copied()).unwrap();
        let own = esd.add_condition(Condition::new(first_state, vec![0x41, 0xA1]));
        esd.state_groups[&group_id].insert(
            -7,
            State {
                entry_commands: vec![CommandCall::new(6, 42, vec![vec![1, 0xA1], vec![2, 0xA1]])],
                conditions: vec![own, shared],
                ..State::default()
            },
        );
        let sub = esd.add_condition(Condition::new(-7, vec![0x40, 0xA1]));
        let shared = esd.condition_mut(shared).unwrap();
        shared.pass_commands.clear();
        shared.subconditions.push(sub);
        esd.name = None;
        esd.end_alignment = 16;
    });
}

#[test]
fn tae() {
    check::<Tae>("tae", 62);
}

#[test]
fn edited_tae() {
    for kind in ["des_be", "des_le", "ds1_be", "ds1_le", "desr", "sotfs", "ds3", "sdt"] {
        check_edit(&format!("tae_{kind}"), &format!("tae/{kind}_odd"), |tae: &mut Tae| {
            tae.animations.remove(1);
            for animation in &mut tae.animations {
                if let AnimMiniHeader::Standard(header) = &mut animation.mini_header {
                    header.imports_hkx = !header.imports_hkx;
                }
                if animation.events.len() > 2 {
                    animation.events.remove(1);
                    animation.events[0].start_time = 1.25;
                    animation.events.reverse();
                }
            }
            tae.animations[0].id = 12345;
            tae.animations[0].anim_file_name = "renamed.hkx".to_owned();
            tae.sib_name = Some("new.sib".to_owned());
        });
    }
    // Without the animation the others share the body of, one of them has to hold it
    check_edit("tae_shared_bodies", "tae/sdt_shared_bodies", |tae: &mut Tae| {
        tae.animations.remove(0);
    });
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn from_hex(text: &str) -> Vec<u8> {
    text.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect()
}

/// A parameter in the fixtures' notation: type|key|=assert|=default|enum key|entry count:FNV-1a of the entries.
fn describe(key: &str, p: &ParameterTemplate) -> String {
    let value = |v: &Option<ParamValue>| v.as_ref().map(|v| format!("={}", p.format_value(v))).unwrap_or_default();
    let entries = p.enum_entries.as_ref().map(|entries| {
        let text: String = entries.iter().map(|(name, value)| format!("{name}={value}\n")).collect();
        let hash = text.bytes().fold(14695981039346656037u64, |h, b| (h ^ u64::from(b)).wrapping_mul(1099511628211));
        format!("{}:{hash:016X}", entries.len())
    });
    format!(
        "{}|{key}|{}|{}|{}|{}",
        serde_json::to_value(p.param_type).unwrap().as_str().unwrap(),
        value(&p.value_to_assert),
        value(&p.default_value),
        p.enum_key.as_deref().unwrap_or_default(),
        entries.unwrap_or_default()
    )
}

#[derive(Deserialize)]
struct ExpectedBank {
    id: i64,
    name: Option<String>,
    events: Vec<ExpectedEvent>,
}

#[derive(Deserialize)]
struct ExpectedEvent {
    id: i32,
    name: String,
    parameters: Vec<String>,
    default_bytes: String,
    bytes: String,
    values: Vec<String>,
    written: String,
}

/// Returns the number of event types.
fn check_banks(place: &str, expected: &[ExpectedBank], template: &Template, big_endian: bool) -> usize {
    assert_eq!(expected.iter().map(|b| b.id).collect::<Vec<_>>(), template.banks.keys().copied().collect::<Vec<_>>());
    for (expected, bank) in expected.iter().zip(template.banks.values()) {
        assert_eq!(expected.name.as_deref().unwrap_or_default(), bank.name, "{place}");
        assert_eq!(expected.events.len(), bank.events.len(), "{place}");
        for (expected, (id, event)) in expected.events.iter().zip(&bank.events) {
            let place = format!("{place}, bank {}, event {}", bank.id, expected.id);
            assert_eq!((expected.id, &expected.name), (*id, &event.name), "{place}");
            let parameters: Vec<String> = event.parameters.iter().map(|(key, p)| describe(key, p)).collect();
            assert_eq!(expected.parameters, parameters, "{place}");
            assert_eq!(expected.default_bytes, hex(&event.default_bytes(big_endian).unwrap()), "{place}");

            let bytes = from_hex(&expected.bytes);
            let values = event.read_parameters(&bytes, big_endian).unwrap();
            let texts: Vec<String> = values.iter().map(|(key, v)| event.parameters[key].format_value(v)).collect();
            assert_eq!(expected.values, texts, "{place}");
            let written = event.write_parameters(&values, big_endian).unwrap();
            assert_eq!(expected.written, hex(&written), "{place}");
            assert_eq!(event.fits(&bytes, big_endian), written == bytes, "{place}");
        }
    }
    expected.iter().map(|b| b.events.len()).sum()
}

fn assets() -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "../../../src/Smithbox.Data/Assets"].iter().collect()
}

/// The enums of a game's templates by key, with the English name and value of each option.
fn template_enums(folder: &Path) -> HashMap<String, Vec<(String, String)>> {
    let mut enums = HashMap::new();
    // DS2S has none
    for file in std::fs::read_dir(folder).into_iter().flatten() {
        let json: Value = serde_json::from_slice(&std::fs::read(file.unwrap().path()).unwrap()).unwrap();
        let options = json["Options"].as_array().unwrap().iter().map(|option| {
            let mut names = option["Names"].as_array().unwrap().iter();
            let name = names.find(|n| n["Language"] == "English").unwrap();
            (name["Text"].as_str().unwrap().to_owned(), option["Key"].as_str().unwrap().to_owned())
        });
        enums.insert(json["Key"].as_str().unwrap().to_owned(), options.collect());
    }
    enums
}

/// Every template in the assets.
#[test]
fn tae_templates() {
    #[derive(Deserialize)]
    struct Expected {
        game: TaeFormat,
        banks: Vec<ExpectedBank>,
    }
    let expected: BTreeMap<String, Expected> = serde_json::from_slice(&fixture("tae_templates.json")).unwrap();

    let mut names = Vec::new();
    for game in std::fs::read_dir(assets().join("TAE")).unwrap() {
        let game = game.unwrap();
        for file in std::fs::read_dir(game.path().join("Defs")).unwrap() {
            let file = file.unwrap().file_name().into_string().unwrap();
            names.push(format!("{}/Defs/{file}", game.file_name().into_string().unwrap()));
        }
    }
    names.sort();
    assert_eq!(names, expected.keys().cloned().collect::<Vec<_>>());
    assert_eq!(names.len(), 13);

    let mut event_count = 0;
    for (name, expected) in &expected {
        let path = assets().join("TAE").join(name);
        let xml = std::fs::read_to_string(&path).unwrap();
        let enums = template_enums(&path.parent().unwrap().with_file_name("Enums"));
        let template = Template::from_xml_with_enums(&xml, &|key| enums.get(key).cloned());
        let template = template.unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(expected.game, template.game, "{name}");
        event_count += check_banks(name, &expected.banks, &template, name.contains("DES"));
    }
    assert!(event_count > 1000, "only {event_count} event types");
}

/// The parts of the XML format that the assets don't use.
#[test]
fn tae_template_format() {
    let xml = String::from_utf8(fixture("tae_template.xml")).unwrap();
    let template = Template::from_xml(&xml).unwrap();
    let expected: Vec<ExpectedBank> = serde_json::from_slice(&fixture("tae_template.json")).unwrap();
    check_banks("tae_template.xml", &expected, &template, true);
}

#[test]
fn floats_as_text() {
    let floats: HashMap<String, BTreeMap<String, String>> = serde_json::from_slice(&fixture("floats.json")).unwrap();
    let wrong = |values: &BTreeMap<String, String>, format: &dyn Fn(&str) -> ParamValue| -> Vec<String> {
        assert!(values.len() > 800);
        let texts = values.iter().map(|(exact, text)| (exact, text, format(exact).to_string()));
        texts.filter(|(_, text, actual)| *text != actual).map(|t| format!("{t:?}")).collect()
    };
    assert_eq!(wrong(&floats["singles"], &|v| ParamValue::F32(v.parse().unwrap())), [""; 0]);
    assert_eq!(wrong(&floats["doubles"], &|v| ParamValue::F64(v.parse().unwrap())), [""; 0]);
}
