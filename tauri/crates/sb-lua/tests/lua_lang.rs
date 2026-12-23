//! The crate says about Lua scripts what the C# application's Lua Editor says (fixtures from parity-app, ScriptLuaLang).

#[path = "lua_lang/describe.rs"]
mod describe;

use describe::{check_names, differences, Fnv};
use sb_lua::lua_lang::{
    chars, compile, decompile, parse, shift_jis, structure, tokenize, LuaArgument, LuaMessage, LuaNear, LuaParseResult,
    LuaReferences, LuaSource,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> Value {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "lua_lang", name].iter().collect();
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn cases(name: &str) -> Vec<Value> {
    let Value::Array(cases) = fixture(name) else { panic!("{name} isn't a list") };
    assert!(!cases.is_empty());
    cases
}

fn str<'a>(case: &'a Value, key: &str) -> &'a str {
    case[key].as_str().unwrap_or_else(|| panic!("no {key} in {case}"))
}

fn strings(value: &Value) -> Vec<String> {
    serde_json::from_value(value.clone()).unwrap()
}

#[test]
fn scripts_match() {
    let mut failed = Vec::new();
    for case in cases("scripts.json") {
        let (name, source) = (str(&case, "Name"), str(&case, "Source"));
        for (expected, actual) in differences(source, &strings(&case["Expected"])) {
            failed.push(format!("{name}: {source:?}\n  C#:   {expected}\n  Rust: {actual}"));
        }
    }
    assert!(failed.is_empty(), "{} lines differ\n{}", failed.len(), failed[..failed.len().min(10)].join("\n"));
}

#[test]
fn names_and_ids_match() {
    cases("structure.json").iter().for_each(check_names);
}

#[test]
fn templates_and_lines_match() {
    let facts = &cases("text.json")[0];
    assert_eq!(structure::battle_template("Test6130", true, false), str(facts, "TableTemplate"));
    assert_eq!(structure::battle_template("Test6130", false, false), str(facts, "BattleTemplate"));
    assert_eq!(structure::battle_template("Test6130", false, true), str(facts, "RegisteredBattleTemplate"));
    assert_eq!(structure::logic_template("Test6130", false), str(facts, "LogicTemplate"));
    assert_eq!(structure::logic_template("Test6130", true), str(facts, "RegisteredLogicTemplate"));

    let Value::Array(cases) = &facts["Lines"] else { panic!("no lines") };
    for case in cases {
        let added: Vec<(usize, String)> = serde_json::from_value(case["Added"].clone()).unwrap();
        let added: Vec<_> = added.iter().map(|(after, line)| (*after, line.as_str())).collect();
        let removed: Vec<(usize, usize)> = serde_json::from_value(case["Removed"].clone()).unwrap();
        assert_eq!(structure::insert_lines(str(case, "Text"), &added), str(case, "Inserted"), "{case}");
        assert_eq!(structure::remove_lines(str(case, "Text"), &removed), str(case, "Rest"), "{case}");
    }
}

/// Every character, and every pair of bytes with another one after it.
#[test]
fn shift_jis_matches() {
    let facts = &cases("text.json")[0];
    let mut encoded = Fnv::new();
    for c in (0..=0xFFFF).filter_map(char::from_u32) {
        let text = c.to_string();
        match shift_jis::encode(&text) {
            Ok(bytes) => encoded.add(&bytes.iter().map(|b| format!("{b:02X}")).collect::<String>()),
            Err(bad) => {
                assert_eq!((bad.line, bad.column, bad.character), (1, 1, c));
                encoded.add("-");
            }
        }
    }
    assert_eq!(format!("{:x}", encoded.0), str(facts, "ShiftJisEncoded"));

    let mut decoded = Fnv::new();
    for pair in 0..=0xFFFFu16 {
        let [first, second] = pair.to_be_bytes();
        decoded.add(&shift_jis::decode(&[first, second, b'a']));
    }
    assert_eq!(format!("{:x}", decoded.0), str(facts, "ShiftJisDecoded"));
}

/// A problem's key and arguments give its English text with the application's localization file.
#[test]
fn problems_can_be_localized() {
    let file = "../../../src/Smithbox.Data/Assets/Localization/English/Lua-Editor.json";
    let file = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap();
    let file: Value = serde_json::from_slice(&file).unwrap();
    let texts: HashMap<_, _> =
        file["Entries"].as_array().unwrap().iter().map(|e| (str(e, "Key"), str(e, "Text"))).collect();

    let mut seen = HashSet::new();
    for case in cases("scripts.json") {
        for problem in parse(str(&case, "Source")).problems {
            let mut text = texts[problem.message.key()].to_owned();
            for (i, argument) in problem.message.arguments().into_iter().enumerate() {
                let argument = match argument {
                    LuaArgument::Text(text) => text,
                    LuaArgument::Key(key) => texts[key].to_owned(),
                };
                text = text.replace(&format!("{{{i}}}"), &argument);
            }
            assert_eq!(text, problem.message.to_string());
            seen.insert(problem.message.key());
        }
    }
    let missing: Vec<_> = texts
        .keys()
        .filter(|key| key.starts_with("LUA_Syntax_") && **key != "LUA_Syntax_End_Of_File" && !seen.contains(*key))
        .collect();
    assert!(missing.is_empty(), "no script with {missing:?}");

    // Only here, so it needs a text of its own
    assert!(!texts.contains_key(LuaMessage::TooDeep.key()));
    assert_eq!(LuaMessage::ExpectedName(LuaNear::EndOfFile).arguments(), [LuaArgument::Key("LUA_Syntax_End_Of_File")]);

    let bad = shift_jis::encode("a\n b = \"é\"").unwrap_err();
    let text = texts[shift_jis::LuaUnencodable::KEY];
    assert_eq!(text.replace("{0}", "2").replace("{1}", "7").replace("{2}", "é"), bad.to_string());
}

/// What the compiler is given, and what is made of the decompiler's text.
#[test]
fn text_goes_to_and_from_bytecode() {
    assert_eq!(compile::compiler_source("x = \"表\" -- 表"), Ok(b"x = \"\x95\x5C\x5C\" -- \x95\x5C".to_vec()));
    let bad = compile::compiler_source("x = \"表\" y = \"表😀\"").unwrap_err();
    assert_eq!((bad.line, bad.column, bad.character), (1, 15, '😀'));

    assert!(decompile::is_bytecode(b"\x1bLua"));
    assert!(decompile::is_bytecode(b"\x1bLuaP\x01"));
    assert!(!decompile::is_bytecode(b"\x1bLu"));
    assert!(!decompile::is_bytecode(b"Lua = 1"));

    let text = "local f1_local0 = ai:GetDist(TARGET_ENE_0)\r\nx = 1";
    assert_eq!(decompile::decompiled_text(text, true), "local targetDist = ai:GetDist(TARGET_ENE_0)\nx = 1");
    assert_eq!(decompile::decompiled_text(text, false), text.replace('\r', ""));
    assert_eq!(decompile::decompiled_text("a = 1\r\n-- \r", false), "a = 1\n-- \r");
    assert!(compile::is_complete(text));
    assert!(!compile::is_complete("x = "));
    assert!(!compile::is_complete("-- Warning: block_1 was not used in code generation\nx = 1"));

    // SETGLOBAL of constants 1, 0, 1 and one that isn't there, with other instructions between, and half of one after them
    let set = |constant: u32| 7 | constant << 6 | 5 << 24;
    let instructions = [set(1), 1, set(0), 0xFFFF_FFC8, set(1), set(0x3FFFF)];
    let mut code: Vec<u8> = instructions.iter().flat_map(|i| i.to_le_bytes()).collect();
    code.extend([7, 0]);
    let globals: Vec<_> = decompile::set_globals(&code, |i| ["a", "b"].get(i).copied()).collect();
    assert_eq!(globals, ["b", "a", "b"]);
}

/// What code that goes through scripts itself needs: the line and text of a part, and .NET's kinds of characters.
#[test]
fn parts_have_a_line_and_a_text() {
    let parse = parse("x = '😀'\n\ngoal:AddSubGoal(\n  表, 2)");
    let tree = parse.tree.as_ref().unwrap();
    let call = tree.all_statements(tree.main()).flat_map(|stat| tree.calls(stat)).next().unwrap();
    let argument = tree.call(call).unwrap().arguments[0];
    assert_eq!((parse.line_of(&tree[call]), parse.line_of(&tree[argument])), (3, 4));
    assert_eq!(parse.source_of(&tree[argument]), "表");

    let source = LuaSource::new("a -- 😀\nb");
    let texts: Vec<_> = tokenize(&source, None, true).iter().map(|token| source.text(token)).collect();
    assert_eq!(texts, ["a", "-- 😀", "b", ""]);

    assert!(chars::is_letter('Ａ') && chars::is_letter('表') && !chars::is_letter('1') && !chars::is_letter('𠮷'));
    assert!(chars::is_digit('１') && !chars::is_digit('²') && chars::is_letter_or_digit('１'));
    assert!(chars::is_upper('Ж') && !chars::is_upper('ж') && chars::is_lower('ж'));
    assert!(chars::is_white_space('\u{3000}') && !chars::is_white_space('\u{200B}'));

    // Views read a parse from more than one thread
    fn shared<T: Send + Sync>() {}
    shared::<LuaParseResult>();
    shared::<LuaReferences>();
}
