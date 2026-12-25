//! What is found in a script, the names for its numbers and the check, compared with the C# program
//! (parity-app/Generators/HavokScripts.cs).

use std::path::Path;
use std::sync::Arc;

use ed_havok::scripts::{check, Annotations, Companion, ScriptSeverity, ScriptText};
use sb_contract::{ProjectType, Shared};
use sb_settings::Localization;
use serde_json::{json, Value};

fn fixture(name: &str) -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scripts").join(name);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

const GAMES: [ProjectType; 5] =
    [ProjectType::ER, ProjectType::NR, ProjectType::SDT, ProjectType::DS3, ProjectType::DB_NT];

fn game(value: &Value) -> ProjectType {
    GAMES.into_iter().find(|game| game.to_string() == text(value)).unwrap()
}

fn words() -> Arc<Localization> {
    let shared = Shared::default();
    let nowhere = std::env::temp_dir().join(format!("havok-scripts-{}", std::process::id()));
    sb_settings::load_from(&shared, &nowhere);
    shared.get::<Localization>()
}

#[test]
fn what_is_in_a_script_is_found() {
    for case in fixture("texts.json") {
        let name = &case["Name"];
        let script = ScriptText::new(text(&case["Text"]).to_owned());
        assert_eq!(json!(script.functions()), case["Functions"], "{name}");
        let count = case["In"].as_array().unwrap().len();
        let within: Vec<_> = (0..count).map(|line| script.function_at(line)).collect();
        assert_eq!(json!(within), case["In"], "{name}");
        let literals = case["Literals"].as_object().unwrap();
        assert_eq!(script.literals().count(), literals.len(), "{name}");
        for (literal, lines) in literals {
            assert_eq!(json!(script.lines_of(literal)), *lines, "{name}: {literal}");
        }
        for (function, line) in case["Definitions"].as_object().unwrap() {
            assert_eq!(json!(script.definition_of(function)), *line, "{name}: {function}");
        }
        assert_eq!(script.definition_of("nothing"), None);
    }
}

#[test]
fn numbers_and_japanese_names_get_names() {
    let texts = fixture("texts.json");
    for case in fixture("annotated.json") {
        let names = Annotations::of(game(&case["Game"])).unwrap();
        let source = text(&texts.iter().find(|text| text["Name"] == case["Name"]).unwrap()["Text"]);
        let context = format!("{} {}", case["Game"], case["Name"]);
        assert_eq!(json!(names.apply(source)), case["Applied"], "{context}");
        let official = names.replace_official_names(source);
        assert_eq!(json!(official.as_ref().map(|(text, _)| text)), case["Official"], "{context}");
        assert_eq!(json!(official.map_or(0, |(_, count)| count)), case["Count"], "{context}");
        assert_eq!(json!(names.count_official_names(source)), case["Counted"], "{context}");
    }
    assert!(Annotations::of(ProjectType::DS1).is_none());
}

/// The messages of the two interpreters differ behind the application's own words.
fn own_words(message: &str) -> &str {
    let is_quoted = message.contains("isn't written correctly") || message.contains("with an error while loading");
    if is_quoted {
        message.split_once(": ").unwrap().0
    } else {
        message
    }
}

#[test]
fn a_check_finds_what_keeps_a_script_from_loading() {
    let words = words();
    for case in fixture("checks.json") {
        let name = text(&case["Name"]);
        let companions = case["Companions"].as_array().unwrap().iter();
        let companions: Vec<_> =
            companions.map(|of| Companion { name: text(&of[0]).to_owned(), text: text(&of[1]).to_owned() }).collect();
        let result = check(&words, &format!("{name}.hks"), text(&case["Text"]), &companions);
        println!("{name}: {:?} in {:.2} s", result.problems, result.seconds);
        let found: Vec<_> = result
            .problems
            .iter()
            .map(|problem| {
                let severity = if problem.severity == ScriptSeverity::Error { "Error" } else { "Warning" };
                (severity, problem.line.map_or(-1, |line| line as i64), own_words(&problem.message))
            })
            .collect();
        let wanted = case["Problems"].as_array().unwrap().iter();
        let wanted: Vec<_> =
            wanted.map(|of| (text(&of[0]), of[1].as_i64().unwrap(), own_words(text(&of[2])))).collect();
        assert_eq!(found, wanted, "{name}");
        assert_eq!(
            (json!(result.functions), json!(result.names)),
            (case["Functions"].clone(), case["Names"].clone()),
            "{name}"
        );
    }
}

/// None of these may do anything to this program or its computer.
#[test]
fn a_script_that_is_checked_is_shut_in() {
    let words = words();
    let message = |script: &str| {
        let result = check(&words, "a.hks", script, &[]);
        result.problems.into_iter().map(|problem| problem.message).collect::<Vec<_>>().join("\n")
    };
    for name in [
        "io",
        "require",
        "package",
        "dofile",
        "loadfile",
        "load",
        "debug",
        "os.execute",
        "os.exit",
        "os.remove",
        "string.dump",
    ] {
        let found = message(&format!("if {name} ~= nil then error('it is there') end"));
        assert!(found.is_empty(), "{name}: {found}");
    }
    let endless = "never finishes";
    assert!(message("local t = {} while true do t[#t + 1] = ('x'):rep(100000) .. #t end").contains(endless));
    assert!(message("while true do pcall(function () while true do end end) end").contains(endless));
    assert!(message("function f() return f() + 1 end f()").contains("stack overflow"));
    assert!(message("\u{1b}LuaQ").contains("isn't written correctly"));
    assert_eq!(message("print(os.time() + os.clock())"), "");
}
