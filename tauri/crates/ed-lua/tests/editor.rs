//! The Lua Editor through its commands, on a project with made scripts.

mod world;

use std::fs;
use std::path::Path;

use sb_containers::{BinderFile, Bnd4};
use sb_contract::bindings::assert_bindings;
use sb_io::SoulsFile;
use sb_lua::lua_lang::decompile::is_bytecode;
use sb_project::vfs::ProjectFiles;
use sb_scripts::luagnl::LuaGnl;
use sb_scripts::luainfo::LuaInfo;
use sb_settings::Settings;
use serde_json::{json, Value as Json};
use world::*;

#[test]
fn bindings() {
    assert_bindings("ed-lua/editor", ed_lua::editor::register);
}

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`. The game of Dark Souls III has the library and the
/// maps; the goals of characters are only in the project.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ui_project");
    for (name, data) in files() {
        let of = if ["m30_00_00_00", "aicommon"].contains(&name) { "game" } else { "project" };
        let path = folder.join(format!("{of}/script/{name}.luabnd.dcx"));
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &data).unwrap();
        }
        assert!(fs::read(&path).unwrap() == data, "{} is old: UPDATE_FIXTURES=1", path.display());
    }
}

fn names(files: &[BinderFile]) -> Vec<&str> {
    files.iter().map(|file| file.name.as_deref().unwrap()).collect()
}

fn entry<'a>(files: &'a [BinderFile], name: &str) -> &'a [u8] {
    let found = files.iter().find(|file| file.name.as_deref() == Some(name));
    &found.unwrap_or_else(|| panic!("{name} isn't in {:?}", names(files))).bytes
}

fn cells(row: &Json) -> Vec<&str> {
    row["cells"].as_array().unwrap().iter().map(|cell| cell.as_str().unwrap()).collect()
}

fn search(world: &World, text: &str) {
    world.call("lua/view/search", json!({ "text": text, "exact": false }));
}

#[test]
fn the_list_has_the_binders_by_kind() {
    let world = World::new();
    let all = [
        "Battle Goals (2)",
        " 213000_battle",
        " 430000_battle",
        "Logic (1)",
        " 430000_logic",
        "Common (1)",
        " aicommon",
        "Maps (1)",
        " m30_00_00_00",
    ];
    assert_eq!(world.files(), all);
    // Who uses the goal, by the params. One without a name counts by its ID
    let row = world.row("430000_battle");
    assert_eq!(cells(&row)[2..5], ["c4300", "", "43000000 (+2)"]);
    assert_eq!(cells(&row)[5].lines().count(), 3);
    assert_eq!(cells(&world.row("213000_battle"))[4], "NpcThinkParam 4 (+4)");

    // A map's scripts are found although the map is closed, and it opens for them
    search(&world, "500100");
    assert_eq!(world.files(), ["Maps (1)", " m30_00_00_00", "  500100_battle.lua"]);
    assert_eq!(world.row("m30_00_00_00")["open"], true);
    search(&world, "thinkparam 4");
    assert_eq!(world.files(), ["Battle Goals (1)", " 213000_battle"]);
    search(&world, "");
    world.unfold("m30_00_00_00");
    world.call("lua/files/unfold", json!({ "row": world.row("Battle Goals (2)")["id"], "open": false }));
    assert_eq!(world.files()[0..2], ["Battle Goals (2)", "Logic (1)"]);
    assert_eq!(world.files()[7..], ["  500000_battle.lua", "  500100_battle.lua"]);
    assert_eq!(cells(&world.row("500100_battle.lua"))[2], "c5001");
}

#[test]
fn a_script_is_shown_as_text() {
    let world = World::new();
    let script = world.show("430000_battle");
    let shown = world.script(&script);
    assert_eq!(shown["title"], "430000_battle / 430000_battle.lua");
    assert_eq!([&shown["isBytecode"], &shown["isUnsaved"], &shown["isIncomplete"]], [true, false, false]);
    assert!(shown["text"].as_str().unwrap().contains("GetDist"), "{shown}");
    assert_eq!(shown["problems"], json!([]));

    // Its only entry stands for the binder
    assert_eq!(world.row("430000_battle")["open"], json!(null));
    assert_eq!(world.row("430000_battle")["selected"], true);

    // The first script of a map
    world.show("m30_00_00_00");
    assert_eq!(world.shown()["name"], "500000_battle.lua");

    // One that can't be read says why
    world.click("lua/files", json!({}), &world.row("213000_battle"));
    world.run("lua/view/open", json!(null)).unwrap();
    let view = world.call("lua/view", json!(null));
    assert!(view["container"]["problem"].as_str().unwrap().contains("213000_battle"), "{view}");
    assert!(cells(&world.row("213000_battle"))[6].contains("213000_battle"));
}

#[test]
fn an_edit_is_a_step_and_needs_the_text_it_was_typed_over() {
    let world = World::new();
    let script = world.show("430000_battle");
    let old = world.text(&script);
    let try_apply = |text: &str, revision: u32, follows: bool| {
        let args = json!({ "script": script, "text": text, "revision": revision, "follows": follows });
        world.try_call("lua/script/apply", args)
    };
    assert_eq!(try_apply("x = 1", 0, false).unwrap(), json!({ "state": "Applied", "revision": 1 }));
    assert_eq!(try_apply("x = 1", 1, false).unwrap(), json!({ "state": "Unchanged", "revision": 1 }));
    // Typed before the answer came
    assert_eq!(try_apply("x = 2", 0, true).unwrap()["revision"], 2);
    assert!(try_apply("x = 3", 0, false).unwrap_err().message.contains("changed elsewhere"));
    assert_eq!(world.unsaved(), ["/script/430000_battle.luabnd.dcx"]);
    assert_eq!(world.row("430000_battle")["cells"][1], "*");

    // Undo shows the script again
    world.show("aicommon");
    world.undo();
    assert_eq!((world.text(&script), &world.shown()["script"]), ("x = 1".to_owned(), &script));
    // The text changed since, whatever follows
    assert!(try_apply("x = 4", 1, true).is_err());
    world.undo();
    assert_eq!(world.text(&script), old);
    assert!(world.unsaved().is_empty());
    world.redo();
    assert_eq!(world.text(&script), "x = 1");

    // A mistake is taken, and told
    world.apply(&script, "x = = 3\ny = 1");
    let problems = world.script(&script)["problems"].clone();
    assert_eq!([&problems[0]["line"], &problems[0]["column"]], [0, 4], "{problems}");
    assert!(problems[0]["message"].as_str().unwrap().starts_with("Line 1, column 5: "));
    world.apply(&script, "x = 3 -- 한");
    assert!(world.script(&script)["problems"][0]["message"].as_str().unwrap().contains("Shift-JIS"));
}

#[test]
fn saving_writes_the_text_and_the_global_names() {
    let world = World::new();
    let script = world.show("430000_battle");
    let before = world.text(&script);
    world.apply(&script, "x = = 3");
    let report = world.save();
    assert_eq!(report.failed.len(), 1);
    assert!(report.failed[0].error.message.contains("Line 1, column 5"), "{:?}", report.failed[0].error);
    assert!(!world.path("430000_battle").exists());

    let text = format!("{before}\nBOSS = \"騎士\"\n");
    world.apply(&script, &text);
    assert!(world.save().failed.is_empty());
    assert!(world.unsaved().is_empty());
    let files = world.saved("430000_battle");
    assert_eq!(names(&files), ["430000_battle.lua", "430000_battle.luagnl", "430000_battle.luainfo"]);
    assert_eq!(sb_lua::lua_lang::shift_jis::decode(entry(&files, "430000_battle.lua")), text);
    let globals = LuaGnl::from_bytes(entry(&files, "430000_battle.luagnl")).unwrap().globals;
    assert_eq!(globals, ["Knight430000Battle_Activate", "Knight430000_Act01", "BOSS"]);
    let shown = world.script(&script);
    assert_eq!([&shown["isBytecode"], &shown["isUnsaved"]], [false, false]);
    world.wait_for_status("430000_battle", "Modified");
    // The change can still be undone
    world.undo();
    assert_eq!(world.unsaved().len(), 1);
}

#[test]
fn a_changed_lua_binder_keeps_external_edits_and_added_scripts_in_recovery() {
    const MAP: &str = "m30_00_00_00";
    let world = World::new();
    let script = world.show(MAP);
    let text = "LOCAL_CHANGE = 2\n";
    world.apply(&script, text);
    let live = world.path(MAP);
    fs::create_dir_all(live.parent().unwrap()).unwrap();
    let game = world.folder.join(format!("game/script/{MAP}.luabnd.dcx"));
    let source = fs::read(&game).unwrap();
    let mut binder = Bnd4::from_bytes(&source).unwrap();
    binder.files[1].bytes = b"OTHER_CHANGE = 3\n".to_vec();
    let mut added = binder.files[1].clone();
    added.id = 8010;
    added.name = Some("extra.lua".to_owned());
    added.bytes = b"ADDED_ELSEWHERE = 4\n".to_vec();
    binder.files.push(added.clone());
    let external = binder.to_bytes().unwrap();
    fs::write(&live, &external).unwrap();
    let report = world.save();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].error.code, sb_contract::ErrorCode::Conflict);
    assert_eq!(fs::read(&live).unwrap(), external);
    assert_eq!(world.unsaved().len(), 1);

    let recovered = world.folder.join("recovery");
    world
        .host
        .read_project(world.id, |project| project.parts.get::<ProjectFiles>()?.redirect_writes(&recovered))
        .unwrap();
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let copy = fs::read(recovered.join(format!("script/{MAP}.luabnd.dcx"))).unwrap();
    let entries = Bnd4::from_bytes(&copy).unwrap().files;
    assert_eq!(entries[0].bytes, text.as_bytes());
    assert_eq!(entries[1], binder.files[1]);
    assert_eq!(entries.last(), Some(&added));
    assert_eq!(fs::read(&live).unwrap(), external);
    assert_eq!(fs::read(&game).unwrap(), source);
    assert!(world.unsaved().is_empty());
}

#[test]
fn recovery_restores_the_original_bytecode_after_undo_of_a_same_name_replacement() {
    const MAP: &str = "m30_00_00_00";
    let world = World::new();
    let map = world.row(MAP)["id"].clone();
    let script = world.show(MAP);
    let game = world.folder.join(format!("game/script/{MAP}.luabnd.dcx"));
    let original = Bnd4::from_bytes(&fs::read(game).unwrap()).unwrap().files[0].bytes.clone();
    assert!(is_bytecode(&original));
    let new = new_script(&json!(null), "Battle", &map, 500_000, "Rat");
    world.run("lua/new/prepare", new["of"].clone()).unwrap();
    world.call("lua/delete/apply", json!({ "script": script, "constants": false }));
    world.call("lua/new/apply", new);
    assert!(world.save().failed.is_empty());
    let live = world.path(MAP);
    let mut binder = Bnd4::from_bytes(&fs::read(&live).unwrap()).unwrap();
    assert_ne!(binder.files[0].bytes, original);
    world.undo();
    world.undo();
    assert!(!world.unsaved().is_empty());

    // The restored script has no unsaved text, but the same name most recently
    // held a different script. Retain the external change to its sibling too.
    binder.files[1].bytes = b"NEWER_SIBLING = 3\n".to_vec();
    let external = binder.to_bytes().unwrap();
    fs::write(&live, &external).unwrap();
    let recovered = world.folder.join("recovery");
    world
        .host
        .read_project(world.id, |project| project.parts.get::<ProjectFiles>()?.redirect_writes(&recovered))
        .unwrap();
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let copy = fs::read(recovered.join(format!("script/{MAP}.luabnd.dcx"))).unwrap();
    let entries = Bnd4::from_bytes(&copy).unwrap().files;
    assert_eq!(entries[0].bytes, original);
    assert_eq!(entries[1], binder.files[1]);
    assert_eq!(fs::read(live).unwrap(), external);
    assert!(world.unsaved().is_empty());
}

#[test]
fn lua_publication_requires_the_file_that_was_checked_and_can_be_retried() {
    let world = World::new();
    let script = world.show("430000_battle");
    world.apply(&script, "FIRST = 1\n");
    assert!(world.save().failed.is_empty());
    let path = world.path("430000_battle");
    let first = fs::read(&path).unwrap();
    world.apply(&script, "SECOND = 2\n");
    let files = world.host.read_project(world.id, |project| Ok(project.parts.get::<ProjectFiles>()?.clone())).unwrap();
    let target = path.clone();
    files.before_write(move |_| {
        fs::write(&target, b"external").unwrap();
        Ok(())
    });
    assert_eq!(world.save().failed.len(), 1);
    assert_eq!(fs::read(&path).unwrap(), b"external");
    assert_eq!(world.unsaved().len(), 1);
    files.before_write(|_| Ok(()));
    fs::write(&path, first).unwrap();
    assert!(world.save().failed.is_empty());
    assert_eq!(entry(&world.saved("430000_battle"), "430000_battle.lua"), b"SECOND = 2\n");
    assert!(world.unsaved().is_empty());
}

#[test]
fn saving_can_compile() {
    let world = World::new();
    world.host.shared.update::<Settings, _>(|all| all.lua_editor.LuaEditor_Compile_On_Save = true);
    let script = world.show("430000_logic");
    world.apply(&script, "function New_Logic(ai)\n    ai:SetNumber(1, 2)\nend\n");
    assert!(world.save().failed.is_empty());
    let files = world.saved("430000_logic");
    assert!(is_bytecode(entry(&files, "430000_logic.lua")));
    assert_eq!(LuaGnl::from_bytes(entry(&files, "430000_logic.luagnl")).unwrap().globals, ["New_Logic"]);
    assert_eq!(world.script(&script)["isBytecode"], true);
}

fn new_script(copy_of: &Json, kind: &str, into: &Json, id: i32, name: &str) -> Json {
    let of = json!({ "copyOf": copy_of, "kind": kind, "into": into });
    json!({ "of": of, "id": id.to_string(), "name": name })
}

#[test]
fn a_copy_gets_its_own_goal_and_binder() {
    let world = World::new();
    let script = world.show("430000_battle");
    let new = |id| new_script(&script, "Battle", &json!(null), id, "");
    world.run("lua/new/prepare", new(0)["of"].clone()).unwrap();
    assert_eq!(world.call("lua/new/id", new(0)["of"].clone()), 430_001);
    let refusal = |id| world.call("lua/new/plan", new(id))["refusal"].as_str().map(str::to_owned);
    assert!(refusal(500_000).unwrap().contains("GOAL_Rat500000_Battle"));
    assert!(refusal(430_000).is_some() && refusal(0).is_some());

    let plan = world.call("lua/new/plan", new(430_500));
    let adds: Vec<_> = plan["adds"].as_array().unwrap().iter().map(|line| line.as_str().unwrap()).collect();
    assert_eq!(adds.len(), 3, "{plan}");
    assert!(adds[0].contains("430500_battle.luabnd.dcx") && adds[1].contains("GOAL_Knight430500_Battle = 430500"));
    assert!(adds[2].contains("Knight430500Battle"));

    let copy = world.call("lua/new/apply", new(430_500));
    assert_eq!(world.shown()["script"], copy);
    let text = world.text(&copy);
    assert!(text.contains("function Knight430500_Act01") && !text.contains("430000"), "{text}");
    assert_eq!(world.unsaved().len(), 2);
    // All of it is one step
    assert_eq!(world.steps(), 1);
    world.undo();
    assert!(world.unsaved().is_empty() && !world.files().iter().any(|row| row.contains("430500")));
    world.redo();
    assert_eq!(world.text(&copy), text);

    assert!(world.save().failed.is_empty());
    let files = world.saved("430500_battle");
    assert_eq!(names(&files), ["430500_battle.lua", "430500_battle.luagnl", "430500_battle.luainfo"]);
    let goals = LuaInfo::from_bytes(entry(&files, "430500_battle.luainfo")).unwrap().goals;
    assert_eq!((goals.len(), goals[0].id, &*goals[0].name), (1, 430_500, "Knight430500Battle"));
    let list = sb_lua::lua_lang::shift_jis::decode(entry(&world.saved("aicommon"), "goal_list.lua"));
    let lines: Vec<_> = list.lines().filter(|line| line.contains("Knight")).collect();
    assert_eq!(lines, ["GOAL_Knight430000_Battle = 430000", "GOAL_Knight430500_Battle = 430500"]);
    // The scripts that weren't touched stay compiled
    assert!(is_bytecode(entry(&world.saved("aicommon"), "common.lua")));

    // A file of the project alone goes into the backup folder
    let args = json!({ "script": copy });
    let state = world.call("lua/delete/plan", args.clone());
    assert_eq!([&state["refusal"], &state["suggestsConstants"]], [&json!(null), &json!(true)]);
    world.call("lua/delete/apply", json!({ "script": copy, "constants": true }));
    assert!(!world.files().iter().any(|row| row.contains("430500")));
    world.save();
    assert!(!world.path("430500_battle").exists() && world.unsaved().is_empty());
}

#[test]
fn a_new_lua_binder_never_overwrites_a_file_that_appears_or_changes_before_removal() {
    let world = World::new();
    let script = world.show("430000_battle");
    let new = new_script(&script, "Battle", &json!(null), 430_500, "");
    world.run("lua/new/prepare", new["of"].clone()).unwrap();
    let copy = world.call("lua/new/apply", new);
    let live = world.path("430500_battle");
    fs::create_dir_all(live.parent().unwrap()).unwrap();
    fs::write(&live, b"external").unwrap();
    let report = world.save();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(fs::read(&live).unwrap(), b"external");
    assert_eq!(world.unsaved(), ["/script/430500_battle.luabnd.dcx"]);
    fs::rename(&live, world.folder.join("external")).unwrap();
    assert!(world.save().failed.is_empty());
    let original = fs::read(&live).unwrap();
    assert!(world.unsaved().is_empty());
    world.call("lua/delete/apply", json!({ "script": copy, "constants": true }));
    fs::write(&live, b"replaced").unwrap();
    let report = world.save();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].error.code, sb_contract::ErrorCode::Conflict);
    assert_eq!(fs::read(&live).unwrap(), b"replaced");
    assert_eq!(world.unsaved(), ["/script/430500_battle.luabnd.dcx"]);
    fs::write(&live, &original).unwrap();
    assert!(world.save().failed.is_empty());
    assert!(!live.exists() && world.unsaved().is_empty());
}

#[test]
fn reverting_a_lua_binder_cannot_be_recovered_by_copying_files() {
    let world = World::new();
    let script = world.show("430000_logic");
    world.apply(&script, "x = 1");
    assert!(world.save().failed.is_empty());
    let live = world.path("430000_logic");
    let original = fs::read(&live).unwrap();
    world.call("lua/delete/apply", json!({ "script": script, "constants": false }));
    let recovered = world.folder.join("recovery");
    world
        .host
        .read_project(world.id, |project| project.parts.get::<ProjectFiles>()?.redirect_writes(&recovered))
        .unwrap();
    let report = world.save();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(world.unsaved(), ["/script/430000_logic.luabnd.dcx"]);
    assert_eq!(fs::read(live).unwrap(), original);
    assert!(!recovered.join("script/430000_logic.luabnd.dcx").exists());
}

#[test]
fn a_new_script_uses_a_free_id_when_a_map_has_the_largest_possible_id() {
    let name = "m30_00_00_00";
    let world = World::with_files(|folder| {
        let game = folder.join(format!("game/script/{name}.luabnd.dcx"));
        let mut binder = Bnd4::from_bytes(&fs::read(&game).unwrap()).unwrap();
        binder.files[1].id = i32::MAX;
        fs::write(game, binder.to_bytes().unwrap()).unwrap();
    });
    let map = world.row(name)["id"].clone();
    let new = new_script(&json!(null), "Battle", &map, 501_000, "Cat");
    world.run("lua/new/prepare", new["of"].clone()).unwrap();
    world.call("lua/new/apply", new);
    let report = world.save();
    assert!(report.failed.is_empty(), "{report:?}");
    let files = world.saved(name);
    assert_eq!(files[1].id, i32::MAX);
    assert_eq!(files[2].id, 1001);
}

#[test]
fn new_scripts_go_into_a_map_or_a_binder_of_their_own() {
    let world = World::new();
    let map = world.row("m30_00_00_00")["id"].clone();
    let new = new_script(&json!(null), "Battle", &map, 501_000, "Cat");
    world.run("lua/new/prepare", new["of"].clone()).unwrap();
    assert_eq!(world.call("lua/new/id", new["of"].clone()), 501_000);
    let bad = new_script(&json!(null), "Battle", &map, 501_000, "1 Cat");
    assert!(world.call("lua/new/plan", bad)["refusal"].is_string());
    let made = world.call("lua/new/apply", new.clone());
    assert!(world.text(&made).starts_with("function Cat501000Battle_Activate(ai, goal)"));
    assert!(world.call("lua/new/plan", new)["refusal"].as_str().unwrap().contains("501000_battle.lua"));
    assert_eq!(world.files().last().unwrap(), "  501000_battle.lua*");
    world.save();
    let files = world.saved("m30_00_00_00");
    assert_eq!(names(&files)[..3], ["500000_battle.lua", "500100_battle.lua", "501000_battle.lua"]);
    assert_eq!(files[2].id, 1002);
    assert_eq!(LuaInfo::from_bytes(entry(&files, "m30_00_00_00.luainfo")).unwrap().goals.len(), 3);

    // Without its goals, and the one before it is shown
    world.call("lua/delete/apply", json!({ "script": made, "constants": false }));
    assert_eq!(world.shown()["name"], "500100_battle.lua");
    world.save();
    let files = world.saved("m30_00_00_00");
    assert_eq!(files.len(), 4);
    assert_eq!(LuaInfo::from_bytes(entry(&files, "m30_00_00_00.luainfo")).unwrap().goals.len(), 2);

    // The game's binder is used again when the project's copy is deleted
    let script = world.show("430000_logic");
    let delete = json!({ "script": script, "constants": false });
    assert!(world.try_call("lua/delete/apply", delete.clone()).unwrap_err().message.contains("Only the game"));
    world.apply(&script, "x = 1");
    world.save();
    world.call("lua/delete/apply", delete);
    assert_eq!(cells(&world.row("430000_logic"))[1], "*");
    assert!(!cells(&world.row("430000_logic"))[7].is_empty());
    world.save();
    assert!(!world.path("430000_logic").exists());
    let script = world.show("430000_logic");
    assert!(world.text(&script).contains("COMMON_Initialize"));

    let logic = new_script(&json!(null), "Logic", &json!(null), 7000, "Dog");
    world.run("lua/new/prepare", logic["of"].clone()).unwrap();
    world.call("lua/new/apply", logic);
    assert!(world.files().contains(&" 007000_logic*".to_owned()), "{:?}", world.files());
}

fn run_search(world: &World, text: &str, change: Json) -> Result<Json, String> {
    let mut args = json!({
        "text": text, "binder": "", "matchCase": false, "wholeWord": false, "regex": false,
        "battle": true, "logic": true, "common": true, "other": true
    });
    for (key, value) in change.as_object().unwrap() {
        args[key] = value.clone();
    }
    world.run("lua/search/run", args)
}

#[test]
fn global_search() {
    let world = World::new();
    let state = run_search(&world, "getdist(", json!({})).unwrap();
    assert_eq!([&state["lines"], &state["scripts"]], [3, 2], "{state}");
    let args = json!({ "run": state["run"], "text": "", "exact": false });
    let rows = world.list("lua/search", args.clone()).1;
    let shown: Vec<_> = rows.iter().map(cells).collect();
    assert_eq!(shown[0][0], "430000_battle");
    assert_eq!(shown[1][2..4], ["GetDist(", "TARGET_ENE_0)"]);
    assert_eq!(shown[2][0], "m30_00_00_00 / 500100_battle.lua");
    assert_eq!(rows.len(), 5);

    // A click shows the line
    world.click("lua/search", args.clone(), &rows[4]);
    let view = world.call("lua/view", json!(null));
    assert_eq!(view["script"]["name"], "500100_battle.lua");
    assert_eq!(view["jump"]["line"].to_string(), cells(&rows[4])[0]);

    world.call("lua/search/fold", json!({ "row": rows[0]["id"], "open": false }));
    assert_eq!(world.list("lua/search", args.clone()).1.len(), 4);
    world.call("lua/search/fold", json!({ "row": null, "open": false }));
    assert_eq!(world.list("lua/search", args.clone()).1.len(), 2);
    world.call("lua/search/fold", json!({ "row": null, "open": true }));
    let filtered = json!({ "run": state["run"], "text": "target_ene", "exact": false });
    assert_eq!(world.list("lua/search", filtered).1.len(), 2);

    let lines = |text: &str, change: Json| run_search(&world, text, change).unwrap()["lines"].clone();
    assert_eq!(lines("getdist(", json!({ "matchCase": true })), 0);
    assert_eq!(lines("GetDis", json!({ "wholeWord": true })), 0);
    assert_eq!(lines("GetDist", json!({ "wholeWord": true, "binder": "M30" })), 2);
    assert_eq!(lines(r"Get\w+\(\d", json!({ "regex": true })), 2);
    assert_eq!(lines("GetDist", json!({ "battle": false })), 0);
    assert!(run_search(&world, "(", json!({ "regex": true })).unwrap_err().contains("regex"));
}

#[test]
fn names_are_known_from_the_library_and_the_binder() {
    let world = World::new();
    let script = world.show("430000_battle");
    world.run("lua/names/read", json!({ "script": script })).unwrap();
    let suggestions = world.call("lua/suggest", json!({ "script": script }));
    let detail = |name: &str| {
        let found = suggestions.as_array().unwrap().iter().find(|of| of["name"] == name);
        found.unwrap_or_else(|| panic!("no {name}"))["detail"].as_str().unwrap().to_owned()
    };
    assert_eq!(detail("Knight430000_Act01"), "Knight430000_Act01(ai, goal)  in 430000_battle.lua");
    assert_eq!(detail("COMMON_Initialize"), "COMMON_Initialize(ai, name)  in aicommon");
    assert_eq!(detail("GOAL_COMMON_Attack"), "GOAL_COMMON_Attack = 2100");
    assert!(detail("GetDist").starts_with("ai:GetDist(target) → number"));
    assert!(detail("SetNumber").contains("Called 1 times"));

    let hover = |line: &str, word: &str| {
        let start = line.find(word).unwrap();
        world.call("lua/hover", json!({ "line": line, "start": start, "end": start + word.len() }))
    };
    let common = hover("    COMMON_Initialize(ai)", "COMMON_Initialize");
    assert_eq!(common["signature"], "function COMMON_Initialize(ai, name)");
    assert_eq!(
        hover("x = GOAL_Rat500000_Battle", "GOAL_Rat500000_Battle")["signature"],
        "GOAL_Rat500000_Battle = 500000"
    );
    assert!(hover("  ai:GetDist(1)", "GetDist")["signature"].as_str().unwrap().starts_with("ai:GetDist("));
    assert_eq!(hover("Goal.Activate()", "Activate"), json!(null));

    let go = |name: &str| world.run("lua/definition/go", json!({ "script": script, "name": name }));
    go("Knight430000_Act01").unwrap();
    assert_eq!(world.call("lua/view", json!(null))["jump"]["script"], script);
    go("GOAL_COMMON_Attack").unwrap();
    assert_eq!(world.shown()["name"], "goal_list.lua");
    assert!(go("Nothing").unwrap_err().contains("Nothing"));
}

#[test]
fn the_outline_and_links() {
    let world = World::new();
    // The binder isn't read when the link comes
    world.navigate(&["select", "430000_battle", "430000_battle.lua", "4"]).unwrap();
    world.run("lua/view/open", json!(null)).unwrap();
    let view = world.call("lua/view", json!(null));
    assert_eq!(view["jump"]["line"], 4);
    let script = view["script"]["script"].clone();
    let outlined = |text: &str| world.call("lua/outline", json!({ "script": script, "text": text, "exact": false }));
    let filtered = outlined("act01+3004");
    let count = |part: &str| filtered[part].as_array().unwrap().len();
    assert_eq!([count("definitions"), count("spEffects"), count("animations")], [0, 0, 0]);
    assert_eq!(outlined("3004")["animations"].as_array().unwrap().len(), 1);
    let outline = outlined("");
    let functions = outline["definitions"].as_array().unwrap().iter().map(|of| of["name"].as_str().unwrap());
    assert_eq!(functions.collect::<Vec<_>>(), ["Knight430000Battle_Activate", "Knight430000_Act01"]);
    assert_eq!([&outline["spEffects"][0]["id"], &outline["animations"][0]["name"]], ["5020", "a000_003004"]);
    assert_eq!(outline["animations"][0]["uses"].as_array().unwrap().len(), 2);
    assert_eq!(outline["character"], "c4300");
    world.navigate(&["select", "m30_00_00_00", "500100_BATTLE.lua"]).unwrap();
    assert_eq!(world.shown()["name"], "500100_battle.lua");
    assert!(world.navigate(&["select", "nothing"]).is_err());
    assert!(world.navigate(&["select", "m30_00_00_00", "nothing.lua"]).is_err());
}
