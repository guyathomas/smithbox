//! Scripts to bytecode and back, as the Lua Editor saves and opens them. The first three tests are the C#'s LuaCompileTests.

use sb_lua::lua_lang::compile::{can_reopen, compiler_source, to_bytecode, LuaCompileError};
use sb_lua::lua_lang::decompile::{bytecode_globals, is_bytecode, to_text, LuaDecompileError};
use sb_lua::lua_lang::{names, parse, shift_jis};
use sb_lua::luadec_core::lua_file::Constant;
use sb_lua::luadec_core::LuaFile;
use serde_json::Value;
use std::path::PathBuf;

mod luadec_common;
use luadec_common::programs;

/// The scripts of the lua_lang fixtures, by name.
fn scripts() -> Vec<(String, String)> {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "lua_lang", "scripts.json"].iter().collect();
    let cases: Vec<Value> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let text = |case: &Value, key: &str| case[key].as_str().unwrap().to_owned();
    cases.iter().map(|case| (text(case, "Name"), text(case, "Source"))).collect()
}

#[test]
fn compiled_script_reopens() {
    let source = "function Test_Activate(ai, goal)\n    goal:AddSubGoal(1, 2)\nend\nTEST_ID = 430000\n";
    let bytes = to_bytecode(source, "430000_battle.lua").unwrap();
    assert!(is_bytecode(&bytes));
    assert!(can_reopen(&bytes));
    assert_eq!(bytecode_globals(&bytes).unwrap(), ["Test_Activate", "TEST_ID"]);
    assert!(to_text(&bytes, false).unwrap().contains("AddSubGoal(1, 2)"));
}

/// 表, ソ and 能 end with the byte of a backslash in Shift-JIS.
#[test]
fn japanese_strings_are_kept() {
    for value in ["表", "ソース能力", "前\\n後"] {
        let bytes = to_bytecode(&format!("-- 表\nx = \"{value}\"\ny = [[表]]\n"), "test.lua").unwrap();
        let file = LuaFile::read(&bytes).unwrap();
        let constants = &file.main_function().constants;
        assert!(constants.contains(&Constant::String(Some(value.replace("\\n", "\n")))), "{value}: {constants:?}");
        assert!(constants.contains(&Constant::String(Some("表".into()))), "{value}: {constants:?}");
    }
}

#[test]
fn error_gives_the_line() {
    let error = to_bytecode("x = 1\ny = = 2\n", "bad.lua").unwrap_err();
    assert!(error.to_string().starts_with("bad.lua:2:"), "{error}");
    assert_eq!(error, LuaCompileError::Lua("bad.lua:2: unexpected symbol near `='".into()));

    let bad = to_bytecode("x = \"表\" y = \"表😀\"", "bad.lua").unwrap_err();
    assert!(matches!(&bad, LuaCompileError::Unencodable(at) if (at.line, at.column, at.character) == (1, 15, '😀')));
    assert_eq!(compiler_source("x = \"表\" -- 表"), Ok(b"x = \"\x95\x5C\x5C\" -- \x95\x5C".to_vec()));
}

#[test]
fn text_is_shown() {
    assert_eq!(to_text(b"x = \"\x95\x5C\"\r\n", true).unwrap(), "x = \"表\"\r\n");
    assert!(!is_bytecode(b"\x1bLu") && !is_bytecode(b"Lua = 1"));

    // Readable names, if the bytecode has none
    let mut renamed = 0;
    for (name, bytecode) in programs() {
        let Ok(text) = to_text(&bytecode, false) else { continue };
        let readable = to_text(&bytecode, true).unwrap();
        assert_eq!(readable, names::apply(&text), "{name}");
        renamed += usize::from(readable != text);
    }
    assert!(renamed > 0);

    // Havok Script, and files that end too early
    let havok = [b"\x1bLua\x51\x0E", &[0u8; 0x200][..]].concat();
    assert!(matches!(to_text(&havok, false), Err(LuaDecompileError::NotLua50(_) | LuaDecompileError::Failed(_))));
    let bytes = to_bytecode("function f(ai)\n  g(ai)\nend", "a.lua").unwrap();
    for length in 4..bytes.len() {
        assert!(to_text(&bytes[..length], true).is_err() && !can_reopen(&bytes[..length]));
        assert!(bytecode_globals(&bytes[..length]).is_err());
    }
}

/// The .luagnl of a binder is made from either form of a script, so both have to give the same globals, in the same order.
/// As in the C#, the order differs where Lua sets the last of several variables first, and between a function in a function
/// and what the outer one sets after it.
#[test]
fn both_forms_have_the_same_globals() {
    let globals = |source: &str| {
        let bytes = to_bytecode(source, "a.lua").unwrap();
        (parse(source).globals.join(" "), bytecode_globals(&bytes).unwrap().join(" "))
    };
    let (source, compiled) = globals("a = 1 function f() c = 1 end b = f() function t.x() d = 1 a = 2 end e = 3");
    assert_eq!((source.as_str(), compiled.as_str()), ("a f b e c d", "a f b e c d"));
    assert_eq!(globals("a, b = 1, 2"), ("a b".into(), "b a".into()));
    assert_eq!(globals("function f() g = function() h = 1 end end"), ("f h g".into(), "f g h".into()));

    let mut compiled = 0;
    let mut reopened = 0;
    for (name, source) in scripts() {
        let parsed = parse(source.as_str());
        let Ok(bytes) = to_bytecode(&source, "test.lua") else { continue };
        assert!(parsed.is_valid(), "{name}: Lua compiles what the syntax check refuses");
        assert_eq!(sorted(bytecode_globals(&bytes).unwrap()), sorted(parsed.globals.clone()), "{name}");
        compiled += 1;

        if can_reopen(&bytes) {
            let text = to_text(&bytes, false).unwrap();
            assert!(shift_jis::find_unencodable(&text).is_none(), "{name}");
            let again = to_bytecode(&text, "test.lua").unwrap_or_else(|e| panic!("{name}: {e}\n{text}"));
            assert_eq!(sorted(bytecode_globals(&again).unwrap()), sorted(parsed.globals), "{name}");
            reopened += 1;
        }
    }
    assert!(compiled >= 21 && reopened >= 16, "{compiled} compiled, {reopened} reopened");
}

fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort_unstable();
    names
}
