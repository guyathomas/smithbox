//! The panel Map Data. The C# works out the table while it draws it, so only its categories and columns are compared
//! with it. The other cases are its rules.

mod common;

use common::*;
use sb_contract::*;
use sb_fields::Value as Field;
use sb_maps::read::MapFile;
use sb_msb::MsbParam;
use sb_settings::Settings;
use serde_json::{json, Value};

/// A small base of Nightreign.
const BASE: &str = "m32_10_00_00";
const MAP: &str = "m10_00_00_00";

const GAMES: [ProjectType; 11] = {
    use ProjectType::*;
    [DES, DS1, DS1R, DS2, DS2S, BB, DS3, SDT, ER, NR, AC6]
};

fn text(value: &str) -> Field {
    Field::String(value.to_owned())
}

/// The table of a type, with the numbers and cells of its rows.
struct Table<'a> {
    world: &'a World,
    list: Value,
    rows: Vec<Value>,
}

fn of(category: &str, name: Option<&str>, change: Value) -> Value {
    let mut args = json!({
        "view": 0, "category": category, "name": name, "text": "", "exact": false, "sort": "index",
        "descending": false, "onlyIssues": false, "onlyChanged": false,
    });
    args.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
    args
}

impl World {
    fn opened(self, map: &str) -> Self {
        self.call("map/load-all", json!({ "view": 0, "maps": [map], "preferred": null })).unwrap();
        let find = || self.host.shared.tasks().list().into_iter().find(|task| task.command == "map/load-file");
        while let Some(task) = find() {
            let _ = self.host.shared.tasks().wait(task.id);
        }
        self
    }

    fn table(&self, category: &str, name: Option<&str>, change: Value) -> Table<'_> {
        let args = json!({ "source": "map/data/entries", "args": of(category, name, change) });
        let list = self.call("list/open", args).unwrap()["list"].clone();
        let window = self.call("list/window", json!({ "list": list, "first": 0, "count": 1000 })).unwrap();
        Table { world: self, list, rows: window["rows"].as_array().unwrap().clone() }
    }

    fn enemies(&self, change: Value) -> Table<'_> {
        self.table("Part", Some("Enemy"), change)
    }

    fn categories(&self, category: Option<&str>, text: &str) -> Value {
        let args = json!({
            "view": 0, "category": category, "text": text, "exact": false, "typeText": "", "typeExact": false,
        });
        self.call("map/data/categories", args).unwrap()
    }

    fn info(&self, category: &str, name: Option<&str>) -> Value {
        self.call("map/data/info", json!({ "view": 0, "category": category, "name": name })).unwrap()
    }

    fn set(&self, object: &Value, path: &str, text: &str) -> Value {
        let of = json!({
            "view": 0, "category": "Part", "name": "Enemy", "object": object, "path": path, "text": text,
        });
        self.call("map/data/set", of).unwrap()
    }
}

impl Table<'_> {
    fn cells(&self, cell: usize) -> Vec<&str> {
        self.rows.iter().map(|row| row["cells"][cell].as_str().unwrap()).collect()
    }

    fn names(&self) -> Vec<&str> {
        self.cells(1)
    }

    fn id(&self, name: &str) -> &Value {
        &self.rows.iter().find(|row| row["cells"][1] == name).unwrap()["id"]
    }

    fn select(&self, name: &str, mode: &str) {
        let args = json!({ "list": self.list, "rows": { "kind": "One", "id": self.id(name) }, "mode": mode });
        self.world.call("list/select", args).unwrap();
    }
}

/// Of a list of names with their numbers.
fn counts(list: &Value) -> Vec<(&str, u64)> {
    let list = list.as_array().unwrap().iter();
    list.map(|one| (one["name"].as_str().unwrap(), one["count"].as_u64().unwrap())).collect()
}

fn world() -> World {
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    let enemy = |id: u32, npc: i32| {
        vec![("ModelName", text("c1000")), ("EntityID", Field::U32(id)), ("NPCParamID", Field::I32(npc))]
    };
    add(map.parts_mut(), "Enemy", "c1000_9000", enemy(1000, 10));
    add(map.parts_mut(), "Enemy", "c1000_9001", enemy(1005, 9));
    add(map.parts_mut(), "Enemy", "c1000_9002", enemy(1000, 100));
    add(map.parts_mut(), "Asset", "AEG001_000_9000", vec![("ModelName", text("AEG001_000"))]);
    add(map.events_mut(), "Treasure", "treasure", vec![("TreasurePartName", text("c1000_9001"))]);
    add(map.regions_mut(), "Other", "place", vec![]);
    map.rebuild_models(MAP);
    if let MapFile::ER(msb) = &mut map {
        let routes: &mut dyn MsbParam = &mut msb.routes;
        add(routes, "MufflingPortalLink", "a route", vec![]);
    }
    World::new(ProjectType::ER, &[msb(MAP, &map)], &[("NpcParam", vec![row(10, "Guard", &[])])]).opened(MAP)
}

/// Made with `MsbCategories` and `MsbEntryColumns`.
#[test]
fn categories_and_columns_are_those_of_c_sharp() {
    let fixture = include_str!("fixtures/map-data/categories.tsv");
    assert_eq!(include_str!("../src/page/data/categories.tsv"), fixture, "copy the fixture to the source");

    // Every type is one that the maps of the game have
    let columns = include_str!("fixtures/map-data/columns.tsv");
    let columns: std::collections::HashMap<_, _> = columns.lines().filter_map(|line| line.split_once('\t')).collect();
    for line in fixture.lines() {
        let [game, category, _, type_name] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let game = *GAMES.iter().find(|known| format!("{known:?}") == game).unwrap();
        let map = MapFile::new(game).unwrap();
        let list = match category {
            "Part" => map.parts(),
            "Region" => map.regions(),
            "Event" => map.events(),
            "Model" => map.models(),
            "Route" => map.param("Routes").unwrap(),
            _ => continue,
        };
        let types = (0..list.kinds().len()).filter_map(|kind| list.describe_kind(kind));
        let ty = types.into_iter().find(|ty| *ty.name == *type_name).unwrap_or_else(|| panic!("{game:?} {type_name}"));
        let entry = sb_fields::ObjectValue::new(ty);
        let own = ed_map::page::default_columns(&entry);
        assert_eq!(own.join(" "), columns[type_name], "{type_name}");
    }
}

#[test]
fn categories_have_their_numbers() {
    let world = world();
    let all = world.categories(None, "");
    assert_eq!(all["types"], Value::Null);
    let categories = counts(&all["categories"]);
    let first = [("Model", 2), ("Event", 1), ("Region", 1), ("Part", 4), ("Route", 1), ("Layer", 0), ("Light", 0)];
    assert_eq!(categories[..7], first);
    assert_eq!(counts(&world.categories(None, "rout")["categories"]), [("Route", 1)]);

    let part = world.categories(Some("Part"), "");
    let types = counts(&part["types"]);
    assert!(types.contains(&("Enemy", 3)) && types.contains(&("Asset", 1)) && types.contains(&("Player", 0)));
    // The C# program forgets these
    assert!(counts(&world.categories(Some("Region"), "")["types"]).contains(&("Other", 1)));
    // It has only one type
    assert_eq!(world.categories(Some("Light"), "")["types"], Value::Null);

    world.host.shared.update::<Settings, _>(|settings| {
        settings.map_editor.MapDataEditor_CategoryView_Display_Empty_Base_Categories = false;
        settings.map_editor.MapDataEditor_CategoryView_Display_Empty_Sub_Categories = false;
    });
    let part = world.categories(Some("Part"), "");
    assert_eq!(counts(&part["categories"]).len(), 5);
    assert_eq!(counts(&part["types"]).len(), 2);
}

#[test]
fn entries_are_a_table() {
    let world = world();
    let info = world.info("Part", Some("Enemy"));
    let columns: Vec<_> = info["columns"].as_array().unwrap().iter().map(|column| &column["path"]).collect();
    assert_eq!(columns, ["ModelName", "EntityID", "NPCParamID", "ThinkParamID"]);
    assert_eq!(info["create"], json!({ "kind": "Part", "class": "Enemy" }));

    let enemies = world.enemies(json!({}));
    assert_eq!(enemies.names(), ["c1000_9000", "c1000_9001", "c1000_9002"]);
    // The first with a double ID is marked like the other
    assert!(enemies.rows[0]["cells"][5].as_str().unwrap().contains("c1000_9002"), "{:?}", enemies.rows[0]);
    assert!(enemies.rows[2]["cells"][5].as_str().unwrap().contains("c1000_9000"));
    assert_eq!(enemies.cells(6), ["0", "1", "0"]);
    assert_eq!(enemies.cells(7), ["", "treasure", ""]);
    assert_eq!(enemies.cells(8), ["1000", "1005", "1000"]);
    assert_eq!(enemies.cells(11), ["10", "9", "100"]);

    // Numbers are compared as numbers
    let sorted = |sort: &str, descending: bool| {
        let table = world.enemies(json!({ "sort": sort, "descending": descending }));
        table.cells(0).iter().map(|index| index.parse::<usize>().unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(sorted("NPCParamID", false), [1, 0, 2]);
    assert_eq!(sorted("NPCParamID", true), [2, 0, 1]);
    assert_eq!(sorted("uses", true)[0], 1);
    assert_eq!(world.enemies(json!({ "text": "9001" })).names(), ["c1000_9001"]);
    // The param has no rows 9 and 100, and the others share an ID
    assert_eq!(world.enemies(json!({ "onlyIssues": true })).rows.len(), 3);

    let models = world.table("Model", Some("Enemy"), json!({}));
    assert_eq!((models.names(), models.cells(6)), (vec!["c1000"], vec!["3"]));
    let routes = world.table("Route", Some("MufflingPortalLink"), json!({}));
    assert_eq!((routes.names(), routes.cells(6)), (vec!["a route"], vec![""]));
    routes.select("a route", "Replace");
    assert_eq!(world.info("Route", Some("MufflingPortalLink"))["isObjects"], false);
    assert_eq!(world.call("map/data/place", json!(0)).unwrap(), Value::Null);
}

#[test]
fn a_cell_sets_the_field_of_all_selected_entries() {
    let world = world();
    let enemies = world.enemies(json!({}));
    let [first, second, third] = ["c1000_9000", "c1000_9001", "c1000_9002"].map(|name| enemies.id(name));
    assert_eq!(world.call("map/data/value", json!({ "object": first, "path": "Position" })).unwrap(), "0, 0, 0");
    let npcs = || world.enemies(json!({})).cells(11).iter().map(|text| text.to_string()).collect::<Vec<_>>();

    assert_eq!(world.set(second, "NPCParamID", "10"), Value::Null);
    assert_eq!(npcs(), ["10", "10", "100"]);
    enemies.select("c1000_9000", "Replace");
    enemies.select("c1000_9002", "Toggle");
    // This one isn't among the selected
    world.set(second, "NPCParamID", "11");
    assert_eq!(npcs(), ["10", "11", "100"]);
    world.set(third, "NPCParamID", "12");
    assert_eq!(npcs(), ["12", "11", "12"]);
    world.call("edit/undo", json!({ "editor": "map", "view": 0 })).unwrap();
    assert_eq!(npcs(), ["10", "11", "100"]);

    let refused = world.set(third, "NPCParamID", "many");
    assert!(refused.as_str().unwrap().contains("NPCParamID"), "{refused}");
    assert_eq!(npcs(), ["10", "11", "100"]);
}

#[test]
fn the_panel_follows_one_selected_object() {
    let world = world();
    let enemies = world.enemies(json!({}));
    enemies.select("c1000_9001", "Replace");
    let place = world.call("map/data/place", json!(0)).unwrap();
    let choice = json!({ "category": "Part", "name": "Enemy" });
    let map = &world.categories(None, "")["map"];
    assert_eq!(place, json!({ "map": map, "object": enemies.id("c1000_9001"), "choice": choice }));
    enemies.select("c1000_9002", "Toggle");
    assert_eq!(world.call("map/data/place", json!(0)).unwrap(), Value::Null);
}

#[test]
fn columns_are_the_users() {
    let world = world();
    world.host.shared.update::<Settings, _>(|settings| {
        let columns = &mut settings.map_editor.MapDataEditor_EntryView_Columns;
        columns.insert("SoulsFormats.MSBE+Part+Enemy".to_owned(), vec!["Position".to_owned(), "nothing".to_owned()]);
    });
    let enemies = world.enemies(json!({}));
    assert_eq!((enemies.cells(9), enemies.cells(10)), (vec!["0, 0, 0"; 3], vec![""; 3]));
    assert_eq!(world.info("Part", Some("Enemy"))["isCustom"], true);
    let of = json!({ "view": 0, "category": "Part", "name": "Enemy", "text": "NPCParamID", "exact": false });
    let fields = world.call("map/data/fields", of).unwrap();
    let field = fields.as_array().unwrap().iter().find(|field| field["path"] == "NPCParamID").unwrap();
    assert_eq!((&field["value"], &field["name"]), (&json!("10"), &json!("NPC Param ID")));
}

#[test]
fn a_map_has_an_overview() {
    let world = world();
    let overview = world.call("map/data/overview", json!(0)).unwrap();
    let number = |key: &str| overview[key].as_u64();
    assert_eq!(["parts", "regions", "events", "models"].map(number), [Some(4), Some(1), Some(1), Some(2)]);
    assert_eq!(["ids", "firstId", "lastId"].map(number), [Some(2), Some(1000), Some(1005)]);
    assert_eq!(overview["gaps"], json!([{ "from": 1001, "to": 1004 }]));
    assert_eq!(overview["mostUsed"][0]["text"], "c1000 (3)");
    assert_eq!((&overview["added"], &overview["placement"]), (&Value::Null, &Value::Null));
    assert!(number("warnings").unwrap() >= 2);
}

#[test]
fn sessions_of_nightreign_are_in_the_overview() {
    let mut map = MapFile::new(ProjectType::NR).unwrap();
    let asset = |variation: i32, random: i32| {
        let model = ("ModelName", text("AEG001_000"));
        vec![
            model,
            ("EntityData.Variation", Field::I32(variation)),
            ("EntityData.RandomAppearParamID", Field::I32(random)),
        ]
    };
    add(map.parts_mut(), "Asset", "AEG001_000_9000", asset(-1, 0));
    add(map.parts_mut(), "Asset", "AEG001_000_9001", asset(0, 7));
    add(map.parts_mut(), "Asset", "AEG001_000_9002", asset(2, 0));
    map.rebuild_models(BASE);
    let lot = |id: i32, variation: i64| row(id, "", &[("smallBaseMapId", 3210), ("variationId", variation)]);
    let params = [("LotResultSmallBaseAndSpot", vec![lot(1, 0), lot(2, 0), lot(3, 1)])];
    let world = World::new(ProjectType::NR, &[msb(BASE, &map)], &params).opened(BASE);
    let placement = world.call("map/data/overview", json!(0)).unwrap()["placement"].clone();
    assert_eq!((&placement["parts"], &placement["always"]), (&json!(3), &json!(1)));
    let variation =
        |variation: i32, parts: u32, lots: u32| json!({ "variation": variation, "parts": parts, "lots": lots });
    assert_eq!(placement["variations"], json!([variation(0, 1, 2), variation(1, 0, 1), variation(2, 1, 0)]));
    assert_eq!(placement["random"], json!([{ "row": 7, "parts": 1, "slots": null }]));
}

#[test]
fn a_view_without_a_map_has_no_data() {
    let world = World::new(ProjectType::ER, &[], &[("NpcParam", vec![row(10, "Guard", &[])])]);
    assert_eq!(world.categories(None, ""), Value::Null);
    assert!(world.enemies(json!({})).rows.is_empty());
    assert_eq!(world.call("map/data/overview", json!(0)).unwrap(), Value::Null);
}
