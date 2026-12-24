//! The decompiler's collections and bytecode files against the C#'s (parity-app/Generators/ScriptLuadecPasses.cs).

use sb_lua::luadec_core::ir::{BinOp, BinOpType, ExpressionKind, Identifier, Ir, UnaryOp, UnaryOpType};
use sb_lua::luadec_core::lua_file::Constant;
use sb_lua::luadec_core::{LuaFile, LuaVersion, NetDictionary, NetHashSet};
use serde_json::Value;

mod luadec_common;
use luadec_common::{base64, fixture, hash, programs};

fn strings(value: &Value) -> Vec<Option<&str>> {
    value.as_array().unwrap().iter().map(|text| text.as_str()).collect()
}

fn join(items: impl Iterator<Item = String>) -> String {
    items.collect::<Vec<_>>().join(" ")
}

#[test]
fn collections_have_the_order_of_dotnet() {
    let cases = fixture("luadec_core/collections.json");
    for case in cases.as_array().unwrap() {
        let capacity = case["Capacity"].as_u64().unwrap() as usize;
        let mut set = NetHashSet::with_capacity(capacity);
        let mut dictionary = NetDictionary::with_capacity(capacity);
        let operations: Vec<_> = case["Operations"].as_str().unwrap().split(' ').collect();
        let mut states = strings(&case["States"]).into_iter();
        for (i, operation) in operations.iter().enumerate() {
            let n = operations.len() - i;
            let (kind, item) = operation.split_at(1);
            match kind {
                "c" => {
                    set.clear();
                    dictionary.clear();
                }
                "n" => {
                    set = set.clone();
                    dictionary = dictionary.clone();
                }
                "r" => {
                    let item: u32 = item.parse().unwrap();
                    assert_eq!(set.remove(item), dictionary.remove(item).is_some());
                    assert!(!set.contains(item) && !dictionary.contains_key(item));
                }
                _ => {
                    let item: u32 = item.parse().unwrap();
                    assert_eq!(set.insert(item), !dictionary.contains_key(item));
                    dictionary.set(item, n);
                    assert_eq!(dictionary.get(item), Some(&n));
                }
            }
            if n % 8 == 1 {
                let set = join(set.iter().map(|item| item.to_string()));
                let dictionary = join(dictionary.iter().map(|(key, value)| format!("{key}:{value}")));
                assert_eq!(Some(format!("{set} | {dictionary}").as_str()), states.next().unwrap(), "{operations:?}");
            }
        }
        assert!(states.next().is_none());
    }
}

fn describe(constant: &Constant) -> String {
    match constant {
        Constant::Nil => "TypeNil nil".into(),
        Constant::Boolean(_) => format!("TypeBoolean {constant}"),
        Constant::Number(_) => format!("TypeNumber {constant}"),
        Constant::Int(value) => format!("TypeInt {value}"),
        Constant::String(_) => format!("TypeString {constant}"),
    }
}

#[test]
fn files_are_read_like_in_the_csharp() {
    let programs = programs();
    let expected = fixture("luadec_core/lua_files.json");
    let mut versions = [0, 0];
    for expected in expected.as_array().unwrap() {
        let name = expected["Name"].as_str().unwrap();
        let data = match expected["Data"].as_str() {
            Some(data) => base64(data),
            None => programs.iter().find(|program| program.0 == name).unwrap().1.clone(),
        };
        let file = LuaFile::read(&data).unwrap();
        assert_eq!(format!("{:?}", file.version()), expected["Version"].as_str().unwrap(), "{name}");
        versions[(file.version() == LuaVersion::Lua51Hks) as usize] += 1;
        let h = &file.header;
        let header = [
            h.version,
            h.endianness,
            h.int_size,
            h.long_size,
            h.instruction_size,
            h.op_size,
            h.a_size,
            h.b_size,
            h.c_size,
            h.lua_number_size,
        ];
        assert_eq!(join(header.iter().map(|n| n.to_string())), expected["Header"].as_str().unwrap(), "{name}");

        let functions = expected["Functions"].as_array().unwrap();
        assert_eq!(file.functions().len(), functions.len(), "{name}");
        for (id, (f, expected)) in file.functions().iter().zip(functions).enumerate() {
            let name = format!("{name}, function {id}");
            assert_eq!((f.function_id, expected["Id"].as_u64()), (id, Some(id as u64)), "{name}");
            assert_eq!(f.name.as_deref(), expected["Name"].as_str(), "{name}");
            assert_eq!(f.path.as_deref(), expected["Path"].as_str(), "{name}");
            let numbers = [
                f.line_defined.into(),
                f.num_up_values.into(),
                f.num_params.into(),
                f.num_slots.into(),
                f.is_var_arg.into(),
                f.max_stack_size.into(),
                i64::from(f.up_values_count),
            ];
            assert_eq!(join(numbers.iter().map(|n| n.to_string())), expected["Numbers"].as_str().unwrap(), "{name}");
            let constants: Vec<_> = f.constants.iter().map(describe).collect();
            let constants: Vec<_> = constants.iter().map(|constant| Some(constant.as_str())).collect();
            assert_eq!(constants, strings(&expected["Constants"]), "{name}");
            let local_name = |name: &Option<String>| name.clone().unwrap_or_default();
            let locals: Vec<_> =
                f.locals.iter().map(|l| format!("{} {} {}", local_name(&l.name), l.start, l.end)).collect();
            assert_eq!(locals, strings(&expected["Locals"]).into_iter().flatten().collect::<Vec<_>>(), "{name}");
            let last_start = f.locals.iter().map(|l| l.start).max().unwrap_or(0);
            let locals_at = (0..=last_start)
                .filter_map(|i| Some(format!("{i}: {}", join(f.locals_at(i)?.iter().map(|l| local_name(&l.name))))));
            let expected_locals_at: Vec<_> = strings(&expected["LocalsAt"]).into_iter().flatten().collect();
            assert_eq!(locals_at.collect::<Vec<_>>(), expected_locals_at, "{name}");
            let up_values: Vec<_> = f.up_value_names.iter().map(|name| name.as_deref()).collect();
            assert_eq!(up_values, strings(&expected["UpValueNames"]), "{name}");
            let children = join(f.child_functions.iter().map(|id| id.to_string()));
            assert_eq!(children, expected["Children"].as_str().unwrap(), "{name}");
            assert_eq!(hash(&f.bytecode), expected["Bytecode"].as_str().unwrap(), "{name}");
        }
    }
    assert_eq!(versions, [7, 6]);
}

#[test]
fn cut_files_are_errors() {
    let expected = fixture("luadec_core/lua_files.json");
    let hks = expected.as_array().unwrap().iter().filter_map(|file| file["Data"].as_str()).map(base64);
    let programs = programs();
    let own = programs.iter().filter(|program| program.0 == "closures").map(|program| program.1.clone());
    for data in own.chain(hks) {
        for length in 0..data.len() {
            assert!(LuaFile::read(&data[..length]).is_err(), "{length} of {}", data.len());
        }
    }
}

#[test]
fn wrong_counts_and_versions_are_errors() {
    let program = programs().remove(0).1;
    // Every number of the file's start as a huge or negative one, which must not allocate anything for it
    for at in 14..200 {
        for value in [0x7FFF_FFFF_u32, 0xFFFF_FFFF, 0x8000_0000, 0x4000_0000] {
            let mut data = program.clone();
            data[at..at + 4].copy_from_slice(&value.to_le_bytes());
            let _ = LuaFile::read(&data);
        }
    }
    let mut data = program.clone();
    data[4] = 0x53;
    assert!(matches!(LuaFile::read(&data), Err(sb_io::Error::Unsupported(_))));
    data[4] = 0x51;
    assert!(LuaFile::read(&data).is_err());
}

#[test]
fn expressions_within_themselves_are_found() {
    let mut ir = Ir::new();
    let register = Identifier::register(0).unwrap();
    let operand = ir.identifier_reference(register);
    let inner = ir.add_expression(ExpressionKind::UnaryOp(UnaryOp::new(operand, UnaryOpType::Not))).unwrap();
    let outer = ir.add_expression(ExpressionKind::UnaryOp(UnaryOp::new(inner, UnaryOpType::Not))).unwrap();
    // The same expression in two places is no problem
    let both = ir.add_expression(ExpressionKind::BinOp(BinOp::new(outer, inner, BinOpType::Add))).unwrap();
    assert!(both.check_tree(&ir).is_ok());
    assert!(both.replace_uses(&mut ir, register, outer).unwrap());
    assert!(both.check_tree(&ir).is_err());
}

#[test]
fn expressions_that_double_are_too_large() {
    let mut ir = Ir::new();
    let mut sum = ir.identifier_reference(Identifier::register(0).unwrap());
    let mut results = Vec::new();
    for _ in 0..64 {
        sum = ir.add_expression(ExpressionKind::BinOp(BinOp::new(sum, sum, BinOpType::Add))).unwrap();
        results.push(sum.check_tree(&ir).is_ok());
    }
    // 2^17 - 1 expressions are more than the 100,000 that are always allowed
    assert_eq!(results.iter().filter(|&&is_ok| is_ok).count(), 15);
}
