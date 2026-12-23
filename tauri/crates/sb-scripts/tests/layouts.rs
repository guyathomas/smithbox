//! Smithbox's EMEVD layouts, and arguments decoded with them. No C# output to compare with: the values are checked
//! against the files themselves.

use sb_scripts::emevd::{decode, ArgRole, ArgType, ArgValue, EmevdCatalog};
use serde_json::Value;

fn layouts() -> Vec<(String, String)> {
    let folder = format!("{}/../../../src/Smithbox.Data/Assets/EMEVD/Layouts", env!("CARGO_MANIFEST_DIR"));
    let mut layouts: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|f| f.unwrap())
        .map(|f| (f.file_name().into_string().unwrap(), std::fs::read_to_string(f.path()).unwrap()))
        .collect();
    layouts.sort();
    layouts
}

fn list<'a>(json: &'a Value, name: &str) -> &'a [Value] {
    json[name].as_array().map_or(&[], Vec::as_slice)
}

#[test]
fn every_layout_parses_whole() {
    let layouts = layouts();
    assert_eq!(layouts.len(), 11);
    for (name, text) in layouts {
        let catalog = EmevdCatalog::from_json(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        let json: Value = serde_json::from_str(&text).unwrap();
        let mut count = 0;
        for class in list(&json, "Classes") {
            for expected in list(class, "Instructions") {
                let (bank, id) = (class["Bank"].as_i64().unwrap() as i32, expected["ID"].as_i64().unwrap() as i32);
                let place = format!("{name} {bank}[{id}]");
                let instruction = catalog.find(bank, id).unwrap_or_else(|| panic!("{place}"));
                assert_eq!(instruction.name.as_deref(), expected["Name"].as_str(), "{place}");
                assert_eq!(instruction.args.len(), list(expected, "Args").len(), "{place}");
                for (arg, expected) in instruction.args.iter().zip(list(expected, "Args")) {
                    assert_eq!(arg.name.as_deref(), expected["Name"].as_str(), "{place}");
                    assert_eq!(Some(arg.arg_type.name()), expected["Type"].as_str(), "{place}");
                    assert_eq!(i64::from(arg.offset), expected["Offset"].as_i64().unwrap(), "{place}");
                    assert_eq!(arg.role == ArgRole::None, expected["Role"].is_null(), "{place}");
                    if let Some(key) = &arg.enum_key {
                        assert!(catalog.find_enum(key).is_some(), "{place}: no enum {key}");
                    }
                }
                count += 1;
            }
        }
        assert!(count > 90, "{name} has {count} instructions");
        assert_eq!(catalog.classes.values().map(|c| c.instructions.len()).sum::<usize>(), count);
        assert_eq!(catalog.enums.len(), list(&json, "Enums").len(), "{name}");
    }
}

#[test]
fn arguments_decode_with_the_layout() {
    let catalog =
        EmevdCatalog::from_json(&layouts().into_iter().find(|(name, _)| name == "ER.json").unwrap().1).unwrap();

    // Initialize Event repeats its last argument to fill the instruction
    let initialize = catalog.find(2000, 0).unwrap();
    assert!(initialize.repeat_last_arg);
    let data: Vec<u8> = [0, 1000, 5, 6, 7].iter().flat_map(|v: &i32| v.to_le_bytes()).collect();
    let args = decode(initialize, &data, false).unwrap();
    assert_eq!(args.len(), 5);
    assert_eq!(args[4].value.as_int(), Some(7));
    assert_eq!((args[4].offset, args[4].repeat), (16, 5 - initialize.args.len()));

    // Every other instruction takes the zeroed bytes of its own layout, and not a byte more
    for instruction in catalog.classes.values().flat_map(|c| c.instructions.values()) {
        let types: Vec<ArgType> = instruction.args.iter().map(|a| a.arg_type).collect();
        let size = sb_scripts::emevd::arg_offsets(&types).1;
        let args = decode(instruction, &vec![0; size], false).unwrap();
        assert_eq!(args.len(), types.len(), "{}", instruction.display_name());
        for arg in &args {
            assert_eq!(arg.value.arg_type(), arg.def.arg_type);
        }
        if !instruction.repeat_last_arg {
            assert!(decode(instruction, &vec![0; size + 1], false).is_err(), "{}", instruction.display_name());
        }
    }
}

#[test]
fn arguments_are_aligned() {
    let bytes = [1, 0, 0xFE, 0xFF, 0, 0, 0x80, 0x3F, 7, 0, 0, 0];
    let types = [ArgType::U8, ArgType::S16, ArgType::F32, ArgType::U8];
    let values = sb_scripts::emevd::unpack_args(&bytes, &types, false).unwrap();
    assert_eq!(values, [ArgValue::U8(1), ArgValue::S16(-2), ArgValue::F32(1.0), ArgValue::U8(7)]);
    assert_eq!(sb_scripts::emevd::pack_args(&values, false).unwrap(), bytes);
}
