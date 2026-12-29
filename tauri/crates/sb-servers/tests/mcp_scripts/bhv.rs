use super::*;
use sb_contract::ProjectType;

fn args(mut value: Value) -> Value {
    value["binder"] = "C0000".into();
    value["file"] = "W001".into();
    value
}

#[test]
fn ac6_record_and_byte_writes_validate_the_whole_request_before_editing() {
    let w = super::havok::world(ProjectType::AC6);
    let s = w.session();
    let files = s.value("list_bhv_files", json!({}));
    assert_eq!(files["binders"].as_array().unwrap().len(), 2);
    assert!(s.tool("list_behavior_files", json!({})).1);
    let file = s.value("get_bhv_file", args(json!({})));
    assert_eq!(file["stateCount"], 5);
    let state = args(json!({"path":"state/1"}));
    let get = || s.value("get_bhv_part", state.clone());
    assert_eq!(s.value("select_bhv", state.clone())["shown"], "state/1");
    let original = get();
    let mut edit = state.clone();
    edit["values"] = json!({"Kind":"7","@0x01:u8":"99"});
    assert!(s.tool("set_bhv_values", edit.clone()).1);
    w.set(json!({"Mcp_Allow_Edits":true}));
    for invalid in [
        json!({"Kind":"11","@999999:u8":"3"}),
        json!({"Kind":"8","@1:s16":"1","@0:s16":"1"}),
        json!({"Kind":"9","kind":"2"}),
        json!({"ID":file["states"][0]["id"].to_string()}),
    ] {
        let mut bad = state.clone();
        bad["values"] = invalid;
        assert!(s.tool("set_bhv_values", bad).1);
        assert_eq!(get(), original);
    }
    assert_eq!(s.value("set_bhv_values", edit)["set"], json!(["Kind", "@0x01:u8"]));
    let result = get();
    assert_eq!(result["values"]["Kind"], 7);
    assert_eq!(&result["bytes"].as_str().unwrap()[2..4], "63");
    let undo = || s.value("undo", json!({"editor":"behaviors"}));
    undo();
    assert_eq!(get()["values"]["Kind"], 7);
    undo();
    assert_eq!(get(), original);
    let checked = s.value("run_checks", json!({"editor":"behaviors","file":"c0000"}));
    assert_eq!(checked["checked"], json!(["c0000"]));
    assert!(checked["issues"].as_array().unwrap().iter().any(|i| i["severity"] == "note" && i["kind"] == "Skipped"));
}

#[test]
fn ac6_structural_edits_keep_transitions_and_delete_remapping_in_sync() {
    let w = super::havok::world(ProjectType::AC6);
    w.set(json!({"Mcp_Allow_Edits":true}));
    let s = w.session();
    let file = || s.value("get_bhv_file", args(json!({})));
    let original = file();
    let add = |value| s.value("add_bhv_entry", args(value))["added"].clone();
    assert_eq!(add(json!({"kind":"state"})), "state/5");
    assert_eq!(add(json!({"kind":"transition","state":5,"target":2})), "state/5/transition/0");
    assert_eq!(add(json!({"kind":"condition","state":5,"transition":0})), "state/5/transition/0/condition/0");
    assert_eq!(file()["states"][5]["transitions"], json!([2]));
    assert!(s.tool("delete_bhv_entry", args(json!({"path":"state/2/bogus"}))).1);
    let result = s.value("delete_bhv_entry", args(json!({"path":"state/2"})));
    assert!(result["effect"]["droppedTransitions"].as_u64().unwrap() > 0);
    assert_eq!(file()["states"][4]["transitions"], json!([]));
    for _ in 0..4 {
        s.value("undo", json!({"editor":"behaviors"}));
    }
    assert_eq!(file(), original);
}
