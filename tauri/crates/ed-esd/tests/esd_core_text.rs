//! Expressions as text, roles, search and checks do what C# does. `tests/fixtures/esd_core/text` is made by
//! `parity-app/Generators/EsdCoreText.cs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ed_esd::esd_core::catalog::{ArgDef, CallDef, Catalog, KindCatalog};
use ed_esd::esd_core::checks::{check, check_machine, transitions_to, Problem, ProblemKind};
use ed_esd::esd_core::expr::{set_literal, Expr, Literal, MAX_DEPTH, SEPARATOR};
use ed_esd::esd_core::expr_text::{
    canonical, compile, format, function_id, function_name, new_call, parse, recompile, replace_at, wrap, wrap_default,
    ParseError,
};
use ed_esd::esd_core::roles::{call_around, item_param, Role};
use ed_esd::esd_core::search::{calls_to, find, Hit, Usage};
use ed_esd::esd_core::{Condition, ConditionId, Editing, EsdModel, ObjectId, ScriptKind, State};
use sb_containers::DcxType;
use sb_contract::ProjectType;
use sb_io::SoulsFile;
use sb_scripts::Esd;
use serde_json::Value;

fn fixture(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests/fixtures/esd_core/text", name].iter().collect()
}

fn cases(name: &str) -> Vec<Value> {
    serde_json::from_slice(&std::fs::read(fixture(name)).unwrap()).unwrap()
}

/// The generated one.
fn catalog() -> KindCatalog {
    let text = std::fs::read_to_string(fixture("catalog.json")).unwrap();
    Catalog::parse(&text).unwrap().of(ScriptKind::Talk).unwrap().clone()
}

/// What the text is given for.
fn places() -> [Option<ArgDef>; 3] {
    let of = |name: &str| ArgDef { value_type: "enum".into(), enum_name: Some(name.into()), ..ArgDef::default() };
    [None, Some(of("ItemKind")), Some(of("Nope"))]
}

fn hex(code: &[u8]) -> String {
    code.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap()).collect()
}

/// The code in hex, or the error.
fn shown(result: Result<Vec<u8>, ParseError>) -> String {
    result.map_or_else(|error| format!("{} {}", error.key, error.position), |code| hex(&code))
}

fn lines(value: &Value) -> Vec<&str> {
    value.as_array().unwrap().iter().map(|line| line.as_str().unwrap()).collect()
}

#[test]
fn an_expression_has_the_text_of_csharp() {
    let catalog = catalog();
    let places = places();
    for case in cases("expressions.json") {
        let place = places[case["place"].as_u64().unwrap() as usize].as_ref();
        let code = unhex(case["code"].as_str().unwrap());
        let expr = Expr::decode(&code).unwrap();
        assert_eq!(expr.encode(), code, "{case}");
        let text = format(&expr, Some(&catalog), place);
        assert_eq!(text, case["text"], "{case}");
        assert_eq!(format(&expr, None, None), *case.get("without").unwrap_or(&case["text"]), "{case}");
        assert_eq!(expr.text(), case["plain"], "{case}");
        assert_eq!(hex(&canonical(&expr)), case["canonical"], "{case}");
        assert_eq!(shown(compile(&text, Some(&catalog), place)), case["compiled"], "{case}");
        let path = |path: &[usize]| path.iter().map(usize::to_string).collect::<Vec<_>>().join(".");
        let literals: Vec<_> = expr.literals().map(|(_, at)| path(&at)).collect();
        assert_eq!(literals, lines(&case["literals"]), "{case}");
        let calls: Vec<_> = expr.calls().iter().map(|call| call.function_id()).collect();
        assert_eq!(serde_json::to_value(calls).unwrap(), case["calls"], "{case}");
    }
}

#[test]
fn damaged_code_is_read_as_in_csharp() {
    let catalog = catalog();
    for case in cases("damaged.json") {
        let code = case["code"].as_str().unwrap();
        let expr = Expr::decode(&unhex(code));
        let text = expr.as_ref().map(|expr| format(expr, Some(&catalog), None));
        assert_eq!(text.as_deref(), case["text"].as_str(), "{case}");
        // C# changes a bit of some numbers that are NaN
        let is_nan = text.is_some_and(|text| text.contains("NaN"));
        let again = if is_nan { Some(code) } else { case["again"].as_str() };
        assert_eq!(expr.map(|expr| hex(&expr.encode())).as_deref(), again, "{case}");
    }
}

#[test]
fn text_gives_the_code_or_the_error_of_csharp() {
    let catalog = catalog();
    let places = places();
    for case in cases("texts.json") {
        let text = case["text"].as_str().unwrap();
        let result = &case["result"];
        assert_eq!(shown(compile(text, Some(&catalog), None)), *result, "{case}");
        let as_enum = shown(compile(text, Some(&catalog), places[1].as_ref()));
        assert_eq!(as_enum, *case.get("as_enum").unwrap_or(result), "{case}");
        let without = shown(compile(text, None, places[1].as_ref()));
        assert_eq!(without, *case.get("without").unwrap_or(result), "{case}");
    }
}

#[test]
fn edits_keep_the_bytes_that_csharp_keeps() {
    let catalog = catalog();
    for case in cases("edits.json") {
        let code = unhex(case["code"].as_str().unwrap_or_default());
        let path = || -> Vec<usize> { serde_json::from_value(case["path"].clone()).unwrap() };
        let text = || case["text"].as_str().unwrap();
        let op = || case["op"].as_i64().unwrap();
        let result = match case["edit"].as_str().unwrap() {
            "recompile" => Some(shown(recompile(&code, text(), Some(&catalog), None))),
            "replace" => {
                let by = Expr::decode(&unhex(case["by"].as_str().unwrap())).unwrap();
                replace_at(&code, &path(), by).as_deref().map(hex)
            }
            "wrap" => {
                let op = op() as u8;
                assert_eq!(wrap_default(op), case["by"], "{case}");
                let at = Expr::decode(&code).unwrap().at(&path()).cloned();
                at.and_then(|at| replace_at(&code, &path(), wrap(at, op))).as_deref().map(hex)
            }
            "set" => {
                let value = match (&case["number"], &case["real"], &case["words"]) {
                    (Value::Number(number), ..) => Literal::Int(number.as_i64().unwrap()),
                    (_, Value::Number(number), _) => Literal::Real(number.as_f64().unwrap()),
                    (.., text) => Literal::Text(text.as_str().unwrap().to_owned()),
                };
                set_literal(&code, &path(), value).as_deref().map(hex)
            }
            "default" => Some(hex(&Expr::default_of(text()).encode())),
            "call" => Some(hex(&new_call(catalog.function(op() as i32).unwrap()).encode())),
            other => panic!("{other}"),
        };
        assert_eq!(result.as_deref(), case["result"].as_str(), "{case}");
    }
}

fn or_none(text: &Option<String>) -> &str {
    text.as_deref().unwrap_or("~")
}

fn cased(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

/// Everything that a catalogue says, as the generator writes it.
fn dump(game: ProjectType, catalog: &KindCatalog) -> Vec<String> {
    let call = |def: &CallDef| {
        let (names, required) = (def.old_names.join(" "), def.required_args());
        let (name, comment) = (or_none(&def.name), or_none(&def.comment));
        format!("{name} old {names} comment {comment} seen {} required {required}", cased(def.seen))
    };
    let args = |def: &CallDef| {
        let arg = |arg: &ArgDef| {
            let (name, role, of) = (or_none(&arg.name), or_none(&arg.role), or_none(&arg.enum_name));
            let (optional, comment) = (cased(arg.optional), or_none(&arg.comment));
            let value_type = &arg.value_type;
            format!("arg {name} type {value_type} role {role} enum {of} optional {optional} comment {comment}")
        };
        def.args.iter().map(arg).collect::<Vec<_>>()
    };
    let mut lines = vec![catalog.kind.clone()];
    for ((bank, id), def) in &catalog.commands {
        lines.push(format!("command {bank}:{id} {}:{} {}", def.bank, def.id, call(def)));
        lines.extend(args(def));
    }
    for (id, def) in &catalog.functions {
        let returns = def.returns.clone().unwrap_or_default();
        let (name, value_type, of) =
            (or_none(&returns.name), or_none(&returns.value_type), or_none(&returns.enum_name));
        let (binary, text) = (cased(def.binary_return), function_name(*id, Some(catalog)));
        let returns = format!("returns {name} type {value_type} enum {of} binary {binary}");
        lines.push(format!("function {id} {} {} {returns} text {text}", def.id, call(def)));
        let id = |name| function_id(name, Some(catalog)).map_or("~".to_owned(), |id| id.to_string());
        let ids: Vec<_> = def.name.iter().chain(&def.old_names).map(|name| id(name)).collect();
        lines.push(format!("ids {}", ids.join(" ")));
        lines.extend(args(def));
    }
    for (name, def) in &catalog.enums {
        let values: Vec<_> = def.values.iter().map(|(value, name)| format!("{value}={name}")).collect();
        lines.push(format!("enum {name} {} {}", def.name, values.join(" ")));
    }
    lines.extend(roles(game, catalog));
    lines
}

fn role_name(role: Option<Role>) -> &'static str {
    match role {
        None => "None",
        Some(Role::EventFlag) => "EventFlag",
        Some(Role::Param(_)) => "Param",
        Some(Role::Item { .. }) => "Item",
        Some(Role::Text(_)) => "Text",
        Some(Role::Entity) => "Entity",
        Some(Role::Machine) => "Machine",
    }
}

fn roles(game: ProjectType, catalog: &KindCatalog) -> Vec<String> {
    let mut lines = Vec::new();
    for def in catalog.commands.values().chain(catalog.functions.values()) {
        for index in 0..=def.args.len() {
            let Some(role) = def.role(index, game) else { continue };
            let details = match role {
                Role::Param(params) => params.join(" "),
                Role::Item { selector } => selector.to_string(),
                Role::Text(fmg) => fmg.to_owned(),
                _ => String::new(),
            };
            lines.push(format!("{game:?} {} {index} {} {details}", def.id, role_name(Some(role))));
        }
    }
    lines
}

/// FNV-1a
fn hash(text: &str) -> String {
    let add = |hash: u64, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3);
    format!("{:016X}", text.bytes().fold(0xCBF2_9CE4_8422_2325, add))
}

#[test]
fn a_catalogue_is_read_as_in_csharp() {
    let catalog = catalog();
    let mut found = dump(ProjectType::ER, &catalog);
    found.extend(
        [ProjectType::DS1R, ProjectType::DB_NT, ProjectType::DB].iter().flat_map(|game| roles(*game, &catalog)),
    );
    let expected = cases("catalog_dump.json");
    assert_eq!(found.len(), expected.len());
    for (found, expected) in found.iter().zip(&expected) {
        assert_eq!(found, expected);
    }
    for case in cases("names.json") {
        let name = case["name"].as_str().unwrap();
        assert_eq!(function_id(name, Some(&catalog)), case["id"].as_i64(), "{case}");
        assert_eq!(function_id(name, None), case["without"].as_i64(), "{case}");
    }
    for case in cases("item_params.json") {
        assert_eq!(item_param(case["name"].as_str().unwrap()), case["param"].as_str(), "{case}");
    }
}

#[test]
fn the_catalogues_of_all_games_are_as_in_csharp() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/ESD");
    let kinds =
        [ScriptKind::Talk, ScriptKind::Chr, ScriptKind::Menu, ScriptKind::Event, ScriptKind::AI, ScriptKind::Other];
    let expected = cases("catalogues.json");
    let mut count = 0;
    for game in ProjectType::GAMES {
        let Some(catalog) = Catalog::load(game, &assets).unwrap() else { continue };
        for kind in kinds {
            let Some(of) = catalog.of(kind) else { continue };
            let case = expected.iter().find(|case| case["game"] == game as i64 && case["kind"] == kind.name());
            let case = case.unwrap_or_else(|| panic!("{game:?} {kind:?} isn't in C#"));
            assert_eq!(of.functions.len(), case["functions"], "{case}");
            let numbered = of.functions.iter().filter(|(id, def)| Some(function_name(**id, Some(of))) != def.name);
            let numbered: Vec<_> = numbered.map(|(id, _)| *id).collect();
            assert_eq!(serde_json::to_value(numbered).unwrap(), case["numbered"], "{case}");
            let lines = dump(game, of);
            assert_eq!(lines.len(), case["lines"], "{case}");
            assert_eq!(hash(&lines.join("\n")), case["hash"], "{case}");
            count += 1;
        }
    }
    assert_eq!(count, expected.len());
}

#[test]
fn a_value_is_an_argument_of_the_call_around_it() {
    // f2(3, op9A(4)) + 5
    let code = [0x42, SEPARATOR, 0x43, 0x44, 0x9A, 0x86, SEPARATOR, 0x45, 0x8C, 0xA1];
    let expr = Expr::decode(&code).unwrap();
    let call = expr.at(&[0, 0]).unwrap();
    assert_eq!(call_around(&expr, &[0, 0, 1]), Some((call, 0)));
    assert_eq!(call_around(&expr, &[0, 0, 2]), Some((call, 1)));
    for path in [&[][..], &[0], &[0, 0], &[0, 0, 0], &[0, 0, 0, 0], &[0, 0, 2, 0], &[1], &[1, 0], &[7]] {
        assert_eq!(call_around(&expr, path), None, "{path:?}");
    }
}

/// The blocks by their place in the file, as the generator numbers them.
fn numbers(esd: &EsdModel) -> HashMap<u32, usize> {
    fn number(esd: &EsdModel, id: ConditionId, order: &mut Vec<u32>) {
        let uid = id.uid();
        if !order.contains(&uid) {
            order.push(uid);
            order.extend(esd[id].pass.iter().map(|id| id.uid()));
            esd[id].subconditions.iter().for_each(|id| number(esd, *id, order));
        }
    }
    let mut order = Vec::new();
    for state in esd.machines().values().flat_map(|machine| machine.values()) {
        order.extend(esd[*state].commands().map(ObjectId::uid));
        esd[*state].conditions.iter().for_each(|id| number(esd, *id, &mut order));
    }
    order.into_iter().enumerate().map(|(index, uid)| (uid, index)).collect()
}

#[test]
fn search_and_checks_find_what_csharp_finds() {
    let catalog = catalog();
    for index in 0..9 {
        let data = std::fs::read(fixture(&format!("machines{index}.bin"))).unwrap();
        let mut last = 0;
        let mut new_id = || {
            last += 1;
            last
        };
        let mut esd = EsdModel::from_esd(&Esd::from_bytes(&data).unwrap(), DcxType::None, &mut new_id);
        let machines: Vec<i64> = esd.machines().keys().copied().collect();
        let mut edit = Editing::new(&mut esd, &mut new_id);
        for machine in machines {
            edit.remove_state(machine, 3);
        }
        let numbers = numbers(&esd);
        let hit = |Hit { machine, state, block, usage }: &Hit| {
            let usage = match usage {
                Usage::CallMachine => "call".to_owned(),
                Usage::CommandArg { index, role } => format!("arg {index} {}", role_name(*role)),
                Usage::FunctionArg { function, index, role } => format!("f{function} {index} {}", role_name(*role)),
                Usage::Test => "test".to_owned(),
            };
            format!("{machine} {state} #{} {usage}", numbers[&block.uid()])
        };
        let problem = |Problem { machine, state, block, kind }: &Problem| {
            let kind = match kind {
                ProblemKind::MissingTarget(target) => format!("MissingTarget {target}"),
                ProblemKind::MissingMachine(callee) => format!("MissingMachine {callee}"),
                ProblemKind::ArgCount { name, count, min, max } => format!("ArgCount {name} {count} {min} {max}"),
                ProblemKind::Undecoded => "Undecoded".to_owned(),
            };
            format!("{machine} {state} #{} {kind}", numbers[&block.uid()])
        };
        let problems = |found: Vec<Problem>| found.iter().map(problem).collect::<Vec<_>>();

        let case = &cases(&format!("machines{index}.json"))[0];
        let finds = case["finds"].as_array().unwrap();
        for (at, case) in finds.iter().enumerate() {
            let (value, flags) = (case["value"].as_i64().unwrap(), case["flags"].as_bool().unwrap());
            // The last one is without a catalogue
            let catalog = (at + 1 < finds.len()).then_some(&catalog);
            let hits = find(&esd, value, ProjectType::ER, catalog, flags);
            assert_eq!(hits.iter().map(hit).collect::<Vec<_>>(), lines(&case["hits"]), "{index} {value} {flags}");
        }
        for (target, calls) in [1, 5, 9, 77, 1 << 40].into_iter().zip(case["calls"].as_array().unwrap()) {
            assert_eq!(calls_to(&esd, target).iter().map(hit).collect::<Vec<_>>(), lines(calls), "{index} {target}");
        }
        assert_eq!(problems(check(&esd, Some(&catalog))), lines(&case["problems"]), "{index}");
        assert_eq!(problems(check(&esd, None)), lines(&case["without"]), "{index}");
        assert_eq!(problems(check_machine(&esd, 5, Some(&catalog))), lines(&case["of_machine"]), "{index}");
        assert_eq!(problems(check_machine(&esd, 77, Some(&catalog))), lines(&case["of_missing_machine"]), "{index}");
        for (expected, (id, machine)) in case["transitions"].as_array().unwrap().iter().zip(esd.machines()) {
            assert_eq!(*id, expected["machine"]);
            let counts = [0, 1, 2, 3, 40].map(|target| transitions_to(&esd, machine, target));
            assert_eq!(serde_json::to_value(counts).unwrap(), expected["to"], "{index} {id}");
        }
    }
}

/// Text of any depth is read or refused, and what is read can be written and read again.
#[test]
fn nesting_has_a_limit() {
    let too_deep = |position| Err::<Expr, _>(ParseError { key: "ESD_Text_Too_Deep", position });
    let read = |text: &str| parse(text, None, None);
    let brackets = |open: &str, count: usize, close: &str| format!("{}1{}", open.repeat(count), close.repeat(count));
    assert_eq!(read(&brackets("(", MAX_DEPTH, ")")), Ok(Expr::int(1)));
    assert_eq!(read(&brackets("(", MAX_DEPTH + 1, ")")), too_deep(MAX_DEPTH + 1));
    assert_eq!(read(&brackets("(", 1_000_000, ")")), too_deep(MAX_DEPTH + 1));
    assert_eq!(read(&"1 || 1 && 1 == 1 + 1 * (".repeat(100_000)), too_deep((MAX_DEPTH + 1) * 24));

    // Each of these makes the expression deeper too, and the number in the middle is a level
    for (open, close) in [("(r0 = ", ")"), ("arg[", "]"), ("op9A(", ")"), ("f1(", ")"), ("1 + (", ")")] {
        let deepest = MAX_DEPTH - 1;
        let text = brackets(open, deepest, close);
        let expr = read(&text).unwrap();
        // `arg[1]` in the middle is `arg1`
        assert_eq!(read(&format(&expr, None, None)).as_ref(), Ok(&expr));
        assert_eq!(Expr::decode(&expr.encode()), Some(expr));
        assert_eq!(read(&brackets(open, deepest + 1, close)), too_deep(0));
    }
    // Brackets beside each other don't add up
    let wide = (0..4).fold("1".to_owned(), |inner, _| format!("f1({})", vec![inner; 6].join(",")));
    assert!(read(&wide).is_ok());
    let row = |count: usize| vec!["1"; count].join(" + ");
    let deepest = compile(&row(MAX_DEPTH), None, None).unwrap();
    assert_eq!(read(&row(MAX_DEPTH + 1)), too_deep(0));
    assert_eq!(read(&row(1_000_000)), too_deep(0));

    // Neither do edits make one that can't be read
    let marked = [&[0x41, 0x41, 0x8C][..], &[SEPARATOR; 300], &[0xA1]].concat();
    let calls = |count| format!("1 + {}", brackets("f1(", count, ")"));
    assert!(recompile(&marked, &calls(198), None, None).is_ok_and(|code| Expr::decode(&code).is_some()));
    assert_eq!(recompile(&marked, &calls(199), None, None).map(drop), too_deep(0).map(drop));
    let innermost = vec![0; MAX_DEPTH - 1];
    assert_eq!(replace_at(&deepest, &innermost, wrap(Expr::int(1), 0x8C)), None);
    assert_eq!(replace_at(&deepest, &innermost, Expr::int(1)), Some(deepest));
}

/// In the code it is the end of a text.
#[test]
fn a_null_character_is_refused() {
    let error = ParseError { key: "ESD_Text_Bad_Char", position: 4 };
    assert_eq!(compile("\"\u{1F600}a\0b\"", None, None), Err(error));
    let code = compile("\"a\"", None, None).unwrap();
    assert_eq!(set_literal(&code, &[], Literal::Text("a\0b".to_owned())), None);
}

/// A damaged file can nest conditions as deep as it likes, and in themselves.
#[test]
fn conditions_in_circles_are_searched_once() {
    let mut esd = EsdModel::default();
    let mut last = 0;
    let mut new_id = || {
        last += 1;
        last
    };
    let mut edit = Editing::new(&mut esd, &mut new_id);
    let of =
        |subconditions| Condition { target: Some(7), subconditions, evaluator: vec![0x45, 0xA1], ..Default::default() };
    let first = edit.add_condition(of(Vec::new()));
    let mut outer = first;
    for _ in 1..100_000 {
        outer = edit.add_condition(of(vec![outer, outer]));
    }
    edit.condition_mut(first).subconditions.push(outer);
    edit.machines_mut().insert(1, Default::default());
    for id in 0..2 {
        let state = edit.add_state(State { conditions: vec![outer], ..State::default() });
        edit.insert_state(1, id, state, None);
    }
    let hits = find(&esd, 5, ProjectType::ER, None, false);
    assert_eq!(hits.len(), 100_000);
    assert!(hits.iter().all(|hit| hit.state == 0));
    assert_eq!(check(&esd, None).len(), 200_000);
    assert_eq!(transitions_to(&esd, esd.machine(1).unwrap(), 7), 100_000);
}
