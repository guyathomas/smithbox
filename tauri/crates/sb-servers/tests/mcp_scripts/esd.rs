use super::*;
use ed_esd::esd_core::expr::Expr;
use sb_containers::{BinderFile, Bnd4};
use sb_io::SoulsFile;
use sb_scripts::{
    esd::{CommandCall, Condition, ConditionId, State},
    Esd,
};
use std::fs;

const MAP: &str = "m10_00_00_00.talkesdbnd";
fn setup() -> World {
    let world = World::with(|r| {
        ed_esd::register(r);
        scripts::register(r);
    });
    let mut script = Esd::new(true, 3);
    let code = |n| Expr::int(n).encode();
    let flag = CommandCall::new(1, 11, vec![code(101), code(1)]);
    script.conditions.push(Condition {
        target_state: Some(1),
        pass_commands: vec![flag],
        evaluator: code(1),
        ..Default::default()
    });
    let state = State { conditions: vec![ConditionId(0)], ..Default::default() };
    script.state_groups.insert(1, [(0, state.clone()), (1, State::default()), (2, state)].into_iter().collect());
    let name = Some(r"N:\FDP\data\INTERROOT_win64\script\talk\t300000.esd".to_owned());
    let file = BinderFile { id: 1, name, bytes: script.to_bytes().unwrap(), ..Default::default() };
    let bnd = Bnd4 { version: "17B12F43".to_owned(), files: vec![file], ..Default::default() };
    let folder = world.folder.0.join("game/script/talk");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(format!("{MAP}.dcx")), bnd.to_bytes().unwrap()).unwrap();
    world.set(json!({"Mcp_Allow_Edits":true,"Mcp_Allow_Saving":true}));
    world.open();
    world
}

#[test]
fn shared_conditions_use_the_editor_expression_compiler_and_vanilla_comparison() {
    let world = setup();
    let s = world.session();
    let files = s.value("list_esd_files", json!({"kind":"Talk","filter":MAP}));
    assert_eq!(files["count"], 1);
    let get = || s.value("get_esd", json!({"file":MAP,"machine":"1"}));
    let before = get();
    let first = &before["states"][0]["conditions"][0];
    assert_eq!(first["sharedBy"], 2);
    assert_eq!(first["target"], 1);
    let mut condition = json!({"file":MAP,"machine":"1","state":0,"condition":"0","test":"0","target":"100"});
    assert!(s.tool("set_esd_condition", condition.clone()).1);
    assert_eq!(get(), before);
    condition["target"] = "none".into();
    let edited = s.value("set_esd_condition", condition);
    assert_eq!(edited["changed"], 2);
    assert_eq!(edited["sharedBy"], 2);
    assert!(get()["states"][2]["conditions"][0].get("target").is_none());
    let mut command = json!({"file":MAP,"machine":"1","state":0,"condition":"0","list":"pass","command":0,"args":{"0":"201","1":"("}});
    assert!(s.tool("set_esd_command_args", command.clone()).1);
    command["args"]["1"] = "0".into();
    assert_eq!(s.value("set_esd_command_args", command)["changed"], 2);
    assert_eq!(get()["states"][2]["conditions"][0]["pass"][0]["args"], json!(["201", "0"]));
    let compare = || s.value("compare_vanilla", json!({"editor":"esd","file":MAP}));
    assert_eq!(compare()["esds"][0]["modifiedMachines"], json!([1]));
    for _ in 0..2 {
        s.value("undo", json!({"editor":"esd"}));
    }
    assert_eq!(get(), before);
    assert_eq!(compare()["esds"][0]["status"], "unchanged");
}

#[test]
fn esd_link_guards_copy_and_delete_and_catalog() {
    let world = setup();
    let s = world.session();
    let file = json!({"file":MAP});
    let machines = || s.value("get_esd", file.clone());
    assert_eq!(machines()["machines"][0]["states"], 3);
    assert!(s.tool("delete_esd_state", json!({"file":MAP,"machine":"1","state":1})).1);
    assert!(s.tool("delete_esd_machine", json!({"file":MAP,"machine":"1"})).1);
    let copy = s.value("add_esd_state", json!({"file":MAP,"machine":"1","copyOf":0}));
    let id = copy["state"].as_i64().unwrap();
    let selection = json!({"file":MAP,"machine":"1","state":id});
    s.value("select_esd_state", selection.clone());
    s.value("delete_esd_state", selection);
    let machine = s.value("add_esd_machine", file.clone());
    let label = machine["machine"].as_str().unwrap();
    assert!(label.starts_with('x'));
    s.value("select_esd_state", json!({"file":MAP,"machine":label,"state":0}));
    s.value("delete_esd_machine", json!({"file":MAP,"machine":label}));
    assert_eq!(machines()["machines"].as_array().unwrap().len(), 1);
    let resource = s.request("resources/read", json!({"uri":"smithbox://esd/talk"}));
    let reference = resource["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(reference.contains("ESD TALK SCRIPTS") && reference.contains("## Commands (bank:id)"));
}
