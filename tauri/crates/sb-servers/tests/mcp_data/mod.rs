//! Loopback MCP protocol calls against a real, synthetic Sekiro project.
mod graphics;
mod media;
use super::support::{fixture, World};
use sb_servers::mcp_host::data;
use serde_json::{json, Value};

#[test]
fn every_data_tool_has_the_linked_schema_and_argument_order() {
    let world = World::with(data::register);
    let session = world.session();
    let actual = session.request("tools/list", Value::Null);
    let expected: Value = fixture("tools");
    let ours = actual["result"]["tools"].as_array().unwrap();
    let theirs = expected["tools"].as_array().unwrap();
    for tool in ours {
        let other = theirs.iter().find(|t| t["name"] == tool["name"]).unwrap();
        assert_eq!(tool, other, "{}", tool["name"]);
        let properties =
            |t: &Value| t["inputSchema"]["properties"].as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!(properties(tool), properties(other));
    }
    let groups: Vec<Value> = fixture("groups");
    for group in groups.iter().filter(|g| {
        matches!(
            g["Key"].as_str(),
            Some("params" | "text" | "gparams" | "materials" | "faces" | "projectiles" | "sounds" | "textures")
        )
    }) {
        for name in group["Tools"].as_array().unwrap() {
            if name == "render_gparam" {
                continue;
            } // Shared editor viewport tools.
            assert!(ours.iter().any(|t| t["name"] == *name), "missing {name}");
        }
    }
}

#[test]
fn linked_editor_calls() {
    let world = World::with(|r| {
        ed_projectile::register(r);
        data::register(r);
    });
    world.open();
    let session = world.session();
    let steps: Vec<Value> = fixture("../mcp_data/calls");
    let mut mismatches = vec![];
    for (index, step) in steps.into_iter().enumerate() {
        if !step["Settings"].is_null() {
            world.set(step["Settings"].clone());
        }
        let Some(tool) = step["Call"].as_str() else { continue };
        let (text, error) = session.tool(tool, step["Arguments"].clone());
        let csharp = &step["Answer"]["result"];
        let mut expected =
            if csharp["isError"] == true { csharp["content"][0]["text"].clone() } else { step["Value"].clone() };
        let actual = if error { Value::from(text) } else { serde_json::from_str(&text).unwrap() };
        // The linked harness loads PARAMDEFs alone and has no translation bank.
        // The running editor also provides enum metadata and localized action names.
        match tool {
            "describe_param" if expected["param"] == "BULLET_PARAM_ST" => {
                assert!(expected["fields"][2].get("enum").is_none());
                expected["fields"][2]["enum"] = "BULLET_SFX_DELETE_TYPE".into();
            }
            "run_mass_edit"
                if expected["result"]
                    == "PARAM_MassEdit_Result_Success_Cells_Affected\n  PARAM_MassEdit_Result_Param_Stats" =>
            {
                expected["result"] = "1 cells affected.\n  Bullet: 1 field(s) in 1 row(s)".into();
            }
            "undo" if expected["undone"] == "(unnamed action)" => {
                expected["undone"] = "Delete entry x2".into();
            }
            _ => {}
        }
        if actual != expected {
            mismatches.push(format!("Step {index} {tool}\n C# {expected}\n Rust {actual}"));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn param_resource_help_and_validation_use_the_live_editor() {
    let world = World::with(data::register);
    world.open();
    let session = world.session();
    let read = |uri: &str| {
        let reply = session.request("resources/read", json!({"uri":uri}));
        reply["result"]["contents"][0]["text"].as_str().unwrap().to_string()
    };
    let help = read("smithbox://reference/mass-edit");
    assert_eq!(session.tool("get_mass_edit_help", json!({})), (help.clone(), false));
    assert!(help.contains("proprange") && help.contains("ARGUMENTS"));
    let fields: Value = serde_json::from_str(&read("smithbox://params/Bullet")).unwrap();
    assert_eq!(fields, session.value("describe_param", json!({"param":"Bullet","includeEnumValues":true})));
    let get = || session.value("get_row", json!({"param":"Bullet","id":100,"occurrence":1,"fields":["life","dist"]}));
    let start = get();
    let put =
        |values: Value| session.tool("set_fields", json!({"param":"Bullet","id":100,"occurrence":1,"values":values}));
    world.set(json!({"Mcp_Allow_Edits":false}));
    assert!(put(json!({"life":"10"})).1);
    world.set(json!({"Mcp_Allow_Edits":true}));
    assert!(put(json!({"life":"10","dist":"bad"})).1);
    assert!(session.tool("delete_rows", json!({"param":"Bullet","ids":[100,123456]})).1);
    assert_eq!(get(), start);
    assert!(!put(json!({"life":"10","dist":"20"})).1);
    assert_ne!(get(), start);
    session.value("undo", json!({"editor":"params"}));
    assert_eq!(get(), start);
}

#[test]
fn a_collision_anywhere_blocks_the_whole_group() {
    let world = World::with(data::register);
    world.open();
    let session = world.session();
    let path = "/msg/engus/item.msgbnd.dcx";
    let see = |fmg: &str| session.value("get_text", json!({"file":path,"fmg":fmg,"ids":[100,999]}))["entries"].clone();
    let before = see("10");
    session.value("set_text", json!({"file":path,"fmg":"20","id":999,"text":"In use"}));
    let args = json!({"file":path,"fmg":"10","id":100,"newId":999});
    assert!(session.tool("duplicate_text", args.clone()).1);
    assert!(session.tool("change_text_id", args.clone()).1);
    assert_eq!(see("10"), before);
    session.value("undo", json!({"editor":"text"}));
    session.value("duplicate_text", args);
    for fmg in ["10", "20"] {
        let entries = see(fmg);
        assert_eq!(entries[0]["text"], entries[1]["text"]);
    }
    session.value("undo", json!({"editor":"text"}));
    assert_eq!(see("10"), before);
    assert_eq!(see("20")[1]["found"], false);
}
