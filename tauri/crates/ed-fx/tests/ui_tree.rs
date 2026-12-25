//! The tree of an effect, its inspector and its curves, as the page uses them.

#[path = "core/world.rs"]
#[allow(dead_code, reason = "the tests of the core use the rest")]
mod world;

use sb_contract::*;
use sb_settings::Settings;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use world::{bnd4, sample, Files, World};

fn call<R: DeserializeOwned>(world: &World, command: &str, args: Value) -> Result<R> {
    let call = Call { name: command.to_owned(), project: Some(world.id), args };
    Ok(serde_json::from_str(&world.host.call(call)?.into_json()?).unwrap())
}

fn task<R: DeserializeOwned>(world: &World, command: &str, args: Value) -> Result<R> {
    let task = call(world, command, args)?;
    Ok(serde_json::from_str(&world.host.shared.tasks().wait(task)?.into_json()?).unwrap())
}

fn rows(world: &World, args: Value) -> Vec<Value> {
    let mut args = args;
    args["view"] = json!(0);
    let opened: Value = call(world, "list/open", json!({ "source": "fx/tree", "args": args })).unwrap();
    let window = json!({ "list": opened["list"], "first": 0, "count": 1000 });
    let window: Value = call(world, "list/window", window).unwrap();
    window["rows"].as_array().unwrap().clone()
}

/// The labels, with two spaces for each level.
fn labels(world: &World, args: Value) -> Vec<String> {
    let label = |row: &Value| {
        let depth = row["depth"].as_u64().unwrap() as usize;
        format!("{}{}", "  ".repeat(depth), row["cells"][0].as_str().unwrap())
    };
    rows(world, args).iter().map(label).collect()
}

fn newer(name: &str) -> World {
    let data = sample(name);
    let path = r"N:\GR\data\INTERROOT_win64\sfx\effect\f000000300.fxr";
    let files = Files::from([("game/sfx/sfxbnd_commoneffects.ffxbnd.dcx".to_owned(), bnd4(&[(300, path, &data)]))]);
    let world = World::unread(ProjectType::ER, &files);
    task::<()>(&world, "fx/index", json!(null)).unwrap();
    call::<Value>(&world, "fx/view/go", json!({ "view": 0, "id": 300 })).unwrap();
    world
}

/// The first effect of a fixture's project, with other contents.
fn older(project: &str, name: &str) -> World {
    let world = World::of(project);
    let (id, doc) = world.read(|bank| bank.effects().map(|entry| (entry.effect_id(), entry.id())).next().unwrap());
    world.put(doc, &sample(name));
    call::<Value>(&world, "fx/view/go", json!({ "view": 0, "id": id })).unwrap();
    world
}

fn select(world: &World, item: i64) {
    call::<Value>(world, "fx/view/select-item", json!({ "view": 0, "item": item })).unwrap();
}

fn info(world: &World) -> Value {
    call(world, "fx/tree/info", json!({ "view": 0 })).unwrap()
}

fn content(world: &World) -> Value {
    call::<Value>(world, "fx/inspector", json!({ "view": 0 })).unwrap()["content"].take()
}

/// The value of the selected action with this name.
fn value(world: &World, name: &str) -> Value {
    let mut content = content(world);
    let values = content["values"].as_array_mut().unwrap();
    values.iter_mut().find(|value| value["name"] == name).unwrap().take()
}

fn curve_with(world: &World, edit: Value) -> Value {
    call(world, "fx/curve", json!({ "view": 0, "edit": edit })).unwrap()
}

fn curve(world: &World) -> Value {
    curve_with(world, Value::Null)
}

fn part_of(row: &Value) -> Value {
    serde_json::from_str(row["cells"][5].as_str().unwrap()).unwrap()
}

fn set(world: &World, change: impl FnOnce(&mut Settings)) {
    world.host.shared.update::<Settings, _>(change);
}

const TREE: [&str; 21] = [
    "States (3)",
    "  State 0 (start) (preview)",
    "  State 1",
    "  State 2",
    "Root (3): PointSprite",
    "  LevelsOfDetailThresholds: LevelsOfDetailThresholds",
    "  StateConfigMap: StateConfigMap (raw)",
    "  Basic Config (states 0, 2)",
    "    Action 384",
    "    Action 347",
    "    Action 558",
    "    Appearance: PointSprite",
    "    Appearance: PointSprite",
    "    Appearance: PointSprite",
    "    Appearance: PointSprite",
    "    Appearance: PointSprite",
    "    Appearance: PointSprite",
    "    Appearance: PointSprite",
    "    Appearance: PointSprite",
    "  Proxy → f000507023",
    "  Basic Node (1)",
];

#[test]
fn the_tree_has_the_parts_of_an_effect() {
    let world = newer("rich_ER.fxr");
    let all = labels(&world, json!({}));
    assert_eq!(all[..21], TREE);
    assert_eq!(all[21..], ["  Levels of Detail (2)"]);

    // Closed parts are opened by what is selected in them
    assert_eq!(info(&world)["selected"], Value::Null);
    select(&world, 28);
    assert_eq!(labels(&world, json!({})), all);
    let selected = info(&world);
    assert_eq!((&selected["row"], &selected["selected"]["name"]), (&json!(28), &json!("Levels of Detail")));
    let row = rows(&world, json!({})).into_iter().find(|row| row["id"] == 28).unwrap();
    assert_eq!((&row["selected"], &row["open"]), (&json!(true), &json!(false)));
    call::<Value>(&world, "fx/tree/fold", json!({ "view": 0, "row": 28, "open": true })).unwrap();
    let open = labels(&world, json!({}));
    assert!(open.len() > all.len());
    call::<Value>(&world, "fx/tree/fold", json!({ "view": 0, "row": 28, "open": false })).unwrap();
    let inner =
        rows(&world, json!({ "text": "basic" })).into_iter().find(|row| part_of(row)["kind"] == "Node").unwrap();
    select(&world, inner["id"].as_i64().unwrap());
    assert!(rows(&world, json!({})).iter().any(|row| row["id"] == inner["id"] && row["selected"] == true));

    // What a search finds is under its parents
    let found = labels(&world, json!({ "text": "basic node" }));
    assert_eq!(found, ["Root (3): PointSprite", "  Basic Node (1)", "  Levels of Detail (2)", "    Basic Node"]);
    assert_eq!(labels(&world, json!({ "text": "nothing" })), [""; 0]);
}

#[test]
fn the_settings_decide_what_the_tree_says() {
    let world = newer("rich_ER.fxr");
    let root = |world: &World| rows(world, json!({})).into_iter().find(|row| row["id"] == 1).unwrap();
    assert_eq!(root(&world)["cells"][0], "Root (3): PointSprite");
    assert!(root(&world)["cells"][3].as_str().unwrap().contains("the effect has 3 states"));
    set(&world, |settings| {
        settings.fx_editor.FxEditor_EffectTree_Show_Summaries = false;
        settings.fx_editor.FxEditor_EffectTree_Show_Checks = false;
    });
    assert_eq!(root(&world)["cells"][0], "Root (3)");
    assert_eq!(root(&world)["cells"][3], "");

    call::<Value>(&world, "fx/view/preview-state", json!({ "view": 0, "state": 1 })).unwrap();
    assert_eq!(labels(&world, json!({}))[1..3], ["  State 0 (start)", "  State 1 (preview)"]);

    // A note is said with its node
    let doc = info(&world)["doc"].clone();
    call::<Value>(&world, "fx/notes/set", json!({ "doc": doc, "node": 18, "text": "sparks" })).unwrap();
    let node = rows(&world, json!({})).into_iter().find(|row| row["id"] == 18).unwrap();
    assert_eq!((&node["cells"][4], &part_of(&node)["note"]), (&json!("sparks"), &json!("sparks")));
}

#[test]
fn nodes_can_be_hidden() {
    let world = newer("rich_ER.fxr");
    let show = |node: Value, how: &str| {
        call::<Value>(&world, "fx/tree/show", json!({ "view": 0, "node": node, "how": how })).unwrap();
        let nodes = rows(&world, json!({})).into_iter().map(|row| part_of(&row)).filter(|part| part["kind"] == "Node");
        nodes.filter(|node| node["isHidden"] == true).map(|node| node["item"].as_i64().unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(show(json!(18), "Hide"), [18]);
    // What is below it is dimmed with it
    let dimmed = rows(&world, json!({ "text": "basic node" })).iter().filter(|row| row["cells"][1] == "1").count();
    assert_eq!(dimmed, 1);
    assert_eq!(show(json!(28), "Solo"), [16, 18]);
    assert_eq!(show(json!(16), "Show"), [18]);
    assert_eq!(show(Value::Null, "Hide"), [16, 18, 28]);
    assert_eq!(show(Value::Null, "Show"), [0; 0]);
}

#[test]
fn the_inspector_shows_the_selected_part() {
    let world = newer("rich_ER.fxr");
    assert_eq!(call::<Value>(&world, "fx/inspector", json!({ "view": 0 })).unwrap(), Value::Null);
    select(&world, 1);
    let text = "Root: 1 configs, 2 actions, 3 child nodes.";
    assert_eq!(content(&world), json!({ "kind": "Node", "text": text, "lists": null }));
    select(&world, 4);
    assert_eq!(content(&world), json!({ "kind": "Config", "text": "Basic Config: 11 actions." }));

    // An exit shows its state
    select(&world, 46);
    let state = content(&world);
    assert_eq!((&state["index"], &state["exit"], &state["states"]), (&json!(0), &json!(46), &json!(3)));
    let exit = &state["exits"][0];
    assert_eq!(exit["name"], "State Time < 6.54225 → end");
    assert_eq!(exit["condition"]["operators"], json!(["==", "!=", "<", "<="]));
    let sides: Vec<_> = exit["condition"]["parts"].as_array().unwrap().iter().map(|side| &side["sideType"]).collect();
    assert_eq!(sides, [&json!(-1), &json!(-4)]);
    select(&world, 47);
    assert_eq!(content(&world)["changed"], 1);

    select(&world, 2);
    let action = content(&world);
    assert_eq!(action["title"], "LevelsOfDetailThresholds (133)");
    assert_eq!((&action["rawReason"], &action["raw"]), (&Value::Null, &Value::Null));
    assert!(action["description"].is_string());
    assert_eq!(value(&world, "threshold1")["content"], json!({ "kind": "Integer", "value": 1 }));
    set(&world, |settings| {
        settings.fx_editor.FxEditor_Inspector_Show_Descriptions = false;
        settings.fx_editor.FxEditor_Inspector_Show_Raw = true;
    });
    let action = content(&world);
    assert_eq!((&action["description"], &action["rawReason"]), (&Value::Null, &Value::Null));
    assert_eq!(action["values"], json!([]));
    assert!(!action["raw"]["lines"].as_array().unwrap().is_empty());
    // An action without a layout has only its data
    select(&world, 6);
    assert_eq!(content(&world)["raw"]["words"][0]["rows"][0], json!(["0x0000029A", "666", "9.33265E-43"]));
}

#[test]
fn older_effects_have_other_parts() {
    let world = older("ds1", "ds1_nodes.bin");
    assert_eq!(
        labels(&world, json!({}))[..4],
        ["Root", "  States (2)", "    State 0 (start) (preview)", "    State 1"]
    );
    assert_eq!(info(&world)["isOlder"], true);
    select(&world, 17);
    let state = content(&world);
    assert_eq!((&state["isNewer"], &state["states"]), (&json!(false), &json!(2)));
    let exit = &state["exits"][0];
    assert_eq!((&exit["name"], &exit["condition"]["sideType"]), (&json!("Operand 38 → state 0"), &Value::Null));
    select(&world, 6);
    assert_eq!(content(&world)["actions"].as_array().unwrap().len(), 2);

    let world = older("ds2_files", "ds2_random8.bin");
    select(&world, 1);
    let lists = content(&world)["lists"].take();
    assert_eq!(lists[1], json!({ "kind": "Textures", "ids": [-2_147_483_648_i32, 12334, 38863] }));
}

/// The third value of the first action: two steps.
fn with_curve() -> World {
    let world = newer("view_ER.fxr");
    set(&world, |settings| settings.fx_editor.FxEditor_Live_Preview = true);
    select(&world, 3);
    assert_eq!(curve(&world), Value::Null);
    call::<Value>(&world, "fx/view/select-property", json!({ "view": 0, "name": "speedZ" })).unwrap();
    world
}

fn edit(world: &World, edit: Value, is_live: bool) -> Result<Value> {
    let shown = curve(world);
    let args = json!({
        "view": 0, "doc": shown["doc"], "action": shown["action"], "value": shown["value"], "edit": edit, "isLive": is_live,
    });
    call(world, "fx/curve/edit", args)
}

#[test]
fn the_curve_editor_shows_the_curve_of_a_value() {
    let world = with_curve();
    let shown = curve(&world);
    assert_eq!(shown["title"], "NodeAcceleration: Speed Z");
    assert_eq!(shown["argument"], "nothing: the value at time 0 is used");
    assert_eq!(shown["functions"], json!(["Constant", "Stepped", "Linear", "Bezier", "Hermite"]));
    assert_eq!(shown["curve"]["function"], "Stepped");
    let line = shown["graph"]["lines"][0].as_array().unwrap();
    assert_eq!((line.len(), &line[0], &line[255]), (256, &json!(-5.108702), &json!(0.37521064)));
    assert_eq!((&shown["modifiers"], &shown["graph"]["bands"]), (&json!([]), &json!([])));
    assert_eq!(content(&world)["property"], "speedZ");
    assert_eq!(value(&world, "speedZ")["content"]["summary"], "Stepped, 2 keys");

    select(&world, 4);
    assert_eq!(curve(&world), Value::Null);
}

#[test]
fn a_curve_is_edited_key_by_key() {
    let world = with_curve();
    let keys = |shown: &Value| {
        let keys = shown["curve"]["keys"].as_array().unwrap();
        keys.iter().map(|key| (key["position"].clone(), key["value"][0].clone())).collect::<Vec<_>>()
    };
    let before = keys(&curve(&world));
    // Past the other key they change places, and a time before 0 is 0
    let drag = |position: f64| json!({ "kind": "drag", "component": 0, "key": 0, "position": position, "value": 2.5 });
    assert_eq!(keys(&curve_with(&world, drag(2.0))), [before[1].clone(), (json!(2.0), json!(2.5))]);
    assert_eq!(keys(&curve(&world)), before);
    assert_ne!(edit(&world, drag(3.0), true).unwrap(), Value::Null);
    assert_eq!(keys(&curve(&world))[1], (json!(3.0), json!(2.5)));
    // The live one is taken back first
    edit(&world, drag(-1.0), false).unwrap();
    assert_eq!(keys(&curve(&world)), [(json!(0.0), json!(2.5)), before[1].clone()]);
    world.undo();
    assert_eq!(keys(&curve(&world)), before);

    set(&world, |settings| settings.fx_editor.FxEditor_Live_Preview = false);
    assert_eq!(edit(&world, drag(3.0), true).unwrap(), Value::Null);
    assert_eq!(keys(&curve(&world)), before);

    let run = |change: Value| edit(&world, change, false).unwrap();
    run(json!({ "kind": "position", "component": 0, "key": 1, "position": 1 }));
    run(json!({ "kind": "values", "component": 0, "key": 0, "part": "Value", "values": [4] }));
    run(json!({ "kind": "position", "component": 0, "key": 0, "position": 0.5 }));
    run(json!({ "kind": "addKey", "component": 0, "position": null }));
    assert_eq!(keys(&curve(&world))[2], (json!(1.5), before[1].1.clone()));
    run(json!({ "kind": "removeKey", "component": 0, "key": 1 }));
    run(json!({ "kind": "loop", "repeats": true }));
    let shown = curve(&world);
    assert_eq!((&shown["curve"]["repeats"], &shown["graph"]["span"]), (&json!(true), &json!(3.0)));
    // Only some curves have tangents
    let tangent = json!({ "kind": "values", "component": 0, "key": 0, "part": "After", "values": [1] });
    assert!(edit(&world, tangent.clone(), false).is_err());
    run(json!({ "kind": "function", "function": "Bezier" }));
    run(tangent);
    assert_eq!(curve(&world)["curve"]["keys"][0]["after"], json!([1.0]));
    run(json!({ "kind": "function", "function": "Constant" }));
    run(json!({ "kind": "constant", "values": [7] }));
    assert_eq!(value(&world, "speedZ")["content"]["values"], json!([7.0]));
    for wrong in [
        json!({ "kind": "constant", "values": [1, 2] }),
        json!({ "kind": "removeKey", "component": 0, "key": 0 }),
        json!({ "kind": "addKey", "component": 0, "position": 1 }),
    ] {
        assert!(edit(&world, wrong, false).is_err());
    }
}

#[test]
fn modifiers_have_bands_in_the_graph() {
    let world = with_curve();
    let doc = info(&world)["doc"].clone();
    let change = |edit: Value| {
        let path = json!({ "index": 3 });
        let args = json!({ "view": 0, "doc": doc, "action": 3, "path": path, "edit": edit });
        call::<Value>(&world, "fx/value/modifier", args).unwrap();
    };
    change(json!({ "kind": "add", "modifierType": 24 }));
    change(json!({ "kind": "range", "index": 0, "range": 0, "values": [-1] }));
    change(json!({ "kind": "range", "index": 0, "range": 1, "values": [2] }));
    change(json!({ "kind": "add", "modifierType": 38 }));
    let shown = curve(&world);
    let ranges = json!([{ "name": "Minimum", "values": [-1.0] }, { "name": "Maximum", "values": [2.0] }]);
    let [random, external] = [&shown["modifiers"][0], &shown["modifiers"][1]];
    assert_eq!(
        (&random["name"], &random["ranges"], &random["external"]),
        (&json!("RandomRange"), &ranges, &Value::Null)
    );
    assert_eq!(random["seeds"].as_array().unwrap().len(), 1);
    assert_eq!((&external["name"], &external["external"]), (&json!("ExternalValue1"), &json!(0)));
    assert!(external["factor"].is_object());
    let bands = shown["graph"]["bands"].as_array().unwrap();
    assert_eq!((bands.len(), &bands[0]["name"]), (1, &json!("RandomRange X")));
    assert_eq!((&bands[0]["low"][255], &bands[0]["high"][255]), (&json!(-0.62478936), &json!(2.3752108)));
    assert_eq!(value(&world, "speedZ")["modifiers"], json!(["RandomRange", "ExternalValue1"]));
}

fn model() -> Vec<u8> {
    let cases: Vec<Value> = world::fixture("imports");
    let case = cases.iter().find(|case| case["Game"] == "ER" && case["Kind"] == "model").unwrap();
    world::from_base64(case["Samples"][0].as_str().unwrap())
}

#[test]
fn a_model_is_imported_for_a_value() {
    let model = model();
    let own: [(i32, &str, &[u8]); 2] =
        [(0, "f000000300.fxr", &sample("view_ER.fxr")), (200_000, "s00007.flver", &model)];
    let common = "game/sfx/sfxbnd_commoneffects.ffxbnd.dcx".to_owned();
    let world = World::new(ProjectType::ER, &[(common, bnd4(&own))].into());
    call::<Value>(&world, "fx/view/go", json!({ "view": 0, "id": 300 })).unwrap();
    let doc = world.main(300);
    let files = |text: &str| {
        let args = json!({ "doc": doc, "kind": "Model", "textureType": null, "text": text, "exact": false });
        let opened: Value = call(&world, "list/open", json!({ "source": "fx/resource/files", "args": args })).unwrap();
        let window = json!({ "list": opened["list"], "first": 0, "count": 100 });
        let window: Value = call(&world, "list/window", window).unwrap();
        window["rows"].as_array().unwrap().iter().map(|row| row["cells"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(files(""), [json!(["s00007", "7", "1", "1", ""])]);

    let path = world.folder.join("s00042.flver");
    std::fs::write(&path, &model).unwrap();
    let suggested: Value = call(&world, "fx/resource/suggest", json!({ "path": path })).unwrap();
    assert_eq!(suggested["id"], 42);
    let resource = |id: i32| json!({ "doc": doc, "kind": "Model", "id": id, "textureType": null });
    let plan = |id| call::<Value>(&world, "fx/resource/plan", resource(id)).unwrap();
    assert_eq!((&plan(42)["file"], &plan(42)["replaces"]), (&json!("s00042.flver"), &json!(0)));
    assert_eq!(plan(7)["replaces"], 1);
    let file: String = task(&world, "fx/resource/import", json!({ "resource": resource(42), "path": path })).unwrap();
    assert_eq!(file, "s00042.flver");
    assert_eq!(files("42"), [json!(["s00042", "42", "1", "1", "1"])]);

    for (text, id) in [("s00042.flver", json!(42)), (" 7 ", json!(7)), ("model", Value::Null)] {
        assert_eq!(call::<Value>(&world, "fx/resource/id", json!({ "text": text })).unwrap(), id);
    }

    // The value says which file it is
    let shown = rows(&world, json!({}));
    let action = shown.iter().find(|row| part_of(row)["actionType"] == 605).unwrap()["id"].as_i64().unwrap();
    select(&world, action);
    let model = value(&world, "model");
    let set = |id: i32| {
        let kind = if model["content"]["isCurve"] == true { "Constant" } else { "Numbers" };
        let args = json!({
            "view": 0, "doc": doc, "action": action, "path": { "index": model["index"] }, "value": { "kind": kind, "value": [id] },
        });
        call::<Value>(&world, "fx/value/set", args).unwrap();
        let resource = value(&world, "model")["content"]["resource"].take();
        (resource["file"].clone(), resource["state"].clone())
    };
    assert_eq!(set(42), (json!("s00042.flver"), json!("Pending")));
    assert_eq!(set(7), (json!("s00007.flver"), json!("Found")));
    assert_eq!(set(8), (json!("s00008.flver"), json!("Missing")));
}

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let (rich, view, small) = (sample("rich_ER.fxr"), sample("view_ER.fxr"), sample("small_ER.fxr"));
    let model = model();
    let name = |id: i32| format!(r"N:\GR\data\INTERROOT_win64\sfx\effect\f{id:09}.fxr");
    let names = [300, 301, 507_023].map(name);
    let files: [(i32, &str, &[u8]); 4] = [
        (300, &names[0], &rich),
        (301, &names[1], &view),
        (507_023, &names[2], &small),
        (200_000, r"N:\GR\data\INTERROOT_win64\sfx\model\s00007\s00007.flver", &model),
    ];
    let data = bnd4(&files);
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tree_project");
    let path = folder.join("game/sfx/sfxbnd_commoneffects.ffxbnd.dcx");
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &data).unwrap();
    }
    assert!(std::fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
}
