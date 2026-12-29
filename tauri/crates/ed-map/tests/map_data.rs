//! Routes and layers belong to the MSB. Their rows must never target objects with the same numeric index.
mod common;

#[path = "map_data/entries.rs"]
mod entries;

use common::{add, msb, row, World};
use sb_contract::ProjectType;
use sb_io::SoulsFile;
use sb_mapfiles::{mpw::Panel, Mpw};
use sb_maps::read::MapFile;
use sb_msb::Msb;
use sb_settings::Settings;
use serde_json::{json, Value};

fn open(world: &World, name: &str) -> Value {
    world.call("map/load-all", json!({"view":0, "maps":[name], "preferred":null})).unwrap();
    let tasks = world.host.shared.tasks();
    while let Some(task) = tasks.list().into_iter().find(|task| task.command == "map/load-file") {
        tasks.wait(task.id).unwrap();
    }
    world.call("map/data/info", json!({"view":0})).unwrap()
}

#[test]
fn routes_are_read_only_while_companion_objects_share_the_map_history() {
    const MAP: &str = "m60_40_40_00";
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    let routes = map.param_mut("Routes").unwrap();
    add(routes, "MufflingPortalLink", "gate", vec![("PortalA", 11_i32.into())]);
    add(routes, "MufflingPortalLink", "bridge", vec![("PortalA", 2_i32.into())]);
    let wall = Mpw { panels: vec![Panel::default()], ..Default::default() };
    let path = format!("map/m60/{MAP}/{MAP}.mpw");
    let files = [msb(MAP, &map), (path, wall.to_bytes().unwrap())];
    let world = World::new(ProjectType::ER, &files, &[]);
    let info = open(&world, MAP);
    let group = |kind: &str| info["groups"].as_array().unwrap().iter().find(|g| g["kind"] == kind).unwrap();
    assert_eq!(group("Routes")["count"], 2);
    assert_eq!(group("MultiPlayerWall")["count"], 1);
    let table = |kind: &str, name: &str, sort: &str| {
        world
            .call(
                "map/data/table",
                json!({
                    "view":0, "map":info["map"], "class":{"kind":kind, "name":name},
                    "text":"", "exact":false, "changed":false, "issues":false,
                    "sort":sort, "descending":false, "start":0, "count":50, "follow":null,
                }),
            )
            .unwrap()
    };
    world.host.shared.update::<Settings, _>(|settings| {
        settings
            .map_editor
            .MapDataEditor_EntryView_Columns
            .insert("SoulsFormats.MSBE+Route+MufflingPortalLink".into(), vec!["PortalA".into()]);
    });
    let routes = table("Routes", "MufflingPortalLink", "PortalA");
    assert_eq!(routes["rows"][0]["name"], "bridge");
    assert_eq!(routes["rows"][0]["index"], 1);
    assert_eq!(routes["rows"][0]["object"], Value::Null);
    assert_eq!(routes["rows"][0]["cells"][0], json!({"value":"2","editable":false}));
    assert_eq!(routes["selected"], json!([]));

    let wall = || table("MultiPlayerWall", "Panel", "")["rows"][0].clone();
    let before = wall();
    assert_eq!(before["cells"][0]["editable"], true);
    let args = json!({
        "view":0, "map":info["map"], "objects":[before["object"]], "path":"Position", "text":"10, 2, 3",
    });
    world.call("map/data/set", args).unwrap();
    assert_eq!(wall()["cells"][0]["value"], "10, 2, 3");
    world.call("edit/undo", json!({"editor":"map", "view":0})).unwrap();
    assert_eq!(wall(), before);
}

#[test]
fn nightreign_overview_distinguishes_empty_variations_and_missing_random_rows() {
    const BASE: &str = "m32_10_00_00";
    let mut map = MapFile::new(ProjectType::NR).unwrap();
    for (i, (variation, random)) in [(-1_i32, 0_i32), (0, 7), (2, 8), (2, 9)].into_iter().enumerate() {
        let fields = vec![
            ("ModelName", "AEG001_000".into()),
            ("EntityData.Variation", variation.into()),
            ("EntityData.RandomAppearParamID", random.into()),
        ];
        add(map.parts_mut(), "Asset", &format!("AEG001_000_900{i}"), fields);
    }
    map.rebuild_models(BASE);
    let lot = |id, variation| row(id, "", &[("smallBaseMapId", 3210), ("variationId", variation)]);
    let params = [
        ("LotResultSmallBaseAndSpot", vec![lot(1, 0), lot(2, 0), lot(3, 1)]),
        ("RandomAppearParam", vec![row(7, "", &[("slot0", 1), ("slot99", 1)]), row(8, "", &[])]),
    ];
    let world = World::new(ProjectType::NR, &[msb(BASE, &map)], &params);
    let info = open(&world, BASE);
    let summary = world.call("map/data/overview", json!({"view":0,"map":info["map"]})).unwrap();
    assert_eq!(summary["placed"], 4);
    assert_eq!(summary["always"], 1);
    assert_eq!(
        summary["variations"],
        json!([
            {"variation":0, "parts":1, "lots":2},
            {"variation":1, "parts":0, "lots":1},
            {"variation":2, "parts":2, "lots":0},
        ])
    );
    assert_eq!(
        summary["randomRows"],
        json!([
            {"row":7, "parts":1, "slots":2},
            {"row":8, "parts":1, "slots":0},
            {"row":9, "parts":1, "slots":null},
        ])
    );
}
