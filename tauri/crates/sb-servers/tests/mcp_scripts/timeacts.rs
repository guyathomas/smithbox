use super::super::support::wait_until;
use super::*;
use ed_tae::tae_data::TimeActBanks;
use sb_containers::{BinderFile, Bnd4};
use sb_io::SoulsFile;
use sb_scripts::tae::{Animation, Event, Tae, TaeFormat};
use std::fs;

const NAME: &str = "c0000";
fn setup() -> World {
    let world = World::with(|r| {
        ed_tae::register(r);
        scripts::register(r);
    });
    let mut tae = Tae::new(TaeFormat::SDT);
    let mut animation = Animation::new(20, Default::default(), "a000_000020.hkx".to_owned());
    animation.events.push(Event::new(0., 1., 0, 9, vec![0; 16]));
    tae.animations.push(animation);
    let name = Some(r"N:\FDP\data\INTERROOT_win64\chr\c0000\tae\a000.tae".to_owned());
    let entry = BinderFile { id: 3_000_000, name, bytes: tae.to_bytes().unwrap(), ..BinderFile::default() };
    let bnd = Bnd4 { version: "17B12F43".into(), files: vec![entry], ..Default::default() };
    fs::write(world.folder.0.join("game/chr/c0000.anibnd.dcx"), bnd.to_bytes().unwrap()).unwrap();
    world.set(json!({"Mcp_Allow_Edits":true,"Mcp_Allow_Saving":true}));
    world.open();
    wait_until("time act sources are scanned", || {
        world.host.read_project(world.project(), |p| Ok(!p.parts.get::<TimeActBanks>()?.is_scanning())).unwrap()
    });
    world
}

#[test]
fn time_act_template_changes_are_grouped_and_reversible() {
    let world = setup();
    let s = world.session();
    let source = s.value("list_time_act_sources", json!({"filter":NAME,"list":"character"}));
    assert_eq!(source["total"], 1);
    let items = s.value("list_time_act_animations", json!({"source":NAME,"eventType":0}));
    let name = items["animations"][0]["name"].as_str().unwrap();
    let get = || s.value("get_time_act_animation", json!({"source":NAME,"animation":name}));
    let start = get();
    assert_eq!(start["events"][0]["typeName"], "ChrActionFlag");
    let mut edit =
        json!({"source":NAME,"animation":name,"eventIndex":0,"start":0.25,"params":{"arga":"0.5","ArgC":"300"}});
    assert!(s.tool("set_time_act_event", edit.clone()).1);
    assert_eq!(get(), start);
    edit["params"]["ArgC"] = "77".into();
    assert_eq!(s.value("set_time_act_event", edit)["changed"], 3);
    let modified = get();
    assert_eq!(modified["events"][0]["start"], 0.25);
    assert_eq!(modified["events"][0]["params"]["ArgC"]["value"], "77");
    let diff = s.value("compare_vanilla", json!({"editor":"timeacts","file":NAME,"item":name}));
    assert_eq!(diff["status"], "modified");
    s.value("revert_to_vanilla", json!({"editor":"timeacts","file":NAME,"item":name}));
    assert_eq!(get()["events"], start["events"]);
    s.value("undo", json!({"editor":"timeacts"}));
    assert_eq!(get()["events"], modified["events"]);
    s.value("undo", json!({"editor":"timeacts"}));
    assert_eq!(get()["events"], start["events"]);
    let events = s.request("resources/read", json!({"uri":"smithbox://timeacts/events"}));
    assert!(events["result"]["contents"][0]["text"].as_str().unwrap().contains("0 ChrActionFlag\n  FlagType (s32)"));
}

#[test]
fn time_act_event_indices_checked_before_batch_deletion() {
    let world = setup();
    let s = world.session();
    let ids = json!({"source":NAME,"animation":"20"});
    let before = s.value("get_time_act_animation", ids.clone());
    s.value("select_time_act_animation", ids.clone());
    let added =
        s.value("add_time_act_event", json!({"source":NAME,"animation":"20","type":"ChrActionFlag","start":1.5}));
    assert_eq!(added["type"], 0);
    let after = s.value("get_time_act_animation", ids.clone());
    assert_eq!(after["events"].as_array().unwrap().len(), 2);
    let mut delete = json!({"source":NAME,"animation":"20","eventIndices":[0,1,4]});
    assert!(s.tool("delete_time_act_events", delete.clone()).1);
    assert_eq!(s.value("get_time_act_animation", ids.clone()), after);
    delete["eventIndices"] = json!([1, 0, 1]);
    let removed = s.value("delete_time_act_events", delete);
    assert_eq!(removed["left"], 0);
    assert_eq!(removed["deleted"].as_array().unwrap().len(), 2);
    s.value("undo", json!({"editor":"timeacts"}));
    assert_eq!(s.value("get_time_act_animation", ids.clone())["events"], after["events"]);
    s.value("revert_to_vanilla", json!({"editor":"timeacts","file":NAME,"timeAct":before["timeAct"]}));
    assert_eq!(s.value("get_time_act_animation", ids)["events"], before["events"]);
}
