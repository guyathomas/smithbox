//! The property pane and table edit the same selected objects.
use super::*;

impl Entries {
    fn rows(&self, objects: &[u32]) -> Vec<Value> {
        let target = json!({"source":"map/entity", "view":0, "objects":objects});
        self.world.call("props/rows", json!({"target":target, "open":[]})).unwrap()["rows"].as_array().unwrap().clone()
    }

    fn field(&self, objects: &[u32], path: &str) -> Value {
        self.rows(objects).into_iter().find(|row| row["path"] == path).unwrap_or_else(|| panic!("No {path}"))
    }

    fn set(&self, objects: &[u32], path: &str, text: &str) -> sb_contract::Result<Value> {
        let target = json!({"source":"map/entity", "view":0, "objects":objects});
        let history = json!({"editor":"map", "view":0});
        let edit = json!({"kind":"Set", "path":path, "text":[text]});
        self.world.call("props/edit", json!({"target":target, "history":history, "edit":edit}))
    }
}

#[test]
fn names_links_and_search_use_the_open_params_and_the_current_settings() {
    let data = Entries::new();
    let [first, ..] = data.ids();
    data.select(&[first]);
    let info = || data.world.call("map/properties/info", json!({"view":0})).unwrap();
    assert_eq!(info()["mapName"], MAP);
    assert_eq!(info()["first"]["typeName"], "Enemy");
    assert_eq!(info()["first"]["name"], "c1000_9000");
    // PropInfo_ParamJumps requires a reference to another object. Models are outside that list.
    let related = || data.world.call("map/properties/related", json!({"view":0, "object":first})).unwrap();
    assert_eq!(related()["jump"], Value::Null);
    data.set(&[first], "CollisionPartName", "h000100").unwrap();
    assert_eq!(related()["jump"]["param"], "ChrModelParam");
    assert_eq!(related()["jump"]["row"], 1000);
    let field = |path| data.field(&[first], path);
    let npc = field("NPCParamID");
    assert_eq!(npc["label"], "NPC Param ID");
    let links = npc["decorations"].as_array().unwrap();
    assert!(links.iter().any(|d| d["text"] == "Guard" && d["command"] == "param/select/-1/NpcParam/10"), "{links:?}");
    let model = field("ModelName");
    assert!(model["decorations"].as_array().unwrap().iter().any(|d| d["command"] == "model/load/c1000/Character"));
    let pos = field("Position");
    assert!(pos["decorations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["name"] == "map/field" && d["data"]["transform"] == true));
    let search = |text| {
        data.world.call("map/properties/search", json!({"view":0, "text":text, "exact":false})).unwrap();
        data.rows(&[first]).into_iter().map(|row| row["path"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(search("npc param"), ["NPCParamID"]);
    let values = search("val:10");
    for expected in ["ModelName", "EntityID", "NPCParamID"] {
        assert!(values.contains(&json!(expected)), "{values:?}");
    }
    assert_eq!(info()["search"], "val:10");
    let count = search("").len();
    data.world.host.shared.update::<Settings, _>(|settings| {
        settings.map_editor.MapEditor_Properties_Display_Unknown_Properties ^= true;
        settings.map_editor.MapEditor_Properties_Enable_Commmunity_Names = false;
    });
    assert_ne!(search("").len(), count);
    assert_eq!(field("NPCParamID")["label"], "NPCParamID");
    assert_eq!(search("npc param"), ["NPCParamID"]);
}

#[test]
fn property_and_table_edits_share_history_and_keep_the_original_targets() {
    let data = Entries::new();
    let [first, second, third] = data.ids();
    let selected = [first, third];
    data.select(&selected);
    let targets = data.enemies(json!({}))["selected"].clone();
    let npcs = || {
        let table = data.enemies(json!({}));
        [0, 1, 2].map(|i| table["rows"][i]["cells"][2]["value"].as_str().unwrap().to_owned())
    };
    assert_eq!(data.field(&selected, "NPCParamID")["cells"][0]["mixed"], true);
    data.set(&[second], "NPCParamID", "11").unwrap();
    assert_eq!(npcs(), ["10", "11", "100"]);
    // Focus moves before the table's input commits.
    data.select(&[second]);
    let change = |text| {
        let args = json!({"view":0, "map":data.map, "objects":targets, "path":"NPCParamID", "text":text});
        data.world.call("map/data/set", args)
    };
    change("12").unwrap();
    assert_eq!(npcs(), ["12", "11", "12"]);
    assert_eq!(data.field(&selected, "NPCParamID")["cells"][0]["mixed"], false);
    data.world.call("edit/undo", json!({"editor":"map","view":0})).unwrap();
    assert!(change("many").is_err());
    assert_eq!(npcs(), ["10", "11", "100"]);
    data.set(&selected, "NPCParamID", "10").unwrap();
    assert_eq!(npcs(), ["10", "11", "10"]);
}

#[test]
fn an_asset_flag_round_trips_as_a_checkbox_and_rejects_invalid_input() {
    let data = Entries::new();
    let asset = id(&data.table("Part", "Asset", json!({})), 0);
    data.world.host.shared.update::<Settings, _>(|settings| {
        settings.map_editor.MapEditor_Properties_Display_Unknown_Properties = true;
    });
    let path = data
        .rows(&[asset])
        .into_iter()
        .find_map(|row| {
            let path = row["path"].as_str()?;
            path.ends_with("UnkT50").then(|| path.to_owned())
        })
        .unwrap();
    let flag = || data.field(&[asset], &path);
    assert_eq!(flag()["widget"]["kind"], "Bool");
    data.set(&[asset], &path, "True").unwrap();
    assert_eq!(flag()["cells"][0]["text"], json!(["True"]));
    assert!(data.set(&[asset], &path, "2").is_err());
    assert_eq!(flag()["cells"][0]["text"], json!(["True"]));
    data.world.call("edit/undo", json!({"editor":"map","view":0})).unwrap();
    assert_eq!(flag()["widget"]["kind"], "Bool");
    assert_eq!(flag()["cells"][0]["text"], json!(["False"]));
}
