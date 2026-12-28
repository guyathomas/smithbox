//! The list of effects, what is done with whole effects, and the tools beside the list, as the page uses them.

#[path = "core/world.rs"]
#[allow(dead_code, reason = "the tests of the core use the rest")]
mod world;

use ed_fx::edits::{edit_tree, scan, TreeEdit};
use sb_contract::*;
use sb_edit::Edit;
use sb_fxmodel::fx_model::FxEffect;
use sb_settings::Settings;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use world::{bnd4, sample, Files, World, HISTORY};

const COMMON: &str = "/sfx/sfxbnd_commoneffects.ffxbnd.dcx";
const CHARACTER: &str = "/sfx/sfxbnd_c2040.ffxbnd.dcx";
const MAP: &str = "/sfx/sfxbnd_m10.ffxbnd.dcx";

fn name_of(id: i32) -> String {
    format!(r"N:\GR\data\INTERROOT_win64\sfx\effect\f{id:09}.fxr")
}

fn binder(effects: &[(i32, &[u8])]) -> Vec<u8> {
    let names: Vec<_> = effects.iter().map(|(id, _)| name_of(*id)).collect();
    let files: Vec<_> = effects.iter().zip(&names).map(|((id, data), name)| (*id, name.as_str(), *data)).collect();
    bnd4(&files)
}

/// Three effects in two binders, 300 in both, and an empty third. The project has changed 301.
fn world() -> World {
    let (rich, small, empty) = (sample("rich_ER.fxr"), sample("small_ER.fxr"), sample("empty_ER.fxr"));
    let files = Files::from([
        (format!("game{COMMON}"), binder(&[(300, &rich), (301, &small)])),
        (format!("game{CHARACTER}"), binder(&[(300, &rich), (4000, &small)])),
        (format!("game{MAP}"), binder(&[(9000, &empty)])),
        (format!("project{COMMON}"), binder(&[(300, &rich), (301, &empty), (302, &small)])),
    ]);
    let world = World::unread(ProjectType::ER, &files);
    task::<()>(&world, "fx/index", json!(null)).unwrap();
    world
}

/// Runs a command as the page does.
fn call<R: DeserializeOwned>(world: &World, command: &str, args: Value) -> Result<R> {
    let call = Call { name: command.to_owned(), project: Some(world.id), args };
    Ok(serde_json::from_str(&world.host.call(call)?.into_json()?).unwrap())
}

fn task<R: DeserializeOwned>(world: &World, command: &str, args: Value) -> Result<R> {
    let task = call(world, command, args)?;
    Ok(serde_json::from_str(&world.host.shared.tasks().wait(task)?.into_json()?).unwrap())
}

fn info(world: &World) -> Value {
    call(world, "fx/view/info", json!({ "view": 0 })).unwrap()
}

fn set(world: &World, change: impl FnOnce(&mut Settings)) {
    world.host.shared.update(change);
}

fn rows(world: &World, args: Value) -> Vec<Value> {
    let mut args = args;
    args["view"] = json!(0);
    let opened: Value = call(world, "list/open", json!({ "source": "fx/effects", "args": args })).unwrap();
    let window = json!({ "list": opened["list"], "first": 0, "count": 1000 });
    let window: Value = call(world, "list/window", window).unwrap();
    window["rows"].as_array().unwrap().clone()
}

fn names(world: &World, args: Value) -> Vec<String> {
    rows(world, args).iter().map(|row| row["cells"][0].as_str().unwrap().to_owned()).collect()
}

fn row(world: &World, name: &str) -> Value {
    let found = rows(world, json!({})).into_iter().find(|row| row["cells"][0] == name);
    found.unwrap_or_else(|| panic!("there is no {name}"))
}

fn click(world: &World, rows: Value, mode: &str) {
    let opened: Value = call(world, "list/open", json!({ "source": "fx/effects", "args": { "view": 0 } })).unwrap();
    call::<()>(world, "list/select", json!({ "list": opened["list"], "rows": rows, "mode": mode })).unwrap();
}

fn one(world: &World, id: i32) -> Value {
    json!({ "kind": "One", "id": world.main(id) })
}

fn picked(world: &World) -> Vec<i64> {
    info(world)["picked"].as_array().unwrap().iter().map(|row| row["id"].as_i64().unwrap()).collect()
}

/// The files of a binder of the project.
fn files_in(world: &World, binder: &str) -> Vec<String> {
    let mut names = world.names_in(&format!("project{binder}"));
    names.sort();
    names
}

fn undo(world: &World) {
    world.undo();
}

#[test]
fn the_list_shows_and_searches_the_effects() {
    let world = world();
    assert_eq!(names(&world, json!({})), ["f000000300", "f000000301", "f000000302", "f000004000", "f000009000"]);
    let states: Vec<_> = rows(&world, json!({})).iter().map(|row| row["vanilla"].clone()).collect();
    assert_eq!(states, ["Unchanged", "Modified", "Added", "Unchanged", "Unchanged"]);

    // The number and the binders are searched, and not the name with its zeros
    assert_eq!(names(&world, json!({ "text": "30" })), ["f000000300", "f000000301", "f000000302"]);
    assert_eq!(names(&world, json!({ "text": "c2040" })), ["f000000300", "f000004000"]);
    assert_eq!(names(&world, json!({ "text": "300", "exact": true })), ["f000000300"]);
    assert_eq!(names(&world, json!({ "text": "added" })), ["f000000302"]);

    let shared = row(&world, "f000000300");
    assert_eq!(shared["cells"][4], "2");
    assert_eq!(shared["cells"][5], format!("{CHARACTER}\n{COMMON}"));
    let changed = row(&world, "f000000301")["cells"][5].as_str().unwrap().to_owned();
    assert!(changed.starts_with(&format!("{COMMON}\n")) && changed.lines().count() == 2, "{changed}");
}

#[test]
fn the_list_has_filters() {
    let world = world();
    let of = |filter: &str| names(&world, json!({ "filter": filter }));
    assert_eq!(of("Modified"), ["f000000301"]);
    assert_eq!(of("Added"), ["f000000302"]);
    assert_eq!((of("Unsaved"), of("Favorites"), of("Recent"), of("Problems")), (vec![], vec![], vec![], vec![]));

    call::<()>(&world, "fx/favorites/set", json!({ "ids": [9000, 300], "isFavorite": true })).unwrap();
    assert_eq!(of("Favorites"), ["f000000300", "f000009000"]);
    click(&world, one(&world, 4000), "Replace");
    click(&world, one(&world, 300), "Replace");
    assert_eq!(of("Recent"), ["f000000300", "f000004000"], "the last one first");

    let resource = |text: &str| names(&world, json!({ "filter": "UsesResource", "resource": text }));
    task::<()>(&world, "fx/lookups/scan", json!(null)).unwrap();
    assert_eq!(resource("").len(), 5, "every effect fits no number");
    let used = call::<Value>(&world, "fx/resources", json!({ "doc": world.main(300) })).unwrap();
    let id = used[0]["id"].as_i64().unwrap();
    assert!(resource(&id.to_string()).contains(&"f000000300".to_owned()));

    let filters = call::<Vec<String>>(&world, "fx/list/filters", json!(null)).unwrap();
    assert_eq!(filters.len(), 8);

    // 300 is shown
    let shows = |args: Value| call::<bool>(&world, "fx/list/shows", args).unwrap();
    assert!(shows(json!({ "view": 0, "text": "c2040", "filter": "Recent" })));
    assert!(!shows(json!({ "view": 0, "filter": "Modified" })));
}

#[test]
fn effects_are_grouped_by_their_binders() {
    let world = world();
    set(&world, |settings| settings.fx_editor.FxEditor_EffectList_Group_By_Binder = true);
    let shown = |args: Value| -> Vec<_> {
        let rows = rows(&world, args);
        rows.iter().map(|row| (row["cells"][0].as_str().unwrap().to_owned(), row["open"].clone())).collect()
    };
    let headings = shown(json!({}));
    let heading = |name: &str, open: bool| (name.to_owned(), json!(open));
    let (character, common, map) = ("sfxbnd_c2040", "sfxbnd_commoneffects", "sfxbnd_m10");
    assert_eq!(headings, [heading(character, false), heading(common, false), heading(map, false)]);

    let ids: Vec<_> = rows(&world, json!({})).iter().map(|row| row["id"].clone()).collect();
    let effect = |name: &str| (name.to_owned(), json!(null));
    let open = shown(json!({ "toggled": [ids[0]] }));
    assert_eq!(open[..3], [heading(character, true), effect("f000000300"), effect("f000004000")]);
    let all = shown(json!({ "openAll": true, "toggled": [ids[1]] }));
    assert_eq!(all.len(), 3 + 2 + 1, "all but one binder");

    // The same effect has a row in each binder, and both are it
    let rows = rows(&world, json!({ "openAll": true }));
    let of_shared: Vec<_> = rows.iter().filter(|row| row["cells"][0] == "f000000300").collect();
    assert_eq!(of_shared.len(), 2);
    let args = json!({ "source": "fx/effects", "args": { "view": 0, "openAll": true } });
    let list: Value = call(&world, "list/open", args).unwrap();
    let select =
        json!({ "list": list["list"], "rows": { "kind": "One", "id": of_shared[1]["id"] }, "mode": "Replace" });
    call::<()>(&world, "list/select", select).unwrap();
    let info = info(&world);
    assert_eq!(info["shown"]["id"], 300);
    assert_eq!((&info["row"], &info["heading"]), (&of_shared[0]["id"], &ids[0]), "the first binder with it");
}

#[test]
fn reload_checks_the_editor_original_and_new_unsaved_effects() {
    let world = world();
    let check = |source: &str| task::<Value>(&world, "fx/reload/check", json!({ "view": 0, "source": source }));
    assert!(check("Selected").is_err());
    click(&world, one(&world, 301), "Replace");
    let before = check("Selected").unwrap();
    assert_eq!(before["game"], "ER");
    assert_eq!(before["files"][0]["path"], COMMON);
    assert!(before["files"][0]["name"].as_str().unwrap().starts_with("301"));
    let original = check("Vanilla").unwrap();
    let bytes = |report: &Value| report["files"][0]["bytes"].as_u64().unwrap();
    assert_ne!(bytes(&before), bytes(&original));
    assert_eq!(check("Modified").unwrap()["files"], json!([]));
    let args = json!({ "view": 0, "doc": world.main(300), "id": 303, "binders": [MAP] });
    call::<Value>(&world, "fx/effects/duplicate", args).unwrap();
    click(&world, one(&world, 303), "Replace");
    let edited = check("Modified").unwrap();
    assert_eq!(edited["files"].as_array().unwrap().len(), 1);
    assert_eq!(edited["files"][0]["modified"], true);
    assert_eq!(edited["files"][0]["path"], MAP);
    assert_eq!(edited, check("Selected").unwrap());
    assert!(check("Vanilla").unwrap()["files"][0]["error"].is_string());
}

#[test]
fn effects_are_selected() {
    let world = world();
    click(&world, one(&world, 301), "Replace");
    assert_eq!((picked(&world), &info(&world)["shown"]["id"]), (vec![301], &json!(301)));
    assert_eq!(info(&world)["shown"]["error"], json!(null));

    click(&world, one(&world, 300), "Toggle");
    assert_eq!((picked(&world), &info(&world)["shown"]["id"]), (vec![300, 301], &json!(300)));
    click(&world, one(&world, 300), "Toggle");
    assert_eq!((picked(&world), &info(&world)["shown"]["id"]), (vec![301], &json!(301)));
    let range = json!({ "kind": "Range", "from": world.main(300), "to": world.main(4000) });
    click(&world, range, "Replace");
    assert_eq!((picked(&world), &info(&world)["shown"]["id"]), (vec![300, 301, 302, 4000], &json!(4000)));

    let second: u32 = call(&world, "fx/view/open", json!(null)).unwrap();
    let other: Value = call(&world, "fx/view/info", json!({ "view": second })).unwrap();
    assert_eq!((&other["shown"], &other["picked"]), (&json!(null), &json!([])));
    call::<()>(&world, "fx/view/close", json!({ "view": second })).unwrap();
    assert!(call::<()>(&world, "fx/view/close", json!({ "view": 0 })).is_err(), "the last one stays");
}

#[test]
fn a_link_waits_for_the_effects() {
    let files = Files::from([(format!("game{COMMON}"), binder(&[(300, &sample("rich_ER.fxr"))]))]);
    let world = World::unread(ProjectType::ER, &files);
    let follow =
        |link: &[&str]| world.host.edit_project(world.id, |project| ed_fx::core::FxEditor.navigate(project, link));
    follow(&["select", "300"]).unwrap();
    assert_eq!((&info(&world)["isIndexed"], &info(&world)["shown"]), (&json!(false), &json!(null)));
    task::<()>(&world, "fx/index", json!(null)).unwrap();
    let shown = info(&world);
    assert_eq!((&shown["shown"]["name"], &shown["jumps"]), (&json!("f000000300"), &json!(1)));

    assert_eq!(follow(&["select", "12"]).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(follow(&["open", "300"]).unwrap_err().code, ErrorCode::Unsupported);
}

#[test]
fn an_effect_is_duplicated() {
    let world = world();
    let doc = world.main(300);
    let duplicate = |id: i32, binders: Value| {
        let args = json!({ "view": 0, "doc": doc, "id": id, "binders": binders });
        call::<Value>(&world, "fx/effects/duplicate", args)
    };
    assert_eq!(call::<i32>(&world, "fx/effects/free-id", json!({ "id": 301 })).unwrap(), 303);
    let named: Value = call(&world, "fx/effects/names", json!({ "ids": [301, 12] })).unwrap();
    assert_eq!((&named[0]["name"], &named[1]["name"]), (&json!("f000000301"), &json!("f000000012")));
    let taken: Value = call(&world, "fx/effects/id", json!({ "id": 301 })).unwrap();
    assert_eq!((&taken["isTaken"], &taken["doc"]), (&json!(true), &json!(world.main(301))));
    assert!(duplicate(301, json!([MAP])).is_err());
    assert!(duplicate(303, json!([])).is_err(), "it has to be in a binder");
    assert_eq!(info(&world)["count"], 5);

    duplicate(303, json!([MAP])).unwrap();
    assert_eq!((picked(&world), &info(&world)["shown"]["id"]), (vec![303], &json!(303)));
    assert_eq!(world.save_all(), [MAP]);
    assert_eq!(files_in(&world, MAP), ["f000000303.fxr", "f000009000.fxr"]);
    let copy = world.bytes_in(&format!("project{MAP}"), "f000000303.fxr");
    let effect = world.read(|bank| bank.format().read(&copy, false).unwrap());
    assert_eq!(effect.effect_id(), 303);

    undo(&world);
    assert_eq!((&info(&world)["count"], &info(&world)["shown"]), (&json!(5), &json!(null)));
    assert!(
        call::<Value>(&world, "fx/effects/id", json!({ "id": 303 })).unwrap()["isTaken"] == true,
        "its file is there"
    );
    world.save_all();
    assert_eq!(files_in(&world, MAP), ["f000009000.fxr"]);
}

#[test]
fn effects_are_deleted_and_come_back() {
    let world = world();
    let docs = json!([world.main(300), world.main(302)]);
    let uses: Value = call(&world, "fx/effects/uses", json!({ "docs": docs })).unwrap();
    assert_eq!(
        (&uses[0]["binders"], &uses[0]["startedBy"], &uses[0]["others"]),
        (&json!(2), &json!(null), &json!(null))
    );
    click(&world, one(&world, 300), "Replace");
    call::<Value>(&world, "fx/effects/delete", json!({ "view": 0, "docs": docs })).unwrap();
    assert_eq!(names(&world, json!({})), ["f000000301", "f000004000", "f000009000"]);
    assert_eq!((picked(&world), &info(&world)["shown"]), (vec![], &json!(null)));
    let mut saved = world.save_all();
    saved.sort();
    assert_eq!(saved, [CHARACTER, COMMON]);
    assert_eq!(files_in(&world, COMMON), ["f000000301.fxr"]);
    undo(&world);
    assert_eq!(names(&world, json!({ "filter": "Unsaved" })), ["f000000300", "f000000302"]);
    assert_eq!(picked(&world), [300], "what was selected is there again");
    world.save_all();
    assert_eq!(files_in(&world, CHARACTER), ["f000000300.fxr", "f000004000.fxr"]);
}

#[test]
fn effects_are_put_in_binders() {
    let world = world();
    let docs = [world.main(300), world.main(301)];
    let counts: Value = call(&world, "fx/effects/in-binders", json!({ "docs": docs })).unwrap();
    assert_eq!(counts, json!([{ "path": CHARACTER, "count": 1 }, { "path": COMMON, "count": 2 }]));
    let binders: Value = call(&world, "fx/binders", json!(null)).unwrap();
    assert_eq!(binders[0], json!({ "path": CHARACTER, "name": "sfxbnd_c2040" }));

    let put = |all: Value, kept: Value| {
        let args = json!({ "view": 0, "docs": docs, "all": all, "kept": kept });
        call::<Value>(&world, "fx/effects/set-binders", args).unwrap()
    };
    assert_eq!(put(json!([COMMON]), json!([CHARACTER])), json!(null), "that is as it was");
    put(json!([MAP]), json!([CHARACTER]));
    let tips = |name: &str| row(&world, name)["cells"][5].as_str().unwrap().lines().count();
    assert_eq!(tips("f000000300"), 2 + 1 + 1, "two binders, one it leaves, one it comes into");
    world.save_all();
    assert_eq!(files_in(&world, COMMON), ["f000000302.fxr"]);
    assert_eq!(files_in(&world, MAP), ["f000000300.fxr", "f000000301.fxr", "f000009000.fxr"]);

    // 301 would be in no binder, so it stays where it is
    put(json!([]), json!([CHARACTER]));
    let places = |id| world.read(|bank| bank.get(id).unwrap().binders().len());
    assert_eq!((places(300), places(301)), (1, 1));
}

#[test]
fn effects_become_those_of_the_game() {
    let world = world();
    let (unchanged, changed) = (world.main(300), world.main(301));
    let revert = |docs: Value| call::<Value>(&world, "fx/effects/revert", json!({ "view": 0, "docs": docs })).unwrap();
    assert_eq!(revert(json!([unchanged])), json!(null));
    click(&world, one(&world, 301), "Replace");
    assert_eq!(
        (&info(&world)["picked"][0]["canRevert"], &info(&world)["picked"][0]["canCompare"]),
        (&json!(true), &json!(true))
    );
    let differences = || {
        let sides = json!({ "a": { "doc": changed }, "b": { "doc": changed, "isVanilla": true } });
        call::<Vec<Value>>(&world, "fx/compare", sides).unwrap().len()
    };
    assert!(differences() > 0);
    revert(json!([changed, unchanged]));
    assert_eq!(differences(), 0);
    world.save_all();
    assert_eq!(row(&world, "f000000301")["vanilla"], "Unchanged");
    undo(&world);
    assert!(differences() > 0);

    // What is unsaved in an effect of the game counts too
    world.put(unchanged, &sample("small_ER.fxr"));
    assert_eq!(row(&world, "f000000300")["cells"][2], "1");
    revert(json!([unchanged]));
    let bytes = world.read(|bank| bank.source(unchanged).unwrap().to_bytes().unwrap());
    assert_eq!(bytes, world.read(|bank| bank.saved_source(unchanged).unwrap().unwrap().to_bytes().unwrap()));
}

/// Makes 300 start a new effect 900.
fn with_caller() -> World {
    let world = world();
    let doc = world.main(300);
    world.edit(|project| {
        let effect = ed_fx::core::open_effect(project, doc)?;
        let FxEffect::Fxr(effect) = &*effect else { panic!() };
        edit_tree(project, 0, doc, &TreeEdit::Extract { node: effect.node_ids().children[0].id, id: 900 }).map(drop)
    });
    world
}

#[test]
fn an_effect_gets_another_id() {
    let world = with_caller();
    let change = |doc: DocId, id: i32, updates: bool| {
        let args = json!({ "view": 0, "doc": doc, "id": id, "updatesCallers": updates });
        call::<Value>(&world, "fx/effects/change-id", args)
    };
    let started = world.main(900);
    assert_eq!(change(started, 901, true).unwrap_err().code, ErrorCode::NotLoaded, "nobody knows who starts it");
    scan(&world.cx()).unwrap();
    assert!(change(started, 301, true).is_err());
    let uses: Value = call(&world, "fx/effects/uses", json!({ "docs": [started] })).unwrap();
    assert_eq!(uses[0]["startedBy"], json!(["f000000300"]));

    change(started, 901, true).unwrap();
    let starts = |id: i32| {
        let used: Value = call(&world, "fx/lookups/used-by", json!({ "doc": world.main(id) })).unwrap();
        used["starts"].as_array().unwrap().iter().map(|link| link["id"].as_i64().unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(info(&world)["shown"]["id"], 901);
    assert!(starts(300).contains(&901) && !starts(300).contains(&900));
    assert!(!names(&world, json!({})).contains(&"f000000900".to_owned()));
    undo(&world);
    assert!(starts(300).contains(&900), "one step brings all back");
    change(world.main(900), 901, false).unwrap();
    assert!(starts(300).contains(&900));
}

#[test]
fn effects_are_exported_and_imported() {
    let world = world();
    let folder = world.folder.join("out");
    std::fs::create_dir_all(&folder).unwrap();
    let docs = [world.main(300), world.main(301)];
    let args = json!({ "view": 0, "docs": docs, "path": folder, "isFolder": true });
    assert_eq!(task::<usize>(&world, "fx/effects/export", args).unwrap(), 2);
    assert_eq!(std::fs::read(folder.join("f000000300.fxr")).unwrap(), sample("rich_ER.fxr"));
    let args = json!({ "view": 0, "docs": [docs[0]], "path": folder.join("mine"), "isFolder": false });
    task::<usize>(&world, "fx/effects/export", args).unwrap();
    let mine = folder.join("mine.fxr");

    let read = |path: &std::path::Path| task::<Value>(&world, "fx/import/read", json!({ "view": 0, "path": path }));
    let of_effect = read(&folder.join("f000000301.fxr")).unwrap();
    assert_eq!(
        (&of_effect["id"], &of_effect["exists"], &of_effect["warning"]),
        (&json!(301), &json!(true), &json!(null))
    );
    assert_eq!(of_effect["binders"], json!([CHARACTER, COMMON]), "where the first effect is");
    std::fs::write(folder.join("broken.fxr"), b"no").unwrap();
    let error = read(&folder.join("broken.fxr")).unwrap_err();
    assert!(error.details.is_some());

    let import = |path: &std::path::Path, id: i32, replaces: bool| {
        let args = json!({ "view": 0, "path": path, "id": id, "replaces": replaces, "binders": [MAP] });
        task::<Value>(&world, "fx/import/run", args)
    };
    assert!(import(&mine, 301, false).is_err());
    import(&mine, 700, false).unwrap();
    assert_eq!(info(&world)["shown"]["id"], 700);
    import(&mine, 301, true).unwrap();
    assert_eq!(info(&world)["shown"]["id"], 301);
    let changed = world.read(|bank| bank.source(docs[1]).unwrap().read().unwrap());
    assert_eq!(changed.effect_id(), 301);
    let mut saved = world.save_all();
    saved.sort();
    assert_eq!(saved, [COMMON, MAP]);

    let older = folder.join("f0000001.fxr");
    std::fs::write(&older, sample("small_DS3.fxr")).unwrap();
    let info = read(&older).unwrap();
    assert_eq!((info["warning"].is_string(), &info["isRefused"]), (true, &json!(false)));
}

#[test]
fn unsaved_changes_are_dropped() {
    let world = world();
    let doc = world.main(300);
    click(&world, one(&world, 300), "Replace");
    world.put(doc, &sample("small_ER.fxr"));
    assert!(world.is_unsaved(doc));
    call::<()>(&world, "fx/effects/reload", json!({ "doc": doc })).unwrap();
    assert!(!world.is_unsaved(doc));
    assert!(world.edit(|project| project.undo(HISTORY)).is_none());
}

#[test]
fn actions_are_found() {
    let world = world();
    let search = |args: Value| -> (Vec<Value>, bool) {
        let mut all = json!({ "action": "", "value": "", "range": null, "resource": 0, "onlyChanged": false });
        all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        let found: Value = task(&world, "fx/search", all).unwrap();
        (found["found"].as_array().unwrap().clone(), found["isCut"].as_bool().unwrap())
    };
    let (all, is_cut) = search(json!({}));
    assert!(!is_cut && all.len() > 10);
    let changed = search(json!({ "onlyChanged": true })).0;
    assert!(changed.iter().all(|found| [301, 302].contains(&found["effect"].as_i64().unwrap())));
    let used: Value = call(&world, "fx/resources", json!({ "doc": world.main(300) })).unwrap();
    let resource = used[0]["id"].as_i64().unwrap();
    let with_resource = search(json!({ "resource": resource })).0;
    assert!(!with_resource.is_empty() && with_resource.len() < all.len());

    // Going there selects the action, also of an effect that isn't open
    let found = with_resource.iter().find(|found| found["effect"] == 300).unwrap();
    let go = json!({ "view": 0, "id": found["effect"], "place": found["place"] });
    call::<()>(&world, "fx/view/go", go).unwrap();
    let shown = info(&world);
    assert_eq!(shown["shown"]["id"], 300);
    assert!(used.as_array().unwrap().iter().any(|used| used["action"] == shown["item"]), "{shown}");

    let named = search(json!({ "value": "a" })).0;
    assert!(named.iter().all(|found| found["label"].as_str().unwrap().contains(" = ")));
    let ranged = search(json!({ "value": "a", "range": [1e30, 1e31] })).0;
    assert_eq!(ranged.len(), 0);
}

#[test]
fn the_older_games_have_the_same_list() {
    let world = World::of("des_change");
    task::<()>(&world, "fx/index", json!(null)).unwrap();
    let info = info(&world);
    assert_eq!((&info["isOlder"], &info["extension"]), (&json!(true), &json!(".ffx")));
    let filters = call::<Vec<String>>(&world, "fx/list/filters", json!(null)).unwrap();
    assert!(!filters.contains(&"Problems".to_owned()));
    let versions = rows(&world, json!({}));
    assert!(!versions.is_empty());
}

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`. 300 starts 900, and the project has changed 301.
#[test]
fn the_project_of_the_browser_test() {
    let world = with_caller();
    let bytes = |id: i32| {
        let doc = world.main(id);
        world.read(|bank| bank.source(doc).unwrap().to_bytes().unwrap())
    };
    let (host, started) = (bytes(300), bytes(900));
    let (small, empty) = (sample("small_ER.fxr"), sample("empty_ER.fxr"));
    let files = [
        (format!("game{COMMON}"), binder(&[(300, &host), (301, &small), (900, &started)])),
        (format!("game{CHARACTER}"), binder(&[(300, &host), (4000, &small)])),
        (format!("game{MAP}"), binder(&[(9000, &empty)])),
        (format!("project{COMMON}"), binder(&[(300, &host), (301, &empty), (302, &small), (900, &started)])),
    ];
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project");
    for (name, data) in files {
        let path = folder.join(name);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &data).unwrap();
        }
        assert!(std::fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
    }
}
