use super::*;
use sb_containers::DcxType;
use sb_scripts::emevd::{Emevd, Event, Game, Instruction, Parameter, RestBehaviorType};
use std::fs;

const FILE: &str = "m10_00_00_00";

fn setup() -> World {
    let world = World::with(|r| {
        ed_emevd::register(r);
        scripts::register(r);
    });
    let mut ev = Event::new(100, RestBehaviorType::Default);
    ev.instructions = vec![
        Instruction::new(2003, 2, vec![100, 0, 0, 0, 1, 0, 0, 0]),
        Instruction::new(1000, 101, vec![1, 1, 1, 0]),
        Instruction::new(1014, 1, Vec::new()),
    ];
    ev.parameters = vec![Parameter { byte_count: 4, ..Default::default() }];
    let script = Emevd { events: vec![ev], ..Emevd::new(Game::Sekiro) };
    let folder = world.folder.0.join("game/event");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join(format!("{FILE}.emevd.dcx")),
        sb_containers::write_file(&script, DcxType::DcxDflt10000_44_9).unwrap(),
    )
    .unwrap();
    world.set(json!({"Mcp_Allow_Edits":true,"Mcp_Allow_Saving":true}));
    world.open();
    world
}

#[test]
fn event_edits_and_script_structure_share_one_history() {
    let world = setup();
    let s = world.session();
    let scripts = s.value("list_emevd_files", json!({"filter":FILE}));
    assert_eq!(scripts["count"], 1);
    let args = json!({"file":format!("event/{FILE}.emevd.dcx"),"instruction":"Set Event Flag"});
    let events = s.value("list_emevd_events", args);
    assert_eq!(events["events"][0], json!({"id":100,"instructions":3,"parameters":1}));
    let get = |id: i64| s.value("get_emevd_event", json!({"file":FILE,"eventId":id}));
    let original = get(100);
    assert_eq!(original["instructions"][0]["args"][0]["param"], "X0_4");
    let mut set = json!({"file":FILE,"eventId":100,"instructionIndex":0,"args":{"0":"101","Flag State":"300"}});
    assert!(s.tool("set_emevd_args", set.clone()).1);
    assert_eq!(get(100), original);
    set["args"]["Flag State"] = "OFF".into();
    let result = s.value("set_emevd_args", set.clone());
    assert_eq!(result["changed"], 2);
    assert!(result["changes"].to_string().contains("default changed"));
    assert_eq!(s.value("set_emevd_args", set)["changed"], 0);
    let compare = || s.value("compare_vanilla", json!({"editor":"emevd","file":FILE}));
    assert_eq!(compare()["modified"], json!([100]));
    let undo = || s.value("undo", json!({"editor":"emevd"}));
    undo();
    assert_eq!(get(100), original);

    let add = json!({"file":FILE,"eventId":200,"restBehavior":"Restart"});
    assert_eq!(s.value("add_emevd_event", add.clone())["rest"], "Restart");
    assert!(s.tool("add_emevd_event", add).1);
    let copy =
        json!({"file":FILE,"eventId":200,"afterIndex":-1,"copyFromIndex":0,"copyFromEventId":100,"args":{"0":"3000"}});
    let copied = s.value("insert_emevd_instruction", copy);
    assert!(copied["note"].as_str().unwrap().contains("weren't copied"));
    let first = get(200)["instructions"][0].clone();
    assert_eq!(first["args"][0]["param"], Value::Null);
    assert_eq!(first["args"][0]["value"], "3000");
    let within = json!({"file":FILE,"eventId":100,"afterIndex":0,"copyFromIndex":0});
    s.value("insert_emevd_instruction", within);
    assert_eq!(get(100)["instructions"][1]["args"][0]["param"], "X0_4");
    undo();
    let selected = s.value("select_emevd_event", json!({"file":FILE,"eventId":200,"instructionIndex":0}));
    assert!(selected["selected"].as_str().unwrap().contains("200"));
    s.value("delete_emevd_event", json!({"file":FILE,"eventId":200}));
    assert!(s.tool("get_emevd_event", json!({"file":FILE,"eventId":200})).1);
    undo();
    assert_eq!(get(200)["instructions"][0], first);
    assert_eq!(compare()["added"], json!([200]));
}

#[test]
fn script_catalog_and_block_guards_match_the_editor() {
    let world = setup();
    let s = world.session();
    let resource = s.request("resources/read", json!({"uri":"smithbox://emevd/instructions"}));
    let reference = resource["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(reference.contains("2003[02] Set Event Flag(Event Flag ID: s32 (EventFlag), Flag State: u8 enum On/Off)"));
    let add = json!({"file":FILE,"eventId":100,"afterIndex":-1,"instruction":"1000[101]","args":{"Label":"3"}});
    let inserted = s.value("insert_emevd_instruction", add);
    assert!(inserted["warnings"].to_string().contains("GotoNoLabel"));
    assert!(s.value("run_checks", json!({"editor":"emevd","file":FILE})).to_string().contains("GotoNoLabel"));
    s.value("undo", json!({"editor":"emevd"}));
    let remove =
        |index: i32| s.tool("delete_emevd_instruction", json!({"file":FILE,"eventId":100,"instructionIndex":index}));
    let refused = remove(2);
    assert!(refused.1 && refused.0.contains("GotoNoLabel"), "{refused:?}");
    let removed = remove(1);
    assert!(!removed.1, "{removed:?}");
    let reply: Value = serde_json::from_str(&removed.0).unwrap();
    assert_eq!(reply["instructionsRemoved"], 2);
}
