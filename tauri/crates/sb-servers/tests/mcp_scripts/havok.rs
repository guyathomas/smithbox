use super::*;
use sb_contract::ProjectType;
use std::{fs, path::Path};

pub(super) fn world(game: ProjectType) -> World {
    let w = World::game(game, |r| {
        ed_havok::register(r);
        scripts::register(r)
    });
    let folder = if game == ProjectType::AC6 { "ui_project_ac6" } else { "ui_project" };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ed-havok/tests/fixtures").join(folder);
    for name in ["game/chr", "project/chr", "game/action/script"] {
        let Ok(files) = fs::read_dir(root.join(name)) else { continue };
        let dest = w.folder.0.join(name);
        fs::create_dir_all(&dest).unwrap();
        for f in files {
            let f = f.unwrap();
            fs::copy(f.path(), dest.join(f.file_name())).unwrap();
        }
    }
    if game == ProjectType::ER {
        let folder = w.folder.0.join("project/.smithbox/Project/HAVOK/Templates");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("category.json"),
            json!({"Name":"Test clips","File":"c0000.hkx","Category":{"Default":25},
           "Groups":[{"Name":"Attacks","Ids":[3002,3003,9999]}]})
            .to_string(),
        )
        .unwrap();
        fs::write(
            folder.join("state.json"),
            json!({"Name":"Test states","Kind":"State","StateMachine":"Attack_SM",
            "TemplateMatch":r"^Attack(\d+)$","Id":{"Default":3040,"Max":999999},"Count":{"Default":2,"Min":1,"Max":5}})
            .to_string(),
        )
        .unwrap();
    }
    w.open();
    w.set(json!({"Mcp_Allow_Edits":false}));
    w
}

#[test]
fn havok_object_selection_fields_and_history() {
    let world = world(ProjectType::ER);
    let s = world.session();
    let list = s.value("list_havok_files", json!({}));
    assert_eq!(list["categories"].as_array().unwrap().len(), 8);
    assert!(s.tool("list_havok_files", json!({"category":"behavior"})).1);
    let files = s.value("list_havok_files", json!({"category":"Character","binder":"c2010"}));
    assert_eq!(files["total"], 3);
    let mut arg = json!({"category":"character","binder":"C2010","file":"c2010.hkx"});
    s.value("select_havok_file", arg.clone());
    let all = s.value("get_havok_file", arg.clone());
    let clip = all["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["class"] == "hkbClipGenerator")
        .unwrap_or_else(|| panic!("{all}"));
    arg["object"] = clip["object"].clone();
    let before = s.value("get_havok_file", arg.clone());
    let mut edit = arg.clone();
    edit["values"] = json!({"m_playbackSpeed":"0.62","m_name":"updated"});
    assert!(s.tool("set_havok_fields", edit.clone()).1);
    world.set(json!({"Mcp_Allow_Edits":true}));
    let mut bad = edit.clone();
    bad["values"]["m_playbackSpeed"] = "bad".into();
    assert!(s.tool("set_havok_fields", bad).1);
    assert_eq!(before, s.value("get_havok_file", arg.clone()));
    assert_eq!(s.value("set_havok_fields", edit)["changed"], 2);
    arg["object"] = "updated".into();
    assert_eq!(s.value("get_havok_file", arg.clone())["fields"]["m_playbackSpeed"], "0.62");
    s.value("undo", json!({"editor":"havok"}));
    arg["object"] = clip["object"].clone();
    assert_eq!(before, s.value("get_havok_file", arg));
}

fn graph(mut args: Value) -> Value {
    args["binder"] = "c2010".into();
    args["file"] = "c9997.hkx".into();
    args
}

#[test]
fn behavior_graph_edits_are_reversible_and_hks_is_paired() {
    let w = world(ProjectType::ER);
    let s = w.session();
    assert_eq!(s.value("list_behavior_files", json!({"filter":"C2010"}))["count"], 1);
    let graphs = s.value("list_behavior_graphs", json!({"binder":"C2010"}));
    assert_eq!(graphs["count"], 1);
    let nodes = s.value("list_behavior_nodes", graph(json!({"class":"hkbStateMachine","includeUnnamed":true})));
    let machine = nodes["nodes"].as_array().unwrap().iter().find(|o| o["class"] == "hkbStateMachine").unwrap();
    let arg = graph(json!({"node":machine["node"]}));
    let info = s.value("get_behavior_node", arg.clone());
    assert!(info["states"].is_array());
    assert_eq!(s.value("select_behavior_file", arg)["selected"], machine["node"]);
    let templates = s.value("list_behavior_templates", json!({}));
    assert!(templates["count"].as_i64().unwrap() > 0, "{templates}");
    let names = || s.value("get_behavior_names", graph(json!({"table":"events"})));
    let before = names();
    let event = graph(json!({"name":"CustomEvent"}));
    assert!(s.tool("add_behavior_event", event.clone()).1);
    w.set(json!({"Mcp_Allow_Edits":true}));
    assert_eq!(s.value("add_behavior_event", event)["result"]["index"], before["count"]);
    assert_eq!(names()["names"].as_array().unwrap().last().unwrap()["name"], "CustomEvent");
    s.value("delete_behavior_name", graph(json!({"table":"events","name":"CustomEvent"})));
    assert_eq!(names(), before);
    let undo = || s.value("undo", json!({"editor":"behaviors"}));
    undo();
    assert_ne!(names(), before);
    undo();
    assert_eq!(names(), before);
    let checked = s.value("run_checks", json!({"editor":"behaviors","file":"c2010","graph":"c9997.hkx"}));
    assert_eq!(checked["checked"].as_array().unwrap().len(), 1);
    let scripts = s.value("list_behavior_scripts", graph(json!({})));
    assert!(!scripts["scripts"].as_array().unwrap().is_empty(), "{scripts}");
    let read = || s.value("get_behavior_script", graph(json!({"script":"c2010","find":"hkbFireEvent"})));
    let original = read();
    assert!(original["count"].as_u64().unwrap() > 0);
    let edit = graph(json!({"script":"c2010","find":"hkbFireEvent","replace":"newEvent","all":true}));
    assert_eq!(s.value("edit_behavior_script", edit)["changed"], true);
    assert_eq!(read()["count"], 0);
    undo();
    assert_eq!(read(), original);
}

#[test]
fn templates_share_the_editor_plans_and_each_commit_is_one_undo_step() {
    let w = world(ProjectType::ER);
    let s = w.session();
    let a = graph(json!({"template":"Test clips"}));
    let b = graph(json!({"template":"Test states"}));
    let plan = |args: Value| s.value("apply_behavior_template", args)["plan"].clone();
    let first = plan(a.clone());
    assert_eq!(first["rows"][0]["status"], "NoSelector");
    assert_eq!(first["rows"][1]["status"], "Add");
    let mut blocked = a.clone();
    blocked["apply"] = true.into();
    assert!(s.tool("apply_behavior_template", blocked).1);
    w.set(json!({"Mcp_Allow_Edits":true}));
    for args in [a, b] {
        let before = plan(args.clone());
        assert!(before["toAdd"].as_u64().unwrap() > 0, "{before}");
        let mut change = args.clone();
        change["apply"] = true.into();
        let done = s.value("apply_behavior_template", change);
        assert_eq!(done["plan"], before);
        assert_eq!(done["added"], before["toAdd"]);
        assert_eq!(plan(args.clone())["toAdd"], 0);
        s.value("undo", json!({"editor":"behaviors"}));
        assert_eq!(plan(args), before);
    }
}
