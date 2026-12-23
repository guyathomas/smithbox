//! Battle goals, their situations, interrupts and simulation, as C#'s Lua Editor has them. The fixtures are made by
//! `parity-app/Generators/ScriptLuaSim.cs`, but for `npc_*.json` (see `sim_npc.rs`).

use std::collections::HashMap;
use std::path::Path;

use ed_lua::sim::{format_input, format_number, looks_like_constant, LuaFiredBy, LuaNoBattleGoal, LuaSimMessage};
use sb_lua::lua_lang::LuaArgument;
use serde::de::DeserializeOwned;
use serde::Deserialize;

#[path = "sim/describe.rs"]
mod describe;
#[path = "sim/fight.rs"]
mod fight;

fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sim").join(name);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Script {
    name: String,
    source: String,
    seed: u32,
    expected: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fight {
    name: String,
    source: String,
    npc: i32,
    set: Vec<f64>,
    frames: Vec<String>,
    stopped: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Numbers {
    numbers: Vec<[String; 3]>,
    names: Vec<(String, bool)>,
}

/// What a script says of its goals, and what comes of its situation for a few inputs, scenes and characters: weights,
/// notes, plans of every act, interrupts.
#[test]
fn goals_and_situations_match() {
    let library: Vec<String> = fixture("library.json");
    let scripts: Vec<Script> = fixture("goals.json");
    assert!(scripts.len() > 40);
    for Script { name, source, seed, expected } in scripts {
        let actual = describe::describe(&source, &library, seed);
        let differences = describe::differences(&expected, &actual);
        assert!(differences.is_empty(), "{name}: {differences:#?}");
    }
}

/// The same again: a situation has nothing left of the last one's order or randomness.
#[test]
fn results_are_the_same_every_time() {
    let library: Vec<String> = fixture("library.json");
    for Script { name, source, seed, .. } in fixture::<Vec<Script>>("goals.json") {
        let twice = [(); 2].map(|()| describe::describe(&source, &library, seed));
        assert_eq!(twice[0], twice[1], "{name}");
    }
}

#[test]
fn fights_match() {
    let library = describe::library(&fixture::<Vec<String>>("library.json"));
    let fights: Vec<Fight> = fixture("fights.json");
    assert!(fights.len() > 10);
    for Fight { name, source, npc, set, frames, stopped } in fights {
        assert!(stopped, "{name}");
        let differences = fight::differences(&source, &library, npc, &set, &frames);
        assert!(differences.is_empty(), "{name}: {differences:#?}");
    }
}

#[test]
fn numbers_and_names_match() {
    let [Numbers { numbers, names }]: [Numbers; 1] = fixture("numbers.json");
    for [bits, source, input] in numbers {
        let value = f64::from_bits(u64::from_str_radix(&bits, 16).unwrap());
        assert_eq!(format_number(value), source, "{value:?}");
        assert_eq!(format_input(value), input, "{value:?}");
    }
    for (name, expected) in names {
        assert_eq!(looks_like_constant(&name), expected, "{name}");
    }
}

/// A message's key and arguments give its English text with the application's localization file.
#[test]
fn messages_can_be_localized() {
    let file = "../../../src/Smithbox.Data/Assets/Localization/English/Lua-Editor.json";
    let file = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap();
    let file: serde_json::Value = serde_json::from_slice(&file).unwrap();
    let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
    let entries = file["Entries"].as_array().unwrap().iter();
    let texts: HashMap<_, _> = entries.map(|entry| (text(&entry["Key"]), text(&entry["Text"]))).collect();
    let localized = |key: &str, arguments: Vec<LuaArgument>| {
        let mut text = texts[key].clone();
        for (index, argument) in arguments.into_iter().enumerate() {
            let argument = match argument {
                LuaArgument::Text(text) => text,
                LuaArgument::Key(key) => texts[key].clone(),
            };
            text = text.replace(&format!("{{{index}}}"), &argument);
        }
        text
    };

    let messages = [
        LuaSimMessage::Cooldown { animation: "3000".into(), seconds: "7.5".into() },
        LuaSimMessage::CooldownAct { act: "2".into(), seconds: "10".into() },
        LuaSimMessage::Undecided("a < b".into()),
        LuaSimMessage::LoopSkipped("while"),
        LuaSimMessage::NoWeight,
        LuaSimMessage::Interrupted,
        LuaSimMessage::OffsetSpEffect { id: 5, slot: "spEffectID0".into() },
        LuaSimMessage::OffsetField("animIdOffset"),
    ];
    for message in messages {
        assert_eq!(localized(message.key(), message.arguments()), message.to_string());
    }
    let reasons = [
        LuaNoBattleGoal::Invalid,
        LuaNoBattleGoal::NoActivate,
        LuaNoBattleGoal::NoBattleActivate,
        LuaNoBattleGoal::NoActs,
        LuaNoBattleGoal::NoTable,
        LuaNoBattleGoal::NoEzopTable,
    ];
    for reason in reasons {
        assert_eq!(localized(reason.key(), Vec::new()), reason.to_string());
    }
    for fired_by in [LuaFiredBy::Hand, LuaFiredBy::TimeAct, LuaFiredBy::TargetSpEffect] {
        assert!(texts.contains_key(fired_by.key()), "{fired_by:?}");
    }
    let by_player = LuaFiredBy::Player("LUA_FirstPerson_Action_Attack");
    assert_eq!(localized(by_player.key(), by_player.arguments()), "by your Attack");

    // Only here, so it needs a text of its own
    assert!(!texts.contains_key(LuaSimMessage::TooMuch.key()));
}
