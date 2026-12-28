use super::*;
use sb_containers::{binder::FileFlags, BinderFile, Bnd4, DcxType};
use std::fs;

fn lua() -> World {
    let world = World::with(|r| {
        ed_lua::register(r);
        scripts::register(r);
    });
    let entry = |id, name: &str, text: &str| {
        BinderFile::new(FileFlags::FLAG1, id, Some(name.to_owned()), text.as_bytes().to_vec())
    };
    let binder = Bnd4 {
        files: vec![entry(0, "a.lua", "local first = 1\nlocal last = 1\n"), entry(1, "b.lua", "local second = 2\n")],
        ..Default::default()
    };
    let file = world.folder.0.join("game/script/m10_00_00_00.luabnd.dcx");
    fs::write(file, sb_containers::write_file(&binder, DcxType::DcxDflt10000_44_9).unwrap()).unwrap();
    world.set(json!({"Mcp_Allow_Edits":true,"Mcp_Allow_Saving":true}));
    world.open();
    world
}

#[test]
fn per_script_undo_keeps_other_text_in_the_same_binder_through_save_and_reopen() {
    let world = lua();
    let s = world.session();
    let file = "m10_00_00_00";
    let get = |entry: &str| s.value("get_lua_script", json!({"file":file,"entry":entry,"lineNumbers":false}));
    assert!(s.value("list_lua_files", json!({"kind":"map"}))["total"].as_u64().unwrap() > 0);
    assert_eq!(
        s.value("list_lua_scripts", json!({"file":"/script/m10_00_00_00.luabnd.dcx"}))["scripts"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let original = get("a");
    let mut change = json!({"file":file,"entry":"a.lua","find":"= 1","replace":"= 10"});
    assert!(s.tool("replace_lua_text", change.clone()).1);
    change["all"] = true.into();
    assert_eq!(s.value("replace_lua_text", change)["replaced"], 2);
    let set = |text: &str| s.value("set_lua_script", json!({"file":file,"entry":"b","text":text}));
    assert_eq!(set("local second = 12\r\n")["changed"], true);
    assert_eq!(s.value("search_lua", json!({"text":"LOCAL","file":file}))["hits"], 3);
    let undo = json!({"editor":"lua","script":"m10_00_00_00/a"});
    let result = s.value("undo", undo.clone());
    assert_eq!(result["undone"], "Lua edit of m10_00_00_00|a.lua");
    assert_eq!(get("a"), original);
    assert!(s.tool("undo", undo).1);
    assert_eq!(get("b")["text"], "local second = 12\n");
    let compare = || s.value("compare_vanilla", json!({"editor":"lua","file":file}));
    assert_eq!(compare()["unsaved"], json!(["b.lua"]));
    assert_eq!(s.value("save", json!({"target":"lua"}))["lua"], "Saved 1 Lua binder(s).");
    let close = world.call("project/close", json!({"project":world.project()})).unwrap();
    world.host.shared.tasks().wait(serde_json::from_value(close).unwrap()).unwrap();
    world.open();
    assert_eq!(get("a"), original);
    assert_eq!(get("b")["text"], "local second = 12\n");
    assert_eq!(get("b")["modified"], Value::Null);
    assert_eq!(compare()["modified"], json!(["b.lua"]));
    assert_eq!(compare()["unsaved"], json!([]));
}

#[test]
fn syntax_errors_stay_editable_but_cannot_be_saved() {
    let world = lua();
    let s = world.session();
    let mut args = json!({"file":"m10_00_00_00","entry":"a.lua","text":"local bad ="});
    let invalid = s.value("set_lua_script", args.clone());
    assert!(invalid["syntaxProblems"].as_array().is_some_and(|a| !a.is_empty()));
    assert!(invalid["saveProblem"].is_string());
    let report = s.value("run_checks", json!({"editor":"lua"}));
    assert!(report.to_string().contains("CannotSave"), "{report}");
    let save = s.value("save", json!({"target":"lua"}));
    assert!(save["lua"].as_str().unwrap().contains("Not saved"));
    world.set(json!({"Mcp_Allow_Edits":false}));
    assert!(s.tool("set_lua_script", args.clone()).1);
    args.as_object_mut().unwrap().remove("text");
    args["line"] = 1.into();
    assert_eq!(s.value("select_lua_script", args)["selected"], "m10_00_00_00|a.lua");
    world.set(json!({"Mcp_Allow_Edits":true}));
    s.value("undo", json!({"editor":"lua"}));
    let report = s.value("run_checks", json!({"editor":"lua"}));
    assert!(!report.to_string().contains("CannotSave"));
}
