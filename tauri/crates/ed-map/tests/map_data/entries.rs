//! C# MsbEntryView and MapEditorDecorations on the same objects.
use super::*;

#[path = "props.rs"]
mod props;

const MAP: &str = "m10_00_00_00";

struct Entries {
    world: World,
    map: Value,
}

impl Entries {
    fn new() -> Self {
        let mut map = MapFile::new(ProjectType::ER).unwrap();
        let enemy = |id: u32, npc: i32| {
            vec![("ModelName", "c1000".into()), ("EntityID", id.into()), ("NPCParamID", npc.into())]
        };
        add(map.parts_mut(), "Enemy", "c1000_9000", enemy(1000, 10));
        add(map.parts_mut(), "Enemy", "c1000_9001", enemy(1005, 9));
        add(map.parts_mut(), "Enemy", "c1000_9002", enemy(1000, 100));
        add(map.parts_mut(), "Asset", "AEG001_000_9000", vec![("ModelName", "AEG001_000".into())]);
        add(map.parts_mut(), "Collision", "h000100", vec![("ModelName", "h000100".into())]);
        add(map.events_mut(), "Treasure", "treasure", vec![("TreasurePartName", "c1000_9001".into())]);
        add(map.regions_mut(), "Other", "place", vec![]);
        add(map.param_mut("Routes").unwrap(), "MufflingPortalLink", "a route", vec![]);
        map.rebuild_models(MAP);
        let world = World::new(ProjectType::ER, &[msb(MAP, &map)], &[("NpcParam", vec![row(10, "Guard", &[])])]);
        assert!(world.call("map/data/info", json!({"view":0})).unwrap().is_null());
        let map = open(&world, MAP)["map"].clone();
        Self { world, map }
    }

    fn info(&self) -> Value {
        self.world.call("map/data/info", json!({"view":0})).unwrap()
    }

    fn table(&self, kind: &str, name: &str, patch: Value) -> Value {
        let mut args = json!({
            "view":0, "map":self.map, "class":{"kind":kind, "name":name},
            "text":"", "exact":false, "issues":false, "changed":false,
            "sort":"", "descending":false, "start":0, "count":50, "follow":null,
        });
        args.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
        self.world.call("map/data/table", args).unwrap()
    }

    fn enemies(&self, patch: Value) -> Value {
        self.table("Part", "Enemy", patch)
    }

    fn select(&self, objects: &[u32]) {
        self.world.call("map/select", json!({"view":0, "mode":"Replace", "objects":objects})).unwrap();
    }

    fn ids(&self) -> [u32; 3] {
        let table = self.enemies(json!({}));
        [0, 1, 2].map(|index| id(&table, index))
    }
}

fn id(table: &Value, index: usize) -> u32 {
    u32::try_from(table["rows"][index]["object"].as_u64().unwrap()).unwrap()
}

#[test]
fn the_panel_follows_only_one_selected_object() {
    let data = Entries::new();
    let [_, second, third] = data.ids();
    data.select(&[second]);
    let info = data.info();
    assert_eq!(info["selected"], json!([second]));
    assert_eq!(info["follow"], json!({"kind":"Part", "name":"Enemy"}));
    assert_eq!(data.enemies(json!({"count":1, "follow":second}))["start"], 1);
    data.select(&[second, third]);
    assert_eq!(data.enemies(json!({}))["selected"], json!([second, third]));
    assert_eq!(data.info()["follow"], Value::Null);
    let region = id(&data.table("Region", "Other", json!({})), 0);
    data.select(&[second, region]);
    assert_eq!(data.info()["follow"], Value::Null);
    data.select(&[region]);
    assert_eq!(data.info()["follow"], json!({"kind":"Region", "name":"Other"}));
}

#[test]
fn tables_show_numbers_references_and_issues_for_both_sides_of_a_duplicate() {
    let data = Entries::new();
    let info = data.info();
    let group = |kind| info["groups"].as_array().unwrap().iter().find(|g| g["kind"] == kind).unwrap();
    let counts = ["Part", "Region", "Event", "Models", "Routes"].map(|kind| group(kind)["count"].as_u64().unwrap());
    assert_eq!(counts, [5, 1, 1, 3, 1]);
    let part = group("Part")["types"].as_array().unwrap().iter().find(|t| t["name"] == "Enemy").unwrap();
    assert_eq!(part, &json!({"name":"Enemy","count":3,"create":true}));
    let table = data.enemies(json!({}));
    assert_eq!(table["columns"], json!(["ModelName", "EntityID", "NPCParamID", "ThinkParamID"]));
    let rows = &table["rows"];
    assert_eq!([0, 1, 2].map(|i| rows[i]["usedBy"].as_u64().unwrap()), [0, 1, 0]);
    for (i, other) in [(0, "c1000_9002"), (2, "c1000_9000")] {
        assert!(
            rows[i]["issues"].as_array().unwrap().iter().any(|s| s.as_str().unwrap().contains(other)),
            "{}",
            rows[i]
        );
    }
    let sorted = |sort, descending| {
        let table = data.enemies(json!({"sort":sort, "descending":descending}));
        [0, 1, 2].map(|i| table["rows"][i]["index"].as_u64().unwrap())
    };
    assert_eq!(sorted("NPCParamID", false), [1, 0, 2]);
    assert_eq!(sorted("NPCParamID", true), [2, 0, 1]);
    assert_eq!(sorted("#used", true)[0], 1);
    assert_eq!(data.enemies(json!({"text":"9001"}))["total"], 1);
    assert_eq!(data.enemies(json!({"issues":true}))["total"], 3);
    let models = data.table("Models", "Enemy", json!({}));
    assert_eq!(models["rows"][0]["name"], "c1000");
    assert_eq!(models["rows"][0]["usedBy"], 3);
    let overview = data.world.call("map/data/overview", json!({"view":0, "map":data.map})).unwrap();
    assert_eq!(overview["uniqueIds"], 2);
    assert_eq!(overview["minimum"], "1000");
    assert_eq!(overview["maximum"], "1005");
    assert_eq!(overview["gaps"], json!([["1001", "1004"]]));
    assert_eq!(overview["mostUsed"][0]["name"], "c1000");
    assert_eq!(overview["mostUsed"][0]["count"], 3);
    assert!(overview["warnings"].as_u64().unwrap() >= 2);
}

#[test]
fn a_stale_custom_column_is_blank_and_cannot_be_edited() {
    let data = Entries::new();
    data.world.host.shared.update::<Settings, _>(|settings| {
        let columns = &mut settings.map_editor.MapDataEditor_EntryView_Columns;
        columns.insert("SoulsFormats.MSBE+Part+Enemy".into(), vec!["Position".into(), "nothing".into()]);
    });
    let table = data.enemies(json!({}));
    assert_eq!(table["custom"], true);
    assert!(table["available"].as_array().unwrap().contains(&json!("NPCParamID")));
    for row in table["rows"].as_array().unwrap() {
        assert_eq!(row["cells"][0]["value"], "0, 0, 0");
        assert_eq!(row["cells"][1], json!({"value":"", "editable":false}));
    }
    let args = json!({"view":0, "map":data.map, "objects":data.ids(), "path":"nothing", "text":"100"});
    assert!(data.world.call("map/data/set", args).is_err());
    assert_eq!(data.enemies(json!({})), table);
}
