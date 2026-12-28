use super::*;
use sb_containers::{binder::FileFlags, BinderFile, Bnd4, DcxType};
use sb_contract::ProjectType;
use std::fs;

fn world() -> World {
    let world = World::game(ProjectType::ER, |r| {
        ed_fx::register(r);
        scripts::register(r);
    });
    let bytes = include_bytes!("../../../sb-fx/tests/fixtures/fxr3/view_ER.fxr");
    let name = r"N:\GR\data\INTERROOT_win64\sfx\effect\f000000300.fxr";
    let binder = Bnd4 {
        files: vec![BinderFile::new(FileFlags::FLAG1, 300, Some(name.to_owned()), bytes.to_vec())],
        version: "07D7R6".to_owned(),
        ..Default::default()
    };
    let folder = world.folder.0.join("game/sfx");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("sfxbnd_commoneffects.ffxbnd.dcx"),
        sb_containers::write_file(&binder, DcxType::None).unwrap(),
    )
    .unwrap();
    world.set(json!({"Mcp_Allow_Edits":false}));
    world.open();
    world
}

#[test]
fn effect_tree_action_edit_scan_and_undo_use_the_active_view() {
    let w = world();
    let s = w.session();
    let list = s.value("list_effects", json!({"filter":"300"}));
    assert_eq!(list["total"], 1);
    assert_eq!(list["format"], "Fxr3");
    let id = json!({"id":300});
    assert_eq!(s.value("select_effect", id.clone())["selected"], 300);
    let effect = s.value("get_effect", id.clone());
    assert_eq!(effect["nodes"][0]["node"], "r");
    let action = |key: &str| s.value("get_effect_action", json!({"id":300,"action":key,"includeUnknown":true}));
    let nodes = effect["nodes"].as_array().unwrap();
    let mut found = None;
    'nodes: for node in nodes {
        let configs = node["configs"].as_array().into_iter().flatten();
        for item in std::iter::once(node).chain(configs) {
            for a in item["actions"].as_array().into_iter().flatten() {
                let key = a["action"].as_str().unwrap();
                let original = action(key);
                for v in original["values"].as_array().unwrap() {
                    if !matches!(v["kind"].as_str(), Some("Int")) {
                        continue;
                    }
                    let Some(value) = v["value"].as_str() else { continue };
                    if value.contains(',') {
                        continue;
                    }
                    let to = if matches!(value, "true" | "1") { "0" } else { "1" };
                    found = Some((key, v["name"].as_str().unwrap().to_owned(), to, original.clone()));
                    break 'nodes;
                }
            }
        }
    }
    let (key, name, to, original) = found.expect("the C# view fixture has numeric fields");
    let edit = json!({"id":300,"action":key,"values":{(name.clone()):to}});
    assert!(s.tool("set_effect_values", edit.clone()).1);
    w.set(json!({"Mcp_Allow_Edits":true}));
    for invalid in ["1e12", "-2147483649", "3.5"] {
        assert!(s.tool("set_effect_values", json!({"id":300,"action":key,"values":{(name.clone()):invalid}})).1);
    }
    let mut invalid = edit.clone();
    invalid["values"]["missing"] = "bad".into();
    assert!(s.tool("set_effect_values", invalid).1);
    assert_eq!(action(key), original);
    let made = s.value("set_effect_values", edit.clone());
    assert_eq!(made["changed"], 1);
    assert_eq!(made["changes"][0]["value"], name);
    assert_eq!(s.value("set_effect_values", edit)["changed"], false);
    assert_ne!(action(key), original);
    assert_eq!(s.value("get_effect", id.clone())["modified"], true);
    let uses = s.value("find_effect_uses", id.clone());
    assert_eq!(uses["exists"], true);
    assert!(uses["starts"].is_array());
    assert!(uses["note"].is_string());
    s.value("undo", json!({"editor":"fx"}));
    assert_eq!(action(key), original);
    // FxEntry.Edits uses EditState (AnyEdit). An undo restores all
    // values but the FX Editor keeps the binder unsaved until save.
    let mut restored = effect;
    restored["modified"] = true.into();
    assert_eq!(s.value("get_effect", id), restored);
}
