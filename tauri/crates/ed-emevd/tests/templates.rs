//! Templates, filled and made, as in C# (parity-app/Generators/ScriptEmevdTemplates.cs), and what the page asks for.

#[path = "../../sb-settings/tests/common/fixture_json.rs"]
mod fixture_json;
mod world;

use std::path::Path;

use ed_emevd::emevd_core::{ClipLine, EmevdTemplate, Layouts, Script};
use ed_emevd::tools::templates::{
    build, build_all, expand, from_lines, keep, make_event, outline, repeat_hazards, Fill, FillMode,
};
use sb_scripts::emevd::EmevdCatalog;
use sb_scripts::tae::ParamValue;
use sb_settings::settings::json as files_json;
use serde::Deserialize;
use serde_json::{json, Value as Json};
use world::World;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OfTemplate {
    made: Made,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Made {
    hazard: String,
    lines: String,
    template: String,
    outline: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    fills: Vec<String>,
    problem: Option<String>,
    copies: Option<String>,
    kept: Option<String>,
    lines: Option<String>,
}

fn hash(text: &str) -> String {
    let hash =
        text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("#{hash:016x}")
}

#[track_caller]
fn assert_text(found: &str, expected: &str, at: &str) {
    let is_same = found == expected || expected.starts_with('#') && hash(found) == expected;
    assert!(is_same, "{at}\n   found {found}\nexpected {expected}");
}

fn values(copies: &[Vec<f64>]) -> String {
    let number = |value: &f64| ParamValue::F64(*value).to_string();
    let copies: Vec<_> = copies.iter().map(|values| values.iter().map(number).collect::<Vec<_>>().join(",")).collect();
    copies.join(" ")
}

fn text(line: &ClipLine) -> String {
    let mut text = format!("{}.{}", line.bank, line.id);
    if !line.args.is_empty() {
        text += ":";
        text.extend(line.args.iter().map(|byte| format!("{byte:02X}")));
    }
    text += &line.layer.map(|layer| format!("/{layer}")).unwrap_or_default();
    text.extend(line.params.iter().map(|of| format!("<{},{},{},{}", of.target, of.source, of.size, of.unk_id)));
    text
}

fn fill(text: &str) -> Fill {
    let parts: Vec<_> = text.split('|').map(str::to_owned).collect();
    let empty = String::new;
    let [value, from, to, step, list] = [empty(), empty(), empty(), empty(), empty()];
    let base = Fill { mode: FillMode::Value, value, from, to, step, list };
    match &parts[..] {
        [mode, value] if mode == "Value" => Fill { value: value.clone(), ..base },
        [mode, list] if mode == "List" => Fill { mode: FillMode::List, list: list.clone(), ..base },
        [mode, from, to, step] if mode == "Range" => {
            Fill { mode: FillMode::Range, from: from.clone(), to: to.clone(), step: step.clone(), ..base }
        }
        [_, from, step] => Fill { mode: FillMode::Counter, from: from.clone(), step: step.clone(), ..base },
        _ => panic!("{text}"),
    }
}

#[test]
fn templates_are_filled_and_made_as_in_csharp() {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Set {
        templates: Vec<EmevdTemplate>,
    }
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let assets = here.join("../../../src/Smithbox.Data/Assets/EMEVD");
    let mut games = 0;
    for file in std::fs::read_dir(here.join("tests/fixtures/emevd_templates")).unwrap() {
        let file = file.unwrap();
        let game = file.file_name().into_string().unwrap();
        let read =
            |folder: &str| files_json::decode(&std::fs::read(assets.join(folder).join(&game)).unwrap()).into_owned();
        let theirs: Vec<OfTemplate> = serde_json::from_slice(&std::fs::read(file.path()).unwrap()).unwrap();
        let catalog = EmevdCatalog::from_json(&read("Layouts")).unwrap();
        let set: Set = serde_json::from_str(&read("Templates")).unwrap();
        // For games with many of them only some are there
        let every = set.templates.len().div_ceil(theirs.len());
        let templates: Vec<_> = set.templates.iter().step_by(every).collect();
        assert_eq!(templates.len(), theirs.len(), "{game}");
        let layouts = Layouts::new(&catalog, false);
        for (template, theirs) in templates.into_iter().zip(theirs) {
            let at = format!("{game}: {}", template.name.as_deref().unwrap());
            let event = make_event(template, 1000, &build(template, &[]).unwrap());
            let script = Script::new(layouts, &event);
            let hazards: Vec<_> =
                repeat_hazards(layouts, template).iter().map(|hazard| format!("{hazard:?}")).collect();
            let hazards = if hazards.is_empty() { "None".to_owned() } else { hazards.join(", ") };
            assert_eq!(hazards, theirs.made.hazard, "{at}");
            assert_eq!(outline(&script), theirs.made.outline, "{at}");
            let lines: Vec<_> = theirs.made.lines.split(',').map(|line| line.parse().unwrap()).collect();
            let made = from_lines(&script, &lines, "made");
            let made = files_json::to_string(&made, files_json::Encoder::Default).unwrap();
            assert_text(&fixture_json::with_lf(&made), &theirs.made.template, &at);

            for case in theirs.cases {
                let at = format!("{at}: {:?}", case.fills);
                let fills: Vec<_> = case.fills.iter().map(|text| fill(text)).collect();
                let copies = match expand(template, &fills) {
                    Ok(copies) => copies,
                    Err(problem) => {
                        assert_eq!((Some(problem), None), (case.problem, case.copies), "{at}");
                        continue;
                    }
                };
                assert_text(&values(&copies), &case.copies.unwrap(), &at);
                let kept = match fills.is_empty() {
                    true => copies.clone(),
                    false => keep(template, &fills, copies.clone(), 0, |value| value as i64 % 3 != 0),
                };
                assert_text(&values(&kept), &case.kept.unwrap(), &at);
                match build_all(template, &copies) {
                    Ok(lines) => {
                        let lines: Vec<_> = lines.iter().map(text).collect();
                        assert_text(&lines.join(" "), case.lines.as_deref().unwrap_or("null"), &at);
                    }
                    Err(problem) => assert_eq!((Some(problem), None), (case.problem, case.lines), "{at}"),
                }
            }
        }
        games += 1;
    }
    assert_eq!(games, 11);
}

/// A template with some fields, by its name.
fn template(world: &World, name: &str) -> Json {
    let all = world.call("emevd/templates", json!(null));
    let all = all["templates"].as_array().unwrap();
    all.iter().find(|template| template["name"] == name).unwrap_or_else(|| panic!("{name} isn't there")).clone()
}

fn args(template: &Json, fills: &[Json]) -> Json {
    json!({ "view": 0, "template": template["id"], "fills": fills, "only": null })
}

fn with(mut args: Json, more: Json) -> Json {
    args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    args
}

#[test]
fn a_template_is_saved_filled_and_taken_away() {
    let world = World::at("10002000");
    let load = || world.run("emevd/templates/load", json!(null)).unwrap();
    assert!(world.call("emevd/templates", json!(null)).is_null());
    load();
    let shipped = world.call("emevd/templates", json!(null))["templates"].as_array().unwrap().len();
    assert_eq!(shipped, 25);

    // END IF Event Flag and the goto after it
    world.select(4, "One");
    let save = |name: &str, selected: bool| {
        world.run("emevd/templates/save", json!({ "view": 0, "name": name, "selected": selected }))
    };
    let id = save(" Mine ", true).unwrap();
    let mine = template(&world, "Mine");
    assert_eq!((&mine["id"], &mine["own"], &mine["lines"]), (&id, &json!(true), &json!(1)));
    assert_eq!(mine["link"], "emevd/select/m10_00_00_00/10002000");
    assert!(mine["description"].as_str().unwrap().starts_with("Saved from m10_00_00_00 event 10002000. "));
    let field = &mine["fields"][0];
    assert_eq!((&field["name"], &field["role"]), (&json!("Target Event Flag ID"), &json!("EventFlag")));
    assert_eq!(field["fill"]["value"], "71");
    let check = |name: &str| world.call("emevd/templates/check-name", json!(name));
    assert_eq!([check("mine"), check("yours"), check(" ")], [json!("Taken"), json!("Free"), json!("Empty")]);
    assert_eq!(save("Mine", false).unwrap_err(), "A project template named Mine already exists.");

    // Three copies after the selected line
    let mut range = field["fill"].clone();
    range["mode"] = json!("Range");
    range["to"] = json!("75");
    range["step"] = json!("2");
    let of = args(&mine, &[range.clone()]);
    let filled = world.call("emevd/templates/filled", of.clone());
    assert_eq!([&filled["copies"], &filled["lines"], &filled["skipped"]], [&json!(3), &json!(3), &json!(0)]);
    assert_eq!(filled["values"], json!([{ "name": "Target Event Flag ID", "text": "71, 73, 75" }]));
    assert_eq!(filled["hazards"], json!(["Ends"]));
    assert!(filled["problem"].is_null() && filled["filter"].is_null());
    let flags = || -> Vec<Json> {
        let script = world.script();
        let lines = script["lines"].as_array().unwrap().iter();
        lines.filter(|line| line["key"] == "1003[02]").map(|line| line["args"][3]["text"].clone()).collect()
    };
    let before = flags();
    world.call("emevd/templates/insert-lines", of.clone());
    assert_eq!(flags(), ["X0_4", "71", "71", "73", "75"]);
    assert_eq!(world.selected(), (vec![5, 6, 7], Some(5)));
    world.undo();
    assert_eq!(flags(), before);

    // An event for each copy, as one step
    let insert = |id: i64, per_copy: bool| {
        world.try_call("emevd/templates/insert-events", with(of.clone(), json!({ "id": id, "perCopy": per_copy })))
    };
    let names = world.names("events");
    let last = json!({ "file": world.of_view("emevd/view")["file"]["file"], "first": 10_002_099, "count": 3 });
    assert_eq!(world.call("emevd/templates/last-id", last)["id"], 10_002_102);
    insert(10_002_099, true).unwrap();
    let now = world.names("events");
    assert_eq!(now[2..5], ["10002099", "10002101", "10002102"].map(str::to_owned), "10002100 is there already");
    assert_eq!((now.len(), &world.script()["id"]), (names.len() + 3, &json!(10_002_099)));
    world.undo();
    assert_eq!(world.names("events"), names);
    world.show("10002000");
    insert(5, false).unwrap();
    assert_eq!((flags().len(), world.script()["id"].clone()), (3, json!(5)));
    world.undo();
    assert!(insert(0, false).is_err(), "the ID is taken");

    range["step"] = json!("0");
    let filled = world.call("emevd/templates/filled", args(&mine, &[range.clone()]));
    assert_eq!(filled["problem"], "Target Event Flag ID: step '0' must be a number other than 0");
    assert!(world.try_call("emevd/templates/insert-lines", args(&mine, &[range])).is_err());

    world.run("emevd/templates/archive", json!({ "template": id })).unwrap();
    assert_eq!(world.call("emevd/templates", json!(null))["templates"].as_array().unwrap().len(), shipped);
    assert_eq!(check("mine"), "Free");
}
