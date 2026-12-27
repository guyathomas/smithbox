//! The properties of map objects. The C# decides what a row shows while it draws it, so there is nothing to compare with:
//! the cases are its rules (`MapEditorDecorations`, `PropInfo_*`).

mod common;

use common::*;
use ed_map::props::OBJECTS;
use sb_contract::*;
use sb_fields::Value as Field;
use sb_maps::read::MapFile;
use sb_settings::Settings;
use serde_json::{json, Value};

const MAP: &str = "m10_00_00_00";
const OTHER: &str = "m11_00_00_00";

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-map/props", ed_map::props::register);
}

fn text(value: &str) -> Field {
    Field::String(value.to_owned())
}

impl World {
    fn opened(self, maps: &[&str]) -> Self {
        for map in maps {
            self.call("map/load", json!({ "view": 0, "map": map, "select": false, "atOnce": false })).unwrap();
            for task in self.host.shared.tasks().list() {
                let _ = self.host.shared.tasks().wait(task.id);
            }
        }
        self
    }

    fn object(&self, map: &str, name: &str) -> u32 {
        let find = |project: &Project| {
            let map = project.parts.get::<ed_map::session::MapSession>()?.find(map).unwrap();
            let named = |object: &u32| map.name_of(*object) == name;
            use ed_map::session::EntityKind::*;
            let found = [Part, Region, Event].into_iter().flat_map(|kind| map.of_kind(kind)).map(|(id, _)| id);
            Ok(found.into_iter().find(named).unwrap())
        };
        self.host.read_project(self.id, find).unwrap()
    }

    fn select(&self, objects: &[u32]) {
        self.call("map/select", json!({ "view": 0, "objects": objects, "mode": "Replace" })).unwrap();
    }

    fn rows(&self, objects: &[u32]) -> Vec<Value> {
        let target = json!({ "source": OBJECTS, "objects": objects, "view": 0 });
        let answer = self.call("props/rows", json!({ "target": target, "open": [] })).unwrap();
        answer["rows"].as_array().unwrap().clone()
    }

    fn row(&self, object: u32, path: &str) -> Value {
        self.rows(&[object]).into_iter().find(|row| row["path"] == path).unwrap()
    }

    fn set(&self, objects: &[u32], path: &str, value: &str) -> Result<Value> {
        let target = json!({ "source": OBJECTS, "objects": objects });
        let history = json!({ "editor": "map", "view": 0 });
        let edit = json!({ "kind": "Set", "path": path, "text": [value] });
        self.call("props/edit", json!({ "target": target, "history": history, "edit": edit }))
    }

    fn info(&self) -> Value {
        self.call("map/properties/info", json!({ "view": 0 })).unwrap()
    }

    fn connections(&self, object: u32) -> Value {
        self.call("map/properties/connections", json!({ "object": object })).unwrap()
    }
}

/// What is beside a value: labels, links and warnings, without what only a menu needs.
fn beside(row: &Value) -> Vec<String> {
    let text = |decoration: &Value| {
        let text = |key: &str| decoration[key].as_str().unwrap_or("-").to_owned();
        Some(match text("kind").as_str() {
            "Custom" | "Menu" | "Pick" => return None,
            "Reference" => format!("{} > {}", text("text"), text("command")),
            kind => format!("{kind}: {}", text("text")),
        })
    };
    row["decorations"].as_array().unwrap().iter().filter_map(text).collect()
}

fn custom(row: &Value, name: &str) -> Value {
    let found = row["decorations"].as_array().unwrap().iter().find(|decoration| decoration["name"] == name);
    found.map(|decoration| decoration["data"].clone()).unwrap_or_default()
}

fn map() -> MapFile {
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    let asset = "AEG099_610_9000";
    let model = |name: &str| ("ModelName", text(name));
    add(map.events_mut(), "Treasure", "treasure", vec![("TreasurePartName", text(asset))]);
    let mask = ("UnkModelMaskAndAnimID", Field::I32(101_001));
    add(map.parts_mut(), "Asset", asset, vec![model("AEG099_610"), mask, ("AssetSfxParamRelativeID", Field::I16(2))]);
    add(
        map.parts_mut(),
        "Asset",
        "AEG001_000_9000",
        vec![("AssetSfxParamRelativeID", Field::I16(3)), model("AEG001_000")],
    );
    add(map.parts_mut(), "Enemy", "c1000_9000", vec![("NPCParamID", Field::I32(10)), model("c1000")]);
    add(map.parts_mut(), "Enemy", "c1000_9001", vec![("NPCParamID", Field::I32(11)), model("c1000")]);
    add(map.parts_mut(), "Collision", "h000100", vec![model("h000100")]);
    let to_other = ("MapID", Field::Bytes(vec![11, 0, 0, 0]));
    let of_collision = ("CollisionName", text("h000100"));
    add(map.parts_mut(), "ConnectCollision", "h000100_0001", vec![model("h000100"), to_other, of_collision]);
    add(map.regions_mut(), "Other", "place", vec![]);
    map.rebuild_models(MAP);
    map
}

fn world() -> World {
    let mut other = MapFile::new(ProjectType::ER).unwrap();
    add(other.parts_mut(), "Enemy", "c1000_9000", vec![("ModelName", text("c1000"))]);
    other.rebuild_models(OTHER);
    let files = [msb(MAP, &map()), msb(OTHER, &other)];
    let effects = vec![row(99_610_002, "", &[("sfxId_0", 5), ("dmypolyId_0", 7), ("sfxId_1", 6), ("dmypolyId_1", -1)])];
    let params = [("NpcParam", vec![row(10, "Guard", &[])]), ("AssetModelSfxParam", effects)];
    World::new(ProjectType::ER, &files, &params).opened(&[MAP])
}

#[test]
fn fields_are_shown_with_what_they_stand_for() {
    let world = world();
    let enemy = world.object(MAP, "c1000_9000");
    let npc = world.row(enemy, "NPCParamID");
    assert_eq!(npc["label"], "NPC Param ID");
    assert_eq!(beside(&npc), ["Label: <NpcParam>", "Guard > param/select/-1/NpcParam/10"]);
    let model = world.row(enemy, "ModelName");
    assert_eq!(beside(&model), ["Go to Model > model/load/c1000/Character"]);
    // The name is above the fields
    let paths: Vec<_> = world.rows(&[enemy]).iter().map(|row| row["path"].as_str().unwrap().to_owned()).collect();
    assert!(!paths.contains(&"Name".to_owned()), "{paths:?}");
    let position = custom(&world.row(enemy, "Position"), "map/field");
    assert_eq!(position["saved"], "Position");
    assert_eq!(position["field"], "Position");
    assert_eq!(position["value"].as_str().unwrap().split(',').count(), 3);

    let treasure = world.row(world.object(MAP, "treasure"), "TreasurePartName");
    let link = format!("AEG099_610_9000 > map/select/{MAP}/AEG099_610_9000/Part");
    let found = beside(&treasure);
    assert_eq!(found[0], "Label: <Part>");
    assert!(
        found[1].starts_with("AEG099_610_9000") && found[1].ends_with(link.split_once(" > ").unwrap().1),
        "{found:?}"
    );
    world.set(&[world.object(MAP, "treasure")], "TreasurePartName", "nobody").unwrap();
    let lost = world.row(world.object(MAP, "treasure"), "TreasurePartName");
    assert_eq!(beside(&lost)[1], "Warning: No object by that name");
}

#[test]
fn assets_have_effects_and_masks() {
    let world = world();
    let asset = world.object(MAP, "AEG099_610_9000");
    let effects = beside(&world.row(asset, "AssetSfxParamRelativeID"));
    assert_eq!(effects[0], "Go to AssetModelSfxParam 99610002 > param/select/-1/AssetModelSfxParam/99610002");
    assert!(effects[1].contains("f000000005") && effects[1].matches("f000000005").count() == 1, "{effects:?}");
    assert!(effects[2].contains("f000000006"), "{effects:?}");
    let other = world.object(MAP, "AEG001_000_9000");
    let none = beside(&world.row(other, "AssetSfxParamRelativeID"));
    assert_eq!(none, ["Warning: AssetModelSfxParam 1000003: no such row"]);

    let sections = custom(&world.row(asset, "UnkModelMaskAndAnimID"), "map/asset-mask");
    let current: Vec<_> = (0..3).map(|at| sections[at]["current"].as_str().unwrap()).collect();
    assert_eq!(current, ["101001"; 3]);
    assert_eq!((&sections[0]["options"][1]["value"], &sections[0]["none"]), (&json!("201001"), &json!("1001")));
    assert_eq!((&sections[1]["none"], &sections[2]["none"]), (&json!("100001"), &json!("-1")));
    assert_eq!(custom(&world.row(other, "UnkModelMaskAndAnimID"), "map/asset-mask"), Value::Null);
}

#[test]
fn values_are_edited_together() {
    let world = world();
    let enemies = [world.object(MAP, "c1000_9000"), world.object(MAP, "c1000_9001")];
    let both = world.rows(&enemies);
    let npc = both.iter().find(|row| row["path"] == "NPCParamID").unwrap();
    assert_eq!(npc["cells"][0]["mixed"], true);
    world.set(&enemies, "NPCParamID", "10").unwrap();
    assert_eq!(world.row(enemies[1], "NPCParamID")["cells"][0]["text"], json!(["10"]));

    // Numbers that are shown as checkboxes
    let asset = world.object(MAP, "AEG099_610_9000");
    let path = "UnkT50";
    let paths: Vec<_> = world.rows(&[asset]).iter().map(|row| row["path"].clone()).collect();
    let path = paths.iter().filter_map(Value::as_str).find(|known| known.ends_with(path)).unwrap().to_owned();
    assert_eq!(world.row(asset, &path)["widget"]["kind"], "Bool");
    world.set(&[asset], &path, "True").unwrap();
    assert_eq!(world.row(asset, &path)["cells"][0]["text"], json!(["True"]));

    // The shape of a region is replaced by another
    let region = world.object(MAP, "place");
    let types = custom(&world.row(region, "Shape"), "map/type");
    assert!(types.as_array().unwrap().contains(&json!("Sphere")), "{types}");
    world.set(&[region], "Shape", "Sphere").unwrap();
    world.set(&[region], "Shape.Radius", "3").unwrap();
    assert_eq!(world.row(region, "Shape.Radius")["cells"][0]["text"], json!(["3"]));
    assert!(world.set(&[region], "Shape", "Nothing").is_err());
}

#[test]
fn a_search_and_settings_say_which_fields_are_shown() {
    let world = world();
    let enemy = world.object(MAP, "c1000_9000");
    let search = |text: &str| {
        world.call("map/properties/search", json!({ "view": 0, "text": text, "exact": false })).unwrap();
        world.rows(&[enemy]).iter().map(|row| row["path"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(search("npc param"), ["NPCParamID"]);
    // Values are found by their parts, so the model c1000 too
    assert_eq!(search("val:10"), ["ModelName", "NPCParamID"]);
    assert_eq!(world.info()["search"], "val:10");
    let count = search("").len();
    world.host.shared.update::<Settings, _>(|settings| {
        settings.map_editor.MapEditor_Properties_Display_Unknown_Properties ^= true;
        settings.map_editor.MapEditor_Properties_Enable_Commmunity_Names = false;
    });
    assert_ne!(search("").len(), count);
    assert_eq!(world.row(enemy, "NPCParamID")["label"], "NPCParamID");
}

#[test]
fn the_top_tells_about_the_objects() {
    let world = world();
    assert_eq!(world.info()["objects"], json!([]));
    let asset = world.object(MAP, "AEG099_610_9000");
    world.select(&[asset]);
    let info = world.info();
    assert_eq!((&info["typeName"], &info["map"], &info["canCompare"]), (&json!("Asset"), &json!(MAP), &json!(true)));
    let naming = &info["naming"];
    assert_eq!(
        (&naming["name"], &naming["references"], &naming["referrers"]),
        (&json!("AEG099_610_9000"), &json!(1), &json!(1))
    );
    assert_eq!((&naming["community"], &naming["hasModels"]), (&json!(""), &json!(true)));
    let named = naming["named"][0].as_str().unwrap();
    assert!(named.starts_with("Treasure treasure › TreasurePartName → Asset AEG099_610_9000"), "{named}");

    world.call("map/object/set-community-name", json!({ "object": asset, "name": "Body" })).unwrap();
    assert_eq!(world.info()["naming"]["community"], "Body");
    let mut files = Vec::new();
    let mut folders = vec![world.folder.join("project")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path)
            } else {
                files.push(path)
            }
        }
    }
    let saved = files.iter().find(|path| path.to_string_lossy().contains("Map Object Names")).unwrap();
    assert!(std::fs::read_to_string(saved).unwrap().contains("Body"));

    // Of two types there is nothing to edit together
    world.select(&[asset, world.object(MAP, "c1000_9000")]);
    let info = world.info();
    assert_eq!((&info["typeName"], info["objects"].as_array().unwrap().len()), (&Value::Null, 2));
}

#[test]
fn collisions_tell_where_they_lead() {
    let world = world();
    let connect = world.object(MAP, "h000100_0001");
    let collision = world.object(MAP, "h000100");
    let found = &world.connections(connect)["connect"];
    assert_eq!((&found["target"]["name"], &found["target"]["state"]), (&json!(OTHER), &json!("Closed")));
    assert_eq!(
        (&found["collision"], &found["collisionObject"], &found["fits"]),
        (&json!("h000100"), &json!(collision), &json!(true))
    );
    assert_eq!(found["back"], Value::Null);
    let of = &world.connections(collision)["collision"]["connects"];
    assert_eq!(of, &json!([{ "object": connect, "name": "h000100_0001", "target": OTHER, "fits": true }]));
    let world = world.opened(&[OTHER]);
    let found = &world.connections(connect)["connect"];
    assert_eq!((&found["target"]["state"], &found["back"]), (&json!("Open"), &json!([])));
    let suggested = world.call("map/connect/suggestions", json!({ "object": collision })).unwrap();
    assert_eq!(suggested[0]["name"], OTHER);
    let params = &world.connections(world.object(MAP, "c1000_9000"))["params"];
    assert_eq!(params[0]["command"], "param/select/-1/ChrModelParam/1000");
}
