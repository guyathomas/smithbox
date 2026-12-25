//! The windows on the small cutscenes that C# was tried with.

mod world;

use std::fs;
use std::path::Path;

use ed_cutscene::core::bank::CutsceneEditor;
use ed_cutscene::ui;
use sb_contract::*;
use serde_json::{json, Value};
use world::{fixture, from_base64, list, text, world_of, World};

#[test]
fn bindings() {
    assert_bindings("ed-cutscene/ui", ui::register);
}

/// A cutscene, and a character that C# saved, of the tests of the Animation Editor.
fn project_files() -> Vec<(String, Vec<u8>)> {
    let case = &fixture("files.json")[0];
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ed-animation/tests/fixtures/session_er.json");
    let session: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let files = session["Files"].as_object().unwrap().iter();
    let mut files: Vec<_> = files.map(|(path, data)| (path.clone(), from_base64(text(data)))).collect();
    files.push((format!("game/{}", text(&case["Path"])), from_base64(text(&case["Data"]))));
    files
}

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project");
    for (name, data) in project_files() {
        let path = folder.join(name);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &data).unwrap();
        }
        assert!(fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
    }
}

/// The view with its first cut shown.
fn shown() -> World {
    let (world, _) = world_of(&fixture("files.json")[0]);
    world.project(|project| CutsceneEditor.navigate(project, &["select", "s10_00_0010", "0"])).unwrap();
    world.task("cutscene/view/read", view());
    world
}

fn view() -> Value {
    json!({ "view": 0 })
}

/// `more` with the view.
fn of_view(mut more: Value) -> Value {
    more["view"] = json!(0);
    more
}

fn timeline(world: &World) -> Value {
    world.call("cutscene/timeline", view())
}

/// The name, the first frame and the end of each event.
fn events(world: &World) -> Vec<(String, f64, f64)> {
    let bars = timeline(world);
    let bar = |bar: &Value| {
        (bar["label"].as_str().unwrap().to_owned(), bar["start"].as_f64().unwrap(), bar["end"].as_f64().unwrap())
    };
    list(&bars["bars"]).iter().map(bar).collect()
}

fn event(world: &World, number: i64) -> Value {
    let timeline = timeline(world);
    list(&timeline["events"]).iter().find(|event| event["number"] == number).unwrap()["id"].clone()
}

fn select(world: &World, number: i64) -> Value {
    let id = event(world, number);
    world.call("cutscene/view/select-event", of_view(json!({ "event": id })));
    id
}

fn target(source: &str, object: &Value) -> Value {
    json!({ "source": source, "objects": [object], "view": 0 })
}

/// The path, the label and the value of each row.
fn rows(world: &World, source: &str, object: &Value) -> Vec<(String, String, String)> {
    let rows = world.call("props/rows", json!({ "target": target(source, object), "open": ["event.2/0"] }));
    let text = |value: &Value| text(value).to_owned();
    let values = |row: &Value| list(&row["cells"][0]["text"]).iter().map(text).collect::<Vec<_>>().join(" ");
    list(&rows["rows"]).iter().map(|row| (text(&row["path"]), text(&row["label"]), values(row))).collect()
}

#[track_caller]
fn value(world: &World, source: &str, object: &Value, path: &str) -> String {
    let rows = rows(world, source, object);
    let row = rows.iter().find(|(at, ..)| at == path).unwrap_or_else(|| panic!("no {path} in {rows:?}"));
    row.2.clone()
}

#[track_caller]
fn set(world: &World, source: &str, object: &Value, path: &str, text: &[Option<&str>]) {
    let edit = json!({ "kind": "Set", "path": path, "text": text });
    let history = json!({ "editor": "cutscene", "view": 0 });
    world.call("props/edit", json!({ "target": target(source, object), "history": history, "edit": edit }));
}

fn list_rows(world: &World, source: &str) -> Vec<Vec<String>> {
    let opened = world.call("list/open", json!({ "source": source, "args": view() }));
    let window = world.call("list/window", json!({ "list": opened["list"], "first": 0, "count": 200 }));
    let text = |value: &Value| text(value).to_owned();
    list(&window["rows"]).iter().map(|row| list(&row["cells"]).iter().map(text).collect()).collect()
}

#[test]
fn views_show_a_cut() {
    let world = shown();
    let panel = world.call("cutscene/view", view());
    let cutscene = &panel["cutscene"];
    assert_eq!((&cutscene["name"], &cutscene["isRead"]), (&json!("s10_00_0010"), &json!(true)));
    assert_eq!(cutscene["impliedMap"], "m10_00_00_00");
    let cut = &panel["cut"];
    assert_eq!((&cut["name"], &cut["frames"], &cut["framerate"]), (&json!("cut0010"), &json!(28), &json!(30.0)));
    assert_eq!(cut["first"], cut["id"]);

    // The next one, whose end is the end
    world.call("cutscene/view/select-cut", of_view(json!({ "cut": cut["next"] })));
    let next = &world.call("cutscene/view", view())["cut"];
    assert_eq!((&next["name"], &next["next"]), (&json!("cut0020"), &Value::Null));
    assert_eq!(list_rows(&world, "cutscene/cuts"), [["cut0010", "28", "0.9"], ["cut0020", "22", "0.7"]]);

    // Another view has a selection of its own
    let other = world.call("cutscene/view/open", Value::Null);
    let of_other = world.call("cutscene/view", json!({ "view": other }));
    assert_eq!(of_other["cutscene"], Value::Null);
    assert_eq!(world.call("cutscene/views", Value::Null), json!({ "views": [0, other], "active": other }));
    world.call("cutscene/view/close", json!({ "view": other }));
    assert_eq!(world.call("cutscene/view", view())["cut"]["name"], "cut0020");
}

#[test]
fn cutscenes_are_found_named_and_copied() {
    let world = shown();
    let search = |text: &str| {
        let search = json!({ "text": text, "exact": false });
        world.call("cutscene/view/search", of_view(json!({ "what": "Cutscenes", "search": search })));
        list_rows(&world, "cutscene/files").into_iter().map(|row| row[0].clone()).collect::<Vec<_>>()
    };
    assert_eq!(search("s10_00_001"), ["s10_00_0010"]);
    assert_eq!(search("nothing"), Vec::<String>::new());
    search("");

    let doc = world.call("cutscene/view", view())["cutscene"]["doc"].clone();
    let menu = world.call("cutscene/files/menu", of_view(json!({ "cutscene": doc })));
    assert_ne!(menu["deleteRefusal"], Value::Null, "only the game has it");
    let naming = |naming: &str, name: &str| json!({ "naming": naming, "cutscene": doc, "cut": null, "name": name });
    let suggested = world.call("cutscene/name/suggest", json!({ "naming": "PasteFile", "cutscene": doc, "cut": null }));
    let name = suggested["name"].as_str().unwrap();
    assert_eq!(world.call("cutscene/name/check", naming("PasteFile", name))["refusal"], Value::Null);
    assert_ne!(world.call("cutscene/name/check", naming("PasteFile", "s10_00_0010"))["refusal"], Value::Null);

    world.call("cutscene/files/copy", of_view(json!({ "cutscene": doc })));
    let copied = world.call("cutscene/view", view())["copiedFile"].clone();
    assert_eq!(copied, json!({ "cutscene": doc, "name": "s10_00_0010" }));
    let mut paste = of_view(naming("PasteFile", name));
    paste["starter"] = Value::Null;
    world.task("cutscene/name/apply", paste);
    let now = world.call("cutscene/view", view());
    assert_eq!((&now["cutscene"]["name"], &now["cut"]["name"]), (&json!(name), &json!("cut0010")));
    let row = list_rows(&world, "cutscene/files").into_iter().find(|row| row[0] == name).unwrap();
    assert_eq!((&*row[2], &*row[4]), ("*", "1"));
}

#[test]
fn cuts_are_copied_renamed_and_deleted() {
    let world = shown();
    let panel = world.call("cutscene/view", view());
    let (doc, cut) = (&panel["cutscene"]["doc"], &panel["cut"]["id"]);
    let of = |cut: &Value| of_view(json!({ "cutscene": doc, "cut": cut }));
    let names = || list_rows(&world, "cutscene/cuts").into_iter().map(|row| row[0].clone()).collect::<Vec<_>>();
    world.call("cutscene/cuts/copy", of(cut));
    let copied = &world.call("cutscene/view", view())["copiedCut"];
    assert_eq!(*copied, json!({ "cut": "cut0010", "cutscene": "s10_00_0010" }));
    let apply = |naming: &str, cut: &Value, name: &str| {
        let what = json!({ "naming": naming, "cutscene": doc, "cut": cut, "name": name, "starter": null });
        world.task("cutscene/name/apply", of_view(what));
    };
    apply("PasteCut", cut, "cut0015");
    assert_eq!(names(), ["cut0010", "cut0015", "cut0020"]);
    let pasted = world.call("cutscene/view", view())["cut"].clone();
    assert_eq!((&pasted["name"], &pasted["frames"]), (&json!("cut0015"), &json!(28)));
    apply("RenameCut", &pasted["id"], "cut0017");
    assert_eq!(names(), ["cut0010", "cut0017", "cut0020"]);
    world.call("cutscene/cuts/delete", of(&pasted["id"]));
    assert_eq!(names(), ["cut0010", "cut0020"]);
    assert_eq!((world.undo(), world.undo(), world.undo(), world.undo()), (true, true, true, false));
    assert_eq!(names(), ["cut0010", "cut0020"]);
    assert!(world.unsaved().is_empty());
}

#[test]
fn the_timeline_edits_events() {
    let world = shown();
    let before = events(&world);
    let shown = timeline(&world);
    assert_eq!(
        shown["rows"].as_array().unwrap().iter().map(|row| row["depth"].clone()).collect::<Vec<_>>(),
        [0, 1, 2, 2, 2, 0]
    );
    assert_eq!(shown["cameras"][0]["spans"], json!([[0, 13], [13, 28]]));
    assert_eq!(shown["cameras"][0]["fovs"].as_array().unwrap().len(), 28);

    let subtitle = event(&world, 7);
    world.call("cutscene/timeline/pick", of_view(json!({ "pick": { "kind": "only", "id": subtitle } })));
    let picked = timeline(&world);
    assert_eq!((&picked["event"], &picked["timeline"]["place"]), (&subtitle, &json!(5)));
    let drag = |drag: Value| {
        world.call("cutscene/timeline/drag", of_view(json!({ "cut": shown["cut"], "drag": drag })));
        events(&world)[6].clone()
    };
    assert_eq!(drag(json!({ "kind": "move", "id": subtitle, "by": 4, "copy": false })).1, 6.0);
    let longer = drag(json!({ "kind": "end", "id": subtitle, "by": 3 }));
    assert_eq!((longer.1, longer.2), (6.0, 14.0));
    assert!(world.undo() && world.undo() && !world.undo(), "one step for each drag");
    assert_eq!(events(&world), before);

    // Copies share the resource, or have one of their own
    let resources = || world.content(world.read(|_, bank| bank.find("s10_00_0010").unwrap().doc)).resources.len();
    let count = resources();
    let duplicate = |event: &Value, with_resource: bool| {
        world.try_call("cutscene/events/duplicate", of_view(json!({ "event": event, "withResource": with_resource })))
    };
    duplicate(&subtitle, false).unwrap();
    assert_eq!((events(&world).len(), resources()), (before.len() + 1, count));
    duplicate(&subtitle, true).unwrap();
    assert_eq!((events(&world).len(), resources()), (before.len() + 2, count + 1));
    let selected = timeline(&world)["event"].clone();
    assert_ne!(selected, subtitle, "the copy is selected");
    world.call("cutscene/events/delete", of_view(json!({ "event": selected })));
    assert_eq!(events(&world).len(), before.len() + 1);
    assert_eq!(timeline(&world)["event"], Value::Null);
}

#[test]
fn events_are_added_from_templates() {
    let world = shown();
    assert_eq!(world.call("cutscene/templates", Value::Null)["isRead"], false);
    world.task("cutscene/templates/read", Value::Null);
    let templates = world.call("cutscene/templates", Value::Null);
    let subtitle = list(&templates["templates"]).iter().find(|template| template["name"] == "Subtitle").unwrap();
    let count = events(&world).len();
    let under = timeline(&world)["timelines"][1]["id"].clone();
    let add = |under: &Value| {
        let new = json!({ "kind": subtitle["kind"], "frame": 9, "under": under });
        world.call("cutscene/events/add", of_view(new));
        let now = timeline(&world);
        let bar = list(&now["bars"]).iter().find(|bar| bar["id"] == now["event"]).unwrap().clone();
        (bar["start"].as_f64().unwrap(), now["rows"][bar["row"].as_u64().unwrap() as usize]["depth"].as_u64().unwrap())
    };
    assert_eq!(add(&under), (9.0, 2));
    assert_eq!(add(&Value::Null), (9.0, 0));
    assert_eq!(events(&world).len(), count + 2);
    let starters = world.call("cutscene/starters", view());
    assert_eq!((&starters["isRead"], list(&starters["starters"]).len()), (&json!(true), 2));
}

#[test]
fn events_have_properties() {
    const EVENT: &str = "cutscene/event";
    let world = shown();
    let subtitle = select(&world, 7);
    assert_eq!(value(&world, EVENT, &subtitle, "Type"), "Subtitle (27)");
    set(&world, EVENT, &subtitle, "Start", &[Some("4")]);
    set(&world, EVENT, &subtitle, "Length", &[Some("9")]);
    set(&world, EVENT, &subtitle, "Name", &[Some("said")]);
    set(&world, EVENT, &subtitle, "event.0", &[Some("2.5")]);
    set(&world, EVENT, &subtitle, "event.1", &[Some("False")]);
    let values = ["Start", "Length", "Name", "event.0", "event.1"].map(|path| value(&world, EVENT, &subtitle, path));
    assert_eq!(values, ["4", "9", "said", "2.5", "False"]);
    for _ in 0..5 {
        assert!(world.undo());
    }
    assert!(world.unsaved().is_empty());

    // The keys of an animated parameter are counted from the start of the event, which is at 2
    let keys = || {
        let rows = rows(&world, EVENT, &subtitle).into_iter();
        rows.filter(|(path, ..)| path.starts_with("event.2/0/"))
            .map(|(path, _, value)| (path, value))
            .collect::<Vec<_>>()
    };
    let before = keys();
    assert_eq!(before.len(), 4);
    let sequence = json!({ "event": subtitle, "path": "event.2/0", "frame": 6 });
    world.call("cutscene/event/keys/add", of_view(sequence));
    let after = keys();
    let new = after.iter().find(|key| !before.iter().any(|other| other.1 == key.1)).expect("a new key").clone();
    assert!(new.1 == "4 1", "{new:?}");
    world.call("cutscene/event/keys/delete", of_view(json!({ "event": subtitle, "path": new.0 })));
    assert_eq!(keys(), before);

    // The search is for the parameters
    let search = json!({ "text": "Opacity", "exact": false });
    world.call("cutscene/view/search", of_view(json!({ "what": "Properties", "search": search })));
    let labels: Vec<_> = rows(&world, EVENT, &subtitle).into_iter().map(|(path, ..)| path).collect();
    assert!(labels.contains(&"event.2".to_owned()) && !labels.contains(&"event.0".to_owned()), "{labels:?}");
}

#[test]
fn keys_move_the_camera() {
    let world = shown();
    assert_eq!(world.call("cutscene/camera", view()), Value::Null);
    select(&world, 3);
    let camera = || world.call("cutscene/camera", view());
    let first = camera();
    assert_eq!((&first["mode"], &first["clip"]["frames"]), (&json!("Vanilla"), &json!(30)));
    assert_eq!(first["lacksVanilla"], false);
    let id = first["camera"].clone();
    let edit = |name: &str, mut args: Value| {
        args["camera"] = id.clone();
        world.call(&format!("cutscene/camera/{name}"), of_view(args));
        camera()
    };
    let frames =
        |camera: &Value| list(&camera["keys"]).iter().map(|key| key["frame"].as_i64().unwrap()).collect::<Vec<_>>();
    let converted = edit("convert", json!({ "every": 10 }));
    assert_eq!((&converted["mode"], frames(&converted)), (&json!("Keyed"), vec![0, 10, 20, 29]));
    let added = edit("keys/add", json!({ "frame": 5 }));
    assert_eq!((frames(&added), &added["key"]), (vec![0, 5, 10, 20, 29], &json!(5)));
    let moved = edit("keys/move", json!({ "frame": 5, "to": 12 }));
    assert_eq!((frames(&moved), &moved["key"]), (vec![0, 10, 12, 20, 29], &json!(12)));
    assert_eq!(edit("keys/curve", json!({ "frame": 12, "curve": "Hold" }))["keys"][2]["curve"], "Hold");

    // The values of the selected key
    const KEY: &str = "cutscene/camera-key";
    set(&world, KEY, &id, "12/Position", &[None, Some("7.5"), None]);
    set(&world, KEY, &id, "12/Fov", &[Some("500")]);
    let key = camera()["keys"][2].clone();
    assert_eq!((&key["position"][1], &key["fov"]), (&json!(7.5), &json!(170.0)));
    let shown = timeline(&world)["cameras"][0]["fovs"][12].as_f64().unwrap();
    assert!((shown - 170.0).abs() < 0.01, "{shown}");

    assert_eq!(frames(&edit("keys/delete", json!({ "frame": 12 }))), [0, 10, 20, 29]);
    assert_eq!(edit("format", json!({ "format": "Interleaved" }))["format"], "Interleaved");
    // The keys of one mode mean nothing in the other
    assert_eq!(frames(&edit("mode", json!({ "mode": "Offset" }))), Vec::<i64>::new());
    while world.undo() {}
    assert_eq!(camera()["mode"], "Vanilla");
}

#[test]
fn the_cut_is_moved() {
    let world = shown();
    let tool = || world.call("cutscene/placement", view());
    let before = tool();
    assert_eq!(
        (&before["player"]["frame"], &before["canMove"], &before["hasFixed"]),
        (&json!(2), &json!(true), &json!(false))
    );
    let to = json!({ "cut": before["cut"], "position": [10.0, 20.0, 30.0], "facing": 90.0 });
    world.call("cutscene/placement/move", of_view(to));
    let player = tool()["player"].clone();
    let near = |value: &Value, wanted: f64, by: f64| (value.as_f64().unwrap() - wanted).abs() < by;
    assert!(
        [10.0, 20.0, 30.0].iter().enumerate().all(|(at, wanted)| near(&player["position"][at], *wanted, 0.01)),
        "{player}"
    );
    assert!(near(&player["facing"], 90.0, 0.01), "{player}");
    assert!(world.undo());
    assert_eq!(tool()["player"], before["player"]);

    // Its first key by hand, which the overview shows
    let animation = before["placement"].clone();
    const PLACEMENT: &str = "cutscene/placement";
    world.call("cutscene/view/select-placement", of_view(json!({ "animation": animation })));
    set(&world, PLACEMENT, &animation, "Position", &[Some("3"), None, None]);
    assert!(value(&world, PLACEMENT, &animation, "Position").starts_with("3 "));
    let overview = world.call("cutscene/overview", of_view(json!({ "frame": 0 })));
    assert_eq!(overview["placements"][0]["position"][0], 3.0);
    assert_eq!(world.call("cutscene/view", view())["placement"], animation);
    world.call("cutscene/view/deselect", of_view(json!({ "step": false })));
    assert_eq!(world.call("cutscene/view", view())["placement"], Value::Null);
}

#[test]
fn the_length_of_a_cut_changes() {
    let world = shown();
    let panel = world.call("cutscene/view", view());
    let args = |frames: i32| {
        of_view(
            json!({ "cutscene": panel["cutscene"]["doc"], "cut": panel["cut"]["id"], "frames": frames, "mode": "Hold" }),
        )
    };
    let preview = world.call("cutscene/length/preview", args(20));
    // The sound begins at 25
    assert_eq!((&preview["removed"], list(&preview["listed"]).len()), (&json!(1), 1), "{preview}");
    world.task("cutscene/length/change", args(20));
    assert_eq!(world.call("cutscene/view", view())["cut"]["frames"], 20);
    assert!(events(&world).iter().all(|(_, _, end)| *end <= 20.0));
    assert!(world.undo());
    assert_eq!(world.call("cutscene/view", view())["cut"]["frames"], 28);
}

#[test]
fn the_actors_of_a_cut() {
    let world = shown();
    let actors = || world.call("cutscene/actors", view());
    let before = actors();
    assert_eq!(before["actors"][0]["looks"], json!({ "kind": "equip", "value": 2 }));
    let actor = before["actors"][0]["actor"].clone();
    world.call("cutscene/actors/equip", of_view(json!({ "actor": actor, "value": 0 })));
    assert_eq!(actors()["actors"][0]["looks"], json!({ "kind": "equip", "value": 0 }));
    let second = before["actors"][1]["actor"].clone();
    world.call("cutscene/actors/remove", of_view(json!({ "actor": second })));
    assert_eq!(list(&actors()["actors"]).len(), 1);
    assert!(events(&world).iter().all(|(name, ..)| name != "second"));

    let name = |source: Value, character: &str| {
        world.call("cutscene/actors/name", of_view(json!({ "source": source, "character": character })))
    };
    assert_eq!(
        name(json!({ "kind": "part", "name": "c2130_9000" }), "c2130"),
        json!({ "name": "c2130_9000", "refusal": null })
    );
    assert_ne!(name(json!({ "kind": "part", "name": "Gate" }), "c2130")["refusal"], Value::Null);
    assert_ne!(
        name(json!({ "kind": "part", "name": "c0000_0000" }), "c0000")["refusal"],
        Value::Null,
        "it is one already"
    );
    let free = name(json!({ "kind": "character" }), "c0000");
    assert_eq!(free["refusal"], Value::Null);
    assert_ne!(free["name"], "c0000_0000");
    assert_eq!(
        world.call("cutscene/param-rows", json!({ "param": "NpcParam" })),
        json!({ "isLoaded": false, "rows": [] })
    );
}

#[test]
fn an_actor_is_added() {
    let files = project_files();
    let files: Vec<_> = files.iter().map(|(path, data)| (path.as_str(), data.as_slice())).collect();
    let world = World::new(ProjectType::ER, &files);
    world.project(|project| CutsceneEditor.navigate(project, &["select", "s10_00_0010", "0"])).unwrap();
    world.task("cutscene/view/read", view());

    let animations = world.task("cutscene/character/read", json!({ "character": "c2041" }));
    let animation = &list(&animations)[0];
    let actors = || world.call("cutscene/actors", view());
    let before = actors();
    let new = json!({
        "cut": before["cut"],
        "source": { "kind": "part", "name": "c2041_9000" },
        "character": "c2041",
        "animation": animation,
        "loops": true,
        "position": before["position"],
        "facing": before["facing"],
        "equip": null,
    });
    assert_eq!(world.task("cutscene/actors/add", of_view(new.clone())), "c2041_9000");
    let after = actors();
    let added = list(&after["actors"]).iter().find(|actor| actor["name"] == "c2041_9000").unwrap();
    assert_eq!(added["model"], "c2041");
    assert!(list(&after["usedParts"]).contains(&json!("c2041_9000")));
    // It is in the Havok file, too, which is read again, and only once
    assert_eq!(world.call("cutscene/view", view())["cutscene"]["needsRead"], true);
    world.task("cutscene/view/read", view());
    let overview = world.call("cutscene/overview", of_view(json!({ "frame": 0 })));
    let shown = list(&overview["actors"]).iter().find(|actor| actor["name"] == "c2041_9000").unwrap();
    assert!(shown["bones"].as_u64().unwrap() > 1, "{shown}");
    assert!(world.try_task("cutscene/actors/add", of_view(new)).is_err());
    assert!(world.save().failed.is_empty());
    assert!(world.undo());
    assert_eq!(actors()["actors"], before["actors"]);
}
