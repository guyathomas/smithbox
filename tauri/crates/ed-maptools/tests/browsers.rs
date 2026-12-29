//! Selected maps, vanilla entries and live overrides of an on-disk scan.
mod support;

use sb_contract::ProjectType;
use sb_fields::ObjectValue;
use sb_maps::read::MapFile;
use sb_msb::MsbParam;
use serde_json::{json, Value};
use std::fs;
use support::{World, MAP, OTHER};

fn insert(list: &mut dyn MsbParam, kind: &str, name: &str, fields: &[(&str, sb_fields::Value)]) {
    let k = list.kinds().iter().position(|k| k.name == kind).unwrap();
    let mut entry = ObjectValue::new(list.describe_kind(k).unwrap());
    sb_fields::set(&mut entry, "Name", name.to_owned().into()).unwrap();
    for (key, val) in fields {
        sb_fields::set(&mut entry, key, val.clone()).unwrap();
    }
    list.insert(list.len(), &entry).unwrap();
}

fn example(name: &str, vanilla: bool) -> Vec<u8> {
    let mut file = MapFile::new(ProjectType::ER).unwrap();
    insert(file.parts_mut(), "Collision", "ground", &[("ModelName", "h000100".into())]);
    insert(
        file.parts_mut(),
        "ConnectCollision",
        "bridge",
        &[
            ("ModelName", "h000100".into()),
            ("CollisionName", "ground".into()),
            ("UnkT0A", 30u8.into()),
            ("UnkT0B", true.into()),
        ],
    );
    if let MapFile::ER(msb) = &mut file {
        for part in &mut msb.parts.entries {
            if let sb_msb::er::parts::PartData::ConnectCollision(connect) = &mut part.data {
                connect.map_id = if name == MAP { [60, 44, 50, 0] } else { [10, 0, 0, 0] };
            }
        }
    }
    let id = if vanilla { 10_000_002u32 } else { 10_000_001u32 };
    insert(file.regions_mut(), "Other", "gate", &[("EntityID", id.into())]);
    insert(file.regions_mut(), "Other", if vanilla { "garden" } else { "store" }, &[]);
    file.rebuild_models(name);
    file.to_bytes().unwrap()
}

fn world() -> World {
    World::with_project(ProjectType::ER, |project| {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/browsers/maps");
        for (root, name) in [("project", MAP), ("project", OTHER), ("game", MAP)] {
            let bytes = example(name, root == "game");
            let path = format!("{root}/map/mapstudio/{name}.msb.dcx");
            if std::env::var_os("UPDATE_FIXTURES").is_some() {
                fs::create_dir_all(fixture.join(&path).parent().unwrap()).unwrap();
                fs::write(fixture.join(&path), &bytes).unwrap();
            }
            assert!(fs::read(fixture.join(&path)).unwrap() == bytes);
            let real = project.parent().unwrap().join(&path);
            fs::create_dir_all(real.parent().unwrap()).unwrap();
            fs::write(real, bytes).unwrap();
        }
        fs::write(project.join("map/mapstudio/m11_00_00_00.msb.dcx"), b"broken").unwrap();
    })
}

#[test]
fn identifiers_are_sparse_and_vanilla_restore_rejects_an_old_snapshot() {
    let w = world();
    let current = || w.call("map/browser/current", json!(0));
    let compare = || w.call("map/browser/compare", current());
    assert_eq!(current(), Value::Null);
    w.open(&[MAP]);
    w.call("map/pick", json!({"view":0,"map":MAP}));
    let ids = w.call("map/browser/identifiers", json!(0));
    assert_eq!(ids["base"], 10_000_000);
    assert_eq!(ids["count"], 9999);
    assert_eq!(ids["assigned"].as_array().unwrap().len(), 1);
    assert_eq!(ids["assigned"][0]["name"], "gate");
    let result = compare();
    assert_eq!(result["available"], true, "{result}");
    assert_eq!(result["modified"][0]["name"], "gate");
    assert_eq!(result["added"][0]["name"], "store");
    assert_eq!(result["removed"][0]["name"], "garden");
    let args = json!({"source":result["source"],"place":result["removed"][0]["place"]});
    w.call("map/browser/restore", args.clone());
    assert!(w.try_call("map/browser/restore", args).is_err());
    assert_eq!(compare()["removed"], json!([]));
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(compare()["removed"], result["removed"]);
}

#[test]
fn scan_skips_broken_files_and_open_maps_supersede_the_cache() {
    let w = world();
    let page = || w.call("map/browser/connections", json!(0));
    assert_eq!(page(), Value::Null);
    w.open(&[MAP]);
    let pick = || w.call("map/pick", json!({"view":0,"map":MAP}));
    pick();
    let before = page();
    assert_eq!(before["outgoing"][0]["map"], OTHER, "{before}");
    assert_eq!(before["outgoing"][0]["back"], Value::Null);
    assert_eq!(before["targets"], 1);
    assert_eq!(before["areas"], 1);
    w.call("map/browser/scan", Value::Null);
    let scanned = page();
    assert_eq!(scanned["summary"]["failed"], json!(["m11_00_00_00"]));
    assert_eq!(scanned["outgoing"][0]["back"], 1);
    assert_eq!(scanned["incoming"][0]["map"], OTHER);
    assert_eq!(scanned["incoming"][0]["links"][0]["object"], Value::Null);
    w.open(&[OTHER]);
    pick();
    let live = page();
    let link = &live["incoming"][0]["links"][0];
    assert!(link["object"].is_number(), "{live}");
    assert_eq!(link["collision"], "ground");
    assert_eq!(link["state"], 30);
    assert_eq!(link["inverted"], true);
    assert_eq!(live["incoming"].as_array().unwrap().len(), 1);
    let source = live["outgoing"][0]["links"][0]["object"].clone();
    let dest = link["object"].clone();
    assert!(w.try_call("map/browser/focus", json!({"view":0,"objects":[source,dest]})).is_err());
    w.call("map/browser/focus", json!({"view":0,"objects":[dest]}));
    assert_eq!(page()["map"], OTHER);
}

#[test]
fn model_switches_reserve_names_and_numbers_for_the_whole_selection() {
    use sb_fields::Value as Field;
    let w = World::with_project(ProjectType::ER, |root| {
        fs::create_dir_all(root.join("chr")).unwrap();
        for id in ["c9981", "c9982"] {
            fs::write(root.join(format!("chr/{id}.chrbnd.dcx")), b"").unwrap();
        }
    });
    w.open(&[MAP]);
    w.call("map/pick", json!({"view":0,"map":MAP}));
    w.call("map/select", json!({"view":0,"objects":[],"mode":"Replace"}));
    let page = || w.call("map/browser/models", json!(0));
    let request = |model: &str| json!({"stamp":page()["stamp"],"category":"Character","id":model,"source":null});
    assert_eq!(page()["create"], true);
    let create = |model: &str| w.call("map/browser/choose", request(model))["created"].as_u64().unwrap() as u32;
    let first = create("c9981");
    let second = create("c9981");
    let existing = create("c9982");
    let field = |id: u32, field: &str| {
        w.host
            .read_project(w.id, |p| p.parts.get::<ed_map::session::MapSession>()?.map_of(id)?.value(id, field))
            .unwrap()
    };
    let number = |id: u32| field(id, "InstanceID").as_integer().unwrap();
    assert_eq!(number(existing), 9000);
    let old_request = request("c9982");
    w.call("map/select", json!({"view":0,"objects":[first,second],"mode":"Replace"}));
    assert!(w.try_call("map/browser/choose", old_request).is_err());
    let before = page();
    assert_eq!(before["create"], false);
    assert_eq!(before["matching"], json!([first, second]));
    let change = request("c9982");
    assert_eq!(w.call("map/browser/choose", change.clone())["changed"], 2);
    assert!(w.try_call("map/browser/choose", change).is_err());
    assert_eq!(field(first, "Name"), Field::String("c9982_0000".into()));
    assert_eq!(field(second, "Name"), Field::String("c9982_0001".into()));
    assert_eq!((number(first), number(second)), (9001, 9002));
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(field(first, "ModelName"), Field::String("c9981".into()));
    assert_eq!((number(first), number(second)), (9000, 9001));
    assert_eq!(number(existing), 9000);
    w.host.shared.update::<sb_settings::Settings, _>(|s| {
        s.map_editor.MapEditor_Model_Selector_Update_Name = false;
        s.map_editor.MapEditor_Model_Selector_Update_Instance_ID = false;
    });
    let original = field(first, "Name");
    w.call("map/browser/choose", request("c9982"));
    assert_eq!(field(first, "Name"), original);
    assert_eq!(field(first, "ModelName"), Field::String("c9982".into()));
    assert_eq!(number(first), 9000);
}

#[test]
fn switching_a_referenced_part_follows_its_new_name_and_undo_restores_both() {
    use ed_map::session::MapSession;
    use sb_fields::Value as Field;
    let w = World::with_project(ProjectType::ER, |root| {
        let mut map = MapFile::new(ProjectType::ER).unwrap();
        insert(map.parts_mut(), "Enemy", "owner", &[("ModelName", "c9981".into())]);
        insert(map.events_mut(), "Treasure", "treasure", &[("TreasurePartName", "owner".into())]);
        map.rebuild_models(MAP);
        fs::write(root.join(format!("map/mapstudio/{MAP}.msb.dcx")), map.to_bytes().unwrap()).unwrap();
        fs::create_dir_all(root.join("chr")).unwrap();
        fs::write(root.join("chr/c9982.chrbnd.dcx"), b"").unwrap();
    });
    w.open(&[MAP]);
    let named = |name: &str| {
        w.host
            .read_project(w.id, |p| {
                let map = p.parts.get::<MapSession>()?.find(MAP).unwrap();
                Ok(map.entries().find(|(_, _, e)| e.name() == name).unwrap().0)
            })
            .unwrap()
    };
    let object = named("owner");
    let reference = named("treasure");
    let target = || {
        w.host
            .read_project(w.id, |p| {
                p.parts.get::<MapSession>()?.map_of(reference)?.value(reference, "TreasurePartName")
            })
            .unwrap()
    };
    assert_eq!(target(), Field::String("owner".into()));
    w.call("map/select", json!({"view":0,"objects":[object],"mode":"Replace"}));
    let stamp = w.call("map/browser/models", json!(0))["stamp"].clone();
    w.call("map/browser/choose", json!({"stamp":stamp,"category":"Character","id":"c9982","source":null}));
    assert_eq!(named("c9982_0000"), object);
    assert_eq!(target(), Field::String("c9982_0000".into()));
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(named("owner"), object);
    assert_eq!(target(), Field::String("owner".into()));
    w.call("edit/redo", json!({"editor":"map","view":0}));
    assert_eq!(target(), Field::String("c9982_0000".into()));
}
