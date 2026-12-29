use super::*;
use std::fs;

const FILE: &str = "s10_00_0010";

fn world() -> World {
    let w = World::with(|r| {
        ed_cutscene::register(r);
        scripts::register(r)
    });
    let file = "cutscene/s10_00_0010.cutscenebnd.dcx";
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ed-cutscene/tests/fixtures/ui_project/game");
    let dest = w.folder.0.join("game").join(file);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::copy(root.join(file), dest).unwrap();
    w.open();
    w
}

#[test]
fn cutscene_event_keys_and_all_or_nothing_property_edits() {
    let w = world();
    let s = w.session();
    let list = || s.value("list_cutscenes", json!({"filter":FILE}));
    let file = list();
    assert_eq!(file["total"], 1);
    let main = s.value("get_cutscene", json!({"file":file["files"][0]["path"]}));
    assert_eq!(main["cuts"][0]["name"], "cut0010");
    let target = json!({"file":FILE,"cut":"0","eventId":7});
    let get = || s.value("get_cutscene_event", target.clone());
    let sub = get();
    assert_eq!(sub["timeline"], 5);
    assert_eq!(sub["start"], 2);
    assert_eq!(sub["resource"]["type"], "Subtitle");
    assert_eq!(sub["parameters"][2]["keyframes"][0].as_array().unwrap().len(), 4);
    let name = sub["parameters"][0]["name"].as_str().unwrap();
    let cut = s.value("get_cutscene", json!({"file":FILE,"cut":"Cut0010","resourceFilter":sub["resource"]["name"]}));
    assert_eq!(cut["events"][0]["parameters"][2]["keyframed"], true);
    assert_eq!(s.value("select_cutscene", target.clone())["selected"], "s10_00_0010 / cut0010");
    let mut change = target.clone();
    change["duration"] = 12.into();
    change["params"] = json!({(name):"2.5"});
    w.set(json!({"Mcp_Allow_Edits":false}));
    assert!(s.tool("set_cutscene_event", change.clone()).1);
    w.set(json!({"Mcp_Allow_Edits":true}));
    change["timelineParams"] = json!({"missing":"1"});
    assert!(s.tool("set_cutscene_event", change.clone()).1);
    assert_eq!(sub, get());
    change.as_object_mut().unwrap().remove("timelineParams");
    assert_eq!(s.value("set_cutscene_event", change)["changed"], 2);
    assert_eq!(get()["parameters"][0]["value"], "2.5");
    assert_eq!(get()["duration"], 12);
    assert_eq!(list()["files"][0]["modified"], true);
    s.value("undo", json!({"editor":"cutscenes"}));
    assert_eq!(get(), sub);
}

#[test]
fn cutscene_copies_can_share_or_fork_resources_and_reject_invalid_event_numbers() {
    let w = world();
    let s = w.session();
    w.set(json!({"Mcp_Allow_Edits":true}));
    let target = json!({"file":FILE,"cut":"cut0010","eventId":7});
    let sub = s.value("get_cutscene_event", target.clone());
    let copy = s.value("duplicate_cutscene_event", target.clone());
    assert_eq!(copy["resource"], sub["resource"]["name"]);
    let mut new = target.clone();
    new["newResource"] = true.into();
    let second = s.value("duplicate_cutscene_event", new);
    assert_ne!(second["id"], copy["id"]);
    assert_ne!(second["resource"], copy["resource"]);
    let set = json!({"file":FILE,"resource":second["resource"],"name":"said"});
    assert_eq!(s.value("set_cutscene_resource", set)["resource"], "said");
    let mut select = target.clone();
    select["eventId"] = second["id"].clone();
    assert_eq!(s.value("delete_cutscene_event", select.clone())["resource"], "said");
    assert!(s.tool("select_cutscene", select.clone()).1);
    s.value("undo", json!({"editor":"cutscenes"}));
    assert_eq!(s.value("get_cutscene_event", select)["resource"]["name"], "said");
    assert_eq!(s.value("get_cutscene_event", target), sub);
}
