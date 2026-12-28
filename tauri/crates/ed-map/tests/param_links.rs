//! What the Param Editor shows of the maps. The C# draws and decides in one go, so there is nothing to compare with: the
//! cases are its rules (`ParamMapReferences`, `RandomAppearPanel`, `MapPlacementPanel`, `MapPatternTool`).

mod common;

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use common::*;
use ed_map::param_links::*;
use ed_param::bank::ParamBanks;
use ed_param::edit_core::ParamViews;
use sb_contract::*;
use sb_maps::read::MapFile;
use sb_settings::Settings;
use serde_json::{json, Value};

const DUNGEON: &str = "m10_00_00_00";
const TILE: &str = "m60_11_09_02";
const BASE: &str = "m32_10_00_00";

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-map/param-links", ed_map::param_links::register);
}

// ---- Which map a row is about ----

#[test]
fn rows_name_the_objects_of_maps() {
    use ProjectType::*;
    let fields = HashMap::from([
        ("bonfireEntityId", 30_101_950),
        ("areaNo", 60),
        ("gridXNo", 42),
        ("gridZNo", 6),
        ("returnPointEntityId", 2_402_950),
        ("blockNo", 1),
        ("bossMapAreaNo", 10),
        ("bossMapBlockNo", 0),
        ("bossMapMapNo", 0),
    ]);
    let object = |game, param: &str, row| {
        let found = object_of(game, param, row, |field| fields.get(field).copied())?;
        Some((found.map, found.entity_id))
    };
    let at = |map: &str, id| Some((map.to_owned(), id));
    assert_eq!(object(ER, "BonfireWarpParam", 1), at("m60_42_06_00", 30_100_950));
    assert_eq!(object(DS3, "BonfireWarpParam", 1), at("m30_10_00_00", 30_100_950));
    assert_eq!(object(BB, "BonfireWarpParam", 1), None);
    assert_eq!(object(BB, "ReturnPointParam", 1), at("m60_01_00_00", 2_400_950));
    assert_eq!(object(ER, "GameAreaParam", 10_000_800), at("m10_00_00_00", 10_000_800));
    assert_eq!(object(SDT, "GameAreaParam", 1_110_800), at("m11_10_00_00", 1_110_800));
    assert_eq!(object(DS1R, "GameAreaParam", 1_510_800), at("m15_01_00_00", 1_510_800));
    assert_eq!(object(DS3, "GameAreaParam", 800), None);
    assert_eq!(object(ER, "BuddyStoneParam", 10_010_800), at("m10_01_00_00", 10_010_800));
    assert_eq!(object(ER, "BuddyStoneParam", 1_042_360_800), at("m60_42_36_00", 1_042_360_800));
    assert_eq!(object(ER, "BuddyStoneParam", 204_236_080), None);
}

#[test]
fn item_lots_name_the_map_of_their_treasure() {
    use ProjectType::*;
    let lot = |game, param: &str, row| item_lot(game, param, row).map(|found| (found.map, found.lot));
    let at = |map: &str, lot| Some((map.to_owned(), lot));
    assert_eq!(lot(DS1, "ItemLotParam", 1_010_050), at("m10_01_00_00", 1_010_050));
    assert_eq!(lot(DS3, "ItemLotParam", 3_000_010), at("m30_00_00_00", 3_000_010));
    // New Game Plus
    assert_eq!(lot(DS3, "ItemLotParam", 203_000_010), at("m30_00_00_00", 3_000_010));
    assert_eq!(lot(DS3, "ItemLotParam", 30_000_010), None);
    assert_eq!(lot(SDT, "ItemLotParam", 1_110_000), at("m11_01_00_00", 1_110_000));
    assert_eq!(lot(ER, "ItemLotParam_enemy", 10_000_010), None);
    // C# takes this one for a tile of the world
    assert_eq!(lot(ER, "ItemLotParam_map", 10_000_010), at("m10_00_00_00", 10_000_010));
    assert_eq!(lot(ER, "ItemLotParam_map", 1_042_360_010), at("m60_42_36_00", 1_042_360_010));
    assert_eq!(lot(NR, "ItemLotParam_map", 2_042_360_010), at("m61_42_36_00", 2_042_360_010));
    assert_eq!(lot(AC6, "ItemLotParam", 2_104_603_220u32 as i32), at("m01_04_60_00", 2_104_603_220));
    assert_eq!(lot(ER, "ItemLotParam_map", -1), None);
}

#[test]
fn rows_and_bullets_name_models() {
    let names = [5, 1_234, 99_060, 463_610].map(|row| asset_name(row).unwrap());
    assert_eq!(names, ["AEG000_005", "AEG001_234", "AEG099_060", "AEG463_610"]);
    assert_eq!((asset_name(1_000_000), asset_name(-1)), (None, None));
    assert_eq!(bullet_model(ProjectType::ER, 99_060).as_deref(), Some("aeg099_060"));
    assert_eq!(bullet_model(ProjectType::DS3, 1_500).as_deref(), Some("o001500"));
    assert_eq!(bullet_model(ProjectType::DS3, 0), None);
}

// ---- A project ----

impl World {
    /// Makes a row the active one of the first view.
    fn select(&self, param: &str, id: i32) -> u32 {
        let uid = self.uid(param, id);
        let select = |project: &mut Project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap().id;
            ParamViews::update(project, 0, |view| {
                view.select_param(doc);
                view.select_row(Some(uid));
            })
        };
        self.host.edit_project(self.id, select).unwrap();
        uid
    }

    /// The buttons at a field of a row.
    fn buttons(&self, param: &str, id: i32, path: &str) -> Vec<Value> {
        let target = json!({ "source": "param/row", "objects": [self.uid(param, id)] });
        let answer = self.call("props/rows", json!({ "target": target, "open": [] })).unwrap();
        let rows = answer["rows"].as_array().unwrap();
        let row = rows.iter().find(|row| row["path"] == path).unwrap();
        let is_button = |decoration: &&Value| decoration["name"] == "param/map-link";
        let decorations = row["decorations"].as_array().unwrap();
        decorations.iter().filter(is_button).map(|decoration| decoration["data"].clone()).collect()
    }

    fn commands(&self, param: &str, id: i32, path: &str) -> Vec<Value> {
        self.buttons(param, id, path).into_iter().map(|button| button["command"].clone()).collect()
    }
}

// ---- Buttons ----

/// A map of Elden Ring with a treasure on an asset, and one without a part.
fn with_treasure() -> MapFile {
    with_treasure_on("AEG099_610_9000")
}

fn with_treasure_on(part: &str) -> MapFile {
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    let of_lot = |lot: i32| ("ItemLotID", sb_fields::Value::I32(lot));
    add(map.events_mut(), "Treasure", "empty", vec![of_lot(10_000_020)]);
    let holder = ("TreasurePartName", sb_fields::Value::String(part.to_owned()));
    add(map.events_mut(), "Treasure", "treasure", vec![of_lot(10_000_010), holder]);
    add(map.parts_mut(), "Asset", part, vec![("ModelName", sb_fields::Value::String("AEG099_610".to_owned()))]);
    map.rebuild_models(DUNGEON);
    map
}

#[test]
fn treasure_lookup_follows_the_current_file_until_its_map_is_open() {
    let file = msb(DUNGEON, &with_treasure());
    let params = [("ItemLotParam_map", vec![row(10_000_010, "", &[])])];
    let world = World::new(ProjectType::ER, std::slice::from_ref(&file), &params);
    let path = world.folder.join("project").join(file.0);
    let uid = world.uid("ItemLotParam_map", 10_000_010);
    let find = || world.call("map/treasure/find", json!({ "row": uid })).unwrap();
    let original = json!({ "map": DUNGEON, "part": "AEG099_610_9000" });
    let changed = json!({ "map": DUNGEON, "part": "AEG099_610_9001" });
    assert_eq!(find(), original);
    // World packs .dcx files. Prime the cache with the plain MSB so a rename of
    // the same length does not change the byte count through compression.
    fs::write(&path, file.1).unwrap();
    assert_eq!(find(), original);
    assert_eq!(find(), original);
    // Same path and same file size, written without a Map Editor load or save.
    let bytes = with_treasure_on("AEG099_610_9001").to_bytes().unwrap();
    assert_eq!(bytes.len(), fs::read(&path).unwrap().len());
    fs::write(&path, &bytes).unwrap();
    assert_eq!(find(), changed);
    let empty = MapFile::new(ProjectType::ER).unwrap().to_bytes().unwrap();
    fs::write(&path, &empty).unwrap();
    assert_eq!(find(), Value::Null);
    fs::write(&path, &bytes).unwrap();
    world.call("map/load", json!({ "view": 0, "map": DUNGEON, "select": false, "atOnce": false })).unwrap();
    for task in world.host.shared.tasks().list() {
        let _ = world.host.shared.tasks().wait(task.id);
    }
    fs::write(&path, &empty).unwrap();
    assert_eq!(find(), changed);
}

#[test]
fn fields_have_buttons_that_go_to_maps_and_models() {
    let model = ("asset/aeg/aeg099/aeg099_060.geombnd.dcx".to_owned(), Vec::new());
    let files = [msb(DUNGEON, &with_treasure()), model];
    let world = World::new(
        ProjectType::ER,
        &files,
        &[
            (
                "GameAreaParam",
                vec![row(10_000_800, "Margit", &[("bossMapAreaNo", 10)]), row(1, "", &[("bossMapAreaNo", 99)])],
            ),
            (
                "ItemLotParam_map",
                vec![
                    row(10_000_010, "", &[]),
                    row(10_000_020, "", &[]),
                    row(10_010_010, "", &[]),
                    row(99_000_010, "", &[]),
                ],
            ),
            ("AssetEnvironmentGeometryParam", vec![row(99_060, "", &[]), row(99_061, "", &[])]),
            ("Bullet", vec![row(1, "", &[("assetNo_Hit", 99_060)]), row(2, "", &[])]),
        ],
    );
    let boss = format!("map/idselect/enemy/{DUNGEON}/10000800");
    assert_eq!(world.commands("GameAreaParam", 10_000_800, "ID"), [json!(boss)]);
    // The project doesn't have the map
    assert!(world.commands("GameAreaParam", 1, "ID").is_empty());
    let button = world.buttons("AssetEnvironmentGeometryParam", 99_060, "ID");
    assert_eq!(button[0]["command"], "model/load/AEG099_060/Asset");
    assert_eq!(button[0]["label"], "View Model: AEG099_060");
    assert!(world.buttons("AssetEnvironmentGeometryParam", 99_061, "ID").is_empty());
    assert_eq!(world.commands("Bullet", 1, "assetNo_Hit"), [json!("model/load/aeg099_060/Asset")]);
    assert!(world.commands("Bullet", 2, "assetNo_Hit").is_empty());

    // An item lot has to be searched in its map
    let lot = world.buttons("ItemLotParam_map", 10_000_010, "ID");
    assert_eq!((&lot[0]["command"], &lot[0]["row"]), (&Value::Null, &json!(world.uid("ItemLotParam_map", 10_000_010))));
    assert!(world.buttons("ItemLotParam_map", 99_000_010, "ID").is_empty());
    let find = |id| world.call("map/treasure/find", json!({ "row": world.uid("ItemLotParam_map", id) })).unwrap();
    for is_open in [false, true] {
        if is_open {
            let args = json!({ "view": 0, "map": DUNGEON, "select": false, "atOnce": false });
            world.call("map/load", args).unwrap();
            for task in world.host.shared.tasks().list() {
                let _ = world.host.shared.tasks().wait(task.id);
            }
        }
        assert_eq!(find(10_000_010), json!({ "map": DUNGEON, "part": "AEG099_610_9000" }));
        // A treasure without a part
        assert_eq!(find(10_000_020), Value::Null);
        // The game's list of files has this map, and the project no file
        assert_eq!(find(10_010_010), Value::Null);
    }

    world.host.shared.update::<Settings, _>(|settings| {
        settings.param_editor.ParamEditor_Field_List_Display_Map_Link = false;
        settings.param_editor.ParamEditor_Field_List_Display_Model_Link = false;
    });
    assert!(world.commands("GameAreaParam", 10_000_800, "ID").is_empty());
    assert!(world.commands("Bullet", 1, "assetNo_Hit").is_empty());
}

// ---- Slots ----

fn slots_from(first: usize) -> Vec<(&'static str, i64)> {
    (first..100).map(|slot| (&*Box::leak(format!("slot{slot}").into_boxed_str()), 1)).collect()
}

#[test]
fn slots_are_edited_and_have_another_half() {
    let rows = vec![row(100, "late", &slots_from(30)), row(101, "", &[]), row(103, "", &[])];
    let world = World::new(ProjectType::NR, &[], &[("RandomAppearParam", rows)]);
    let late = world.select("RandomAppearParam", 100);
    let shown = || world.call("map/random-appear", json!({ "view": 0 })).unwrap();
    let count = |shown: &Value| shown["slots"].as_array().unwrap().iter().filter(|slot| **slot == json!(true)).count();
    let first = shown();
    assert_eq!((count(&first), &first["otherHalf"], &first["freeId"]), (70, &Value::Null, &json!(102)));
    assert_eq!((&first["slots"][29], &first["slots"][30]), (&json!(false), &json!(true)));

    let change = |change: Value| world.call("map/random-appear/change", json!({ "row": late, "change": change }));
    let undo = || world.call("edit/undo", json!({ "editor": "param", "view": 0 })).unwrap();
    change(json!({ "One": { "slot": 0, "on": true } })).unwrap();
    assert_eq!(count(&shown()), 71);
    change(json!("Invert")).unwrap();
    assert_eq!((count(&shown()), &shown()["slots"][0]), (29, &json!(false)));
    undo();
    undo();
    assert_eq!(shown()["slots"], first["slots"]);
    change(json!("All")).unwrap();
    // Two others have none
    assert_eq!((count(&shown()), &shown()["otherHalf"]["id"]), (100, &json!(101)));
    undo();
    assert_eq!(change(json!({ "One": { "slot": 100, "on": true } })).unwrap_err().code, ErrorCode::Invalid);

    let taken = |id| world.call("map/random-appear/is-taken", json!({ "row": late, "id": id })).unwrap();
    assert_eq!((taken(101), taken(102)), (json!(true), json!(false)));
    let add = |id| world.call("map/random-appear/add-other-half", json!({ "view": 0, "row": late, "id": id }));
    assert_eq!(add(101).unwrap_err().code, ErrorCode::Refused);
    add(102).unwrap();
    // The new row is selected
    let half = shown();
    assert_eq!(
        (&half["id"], count(&half), &half["otherHalf"]),
        (&json!(102), 30, &json!({ "id": 100, "name": "late" }))
    );
    undo();
    world.select("RandomAppearParam", 100);
    assert_eq!(shown()["otherHalf"], Value::Null);
}

// ---- Nightreign ----

type Files = Vec<(String, Vec<u8>)>;

/// Its maps and params.
fn nightreign_files() -> (Files, Vec<(&'static str, Vec<Row>)>) {
    let mut tile = MapFile::new(ProjectType::NR).unwrap();
    add(tile.regions_mut(), "Other", "attach", Vec::new());
    assert!(sb_maps::read::set_entity_id(tile.regions_mut().entry_mut(0).unwrap(), 7000));
    let base = MapFile::new(ProjectType::NR).unwrap();
    let site = |id, pattern, attach, base, variation| {
        let values =
            [("patternId", pattern), ("attachId", attach), ("smallBaseMapId", base), ("variationId", variation)];
        row(id, "", &values)
    };
    let point = |id, name, entity| {
        let values = [("areaNo", 60), ("gridXNo", 44), ("gridZNo", 36), ("attachPointEntityId", entity)];
        row(id, name, &values)
    };
    (
        vec![msb(TILE, &tile), msb(BASE, &base)],
        vec![
            (
                "LotResultSmallBaseAndSpot",
                vec![site(5, 20, 1, 3210, 2), site(6, 20, 9, 3299, 0), site(9, 21, 2, 3210, 0)],
            ),
            ("SmallBaseAndSpotAttachPoint", vec![point(1, "Lake", 7000), point(2, "", 7001)]),
            ("SmallBaseMapVariationParam", vec![row(3210, "Fort", &[])]),
            ("LotResultPlayAreaParam", vec![row(1, "Night 1", &[("patternId", 20), ("playArea1", 4), ("bossId1", 7)])]),
            (
                "LotResultMapPatternFlag",
                vec![
                    row(1, "", &[("patternId", 20), ("modifier", 2), ("eventFlag", 77), ("targetBoss", -1)]),
                    row(2, "", &[("patternId", 20), ("modifier", 11), ("targetBoss", 3)]),
                    row(4, "Rare", &[("patternId", 7), ("modifier", 10)]),
                ],
            ),
            ("RandomAppearParam", vec![row(100, "Late", &slots_from(30)), row(103, "", &[])]),
        ],
    )
}

fn nightreign() -> World {
    let (maps, params) = nightreign_files();
    World::new(ProjectType::NR, &maps, &params)
}

/// For the browser test, which needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/param_links_project");
    let (maps, params) = nightreign_files();
    let mut files: Files = maps.into_iter().map(|(path, data)| (format!("project/{path}"), data)).collect();
    files.push(("game/regulation.bin".into(), regulation(ProjectType::NR, &params)));
    for (path, data) in files {
        let file = folder.join(&path);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, &data).unwrap();
        }
        assert!(fs::read(&file).unwrap() == data, "{path} is old: UPDATE_FIXTURES=1");
    }
}

#[test]
fn a_site_says_where_its_base_goes() {
    let world = nightreign();
    let placement = || world.call("map/placement", json!({ "view": 0 })).unwrap();
    world.select("LotResultPlayAreaParam", 1);
    assert_eq!(placement(), Value::Null);
    world.select("LotResultSmallBaseAndSpot", 5);
    let site = placement();
    assert_eq!((&site["isSite"], &site["attachId"]), (&json!(true), &json!(1)));
    assert_eq!(site["base"], json!({ "map": BASE, "name": "Fort", "variation": 2, "isThere": true, "parts": null }));
    let attach = &site["attach"];
    assert_eq!((&attach["label"], &attach["tile"]), (&json!("1 Lake"), &json!("m60_44_36_00")));
    assert_eq!((&attach["tiles"][1], &attach["region"]), (&json!(TILE), &Value::Null));
    assert_eq!(attach["isMissing"], json!(false));

    // Once it was searched the panel knows it, and that another one isn't there
    let find = |row: &Value| world.call("map/attach-point/find", json!({ "row": row })).unwrap();
    find(&attach["row"]);
    assert_eq!(placement()["attach"]["region"], json!({ "map": TILE, "name": "attach" }));
    world.select("SmallBaseAndSpotAttachPoint", 2);
    let point = placement();
    assert_eq!((&point["isSite"], &point["base"]), (&json!(false), &Value::Null));
    // The first search ended before the last tile
    assert_eq!(point["attach"]["isMissing"], json!(false));
    find(&point["attach"]["row"]);
    assert_eq!(placement()["attach"]["isMissing"], json!(true));

    world.call("map/session-parts/scan", Value::Null).unwrap();
    world.select("LotResultSmallBaseAndSpot", 6);
    let site = placement();
    assert_eq!((&site["attachId"], &site["attach"]), (&json!(9), &Value::Null));
    assert_eq!((&site["base"]["isThere"], &site["base"]["parts"]), (&json!(false), &Value::Null));
    world.select("LotResultSmallBaseAndSpot", 5);
    assert_eq!(placement()["base"]["parts"], json!(0));
}

#[test]
fn a_pattern_is_shown_and_copied() {
    let world = nightreign();
    let patterns = || world.call("map/patterns", Value::Null).unwrap()["patterns"].clone();
    let known = json!([{ "id": 7, "name": "Rare" }, { "id": 20, "name": "Night 1" }, { "id": 21, "name": "" }]);
    assert_eq!(patterns(), known);
    let show = |pattern: i32| world.call("map/pattern", json!({ "pattern": pattern })).unwrap();
    let shown = show(20);
    let texts = |shown: &Value, part: &str| -> Vec<(i64, String)> {
        let rows = shown[part].as_array().unwrap();
        rows.iter().map(|row| (row["id"].as_i64().unwrap(), row["text"].as_str().unwrap().to_owned())).collect()
    };
    assert_eq!(texts(&shown, "playAreas"), [(1, "playArea1 4, bossId1 7".to_owned())]);
    let flags = texts(&shown, "flags");
    assert!(flags[0].1 == "2, event flag 77" && flags[1].1.starts_with("11 ("), "{flags:?}");
    assert!(shown["shiftingEarth"].as_str().unwrap().starts_with("11 ("), "{shown}");
    assert!(shown["nightlord"].as_str().unwrap().starts_with('3'), "{shown}");
    let sites = shown["sites"].as_array().unwrap();
    assert_eq!((sites.len(), &sites[0]["attach"]["label"], &sites[1]["attach"]), (2, &json!("1 Lake"), &Value::Null));
    assert_eq!((&sites[0]["base"]["name"], &sites[1]["base"]["map"]), (&json!("Fort"), &json!("m32_99_00_00")));

    let clone = |target: i32| world.call("map/pattern/clone", json!({ "pattern": 20, "target": target }));
    assert_eq!(clone(21).unwrap_err().code, ErrorCode::Refused);
    clone(30).unwrap();
    let copy = show(30);
    assert_eq!(texts(&copy, "playAreas"), [(2, "playArea1 4, bossId1 7".to_owned())]);
    assert_eq!(texts(&copy, "flags").iter().map(|(id, _)| *id).collect::<Vec<_>>(), [5, 6]);
    let ids: Vec<_> = copy["sites"].as_array().unwrap().iter().map(|site| site["id"].clone()).collect();
    assert_eq!(ids, [10, 11]);
    // All params in one step
    world.call("edit/undo", json!({ "editor": "param", "view": 0 })).unwrap();
    assert_eq!(patterns(), known);

    // Another game has no patterns
    let world = World::new(ProjectType::ER, &[], &[("GameAreaParam", vec![row(1, "", &[])])]);
    assert_eq!(world.call("map/patterns", Value::Null).unwrap(), Value::Null);
}

#[test]
fn a_link_with_a_variation_opens_the_map() {
    let world = nightreign();
    let go = |command: &[&str]| {
        world.host.edit_project(world.id, |project| {
            let editor = project.shared.editor("map").unwrap().clone();
            editor.navigate(project, command)
        })
    };
    go(&["sessionpreview", BASE, "2"]).unwrap();
    for task in world.host.shared.tasks().list() {
        let _ = world.host.shared.tasks().wait(task.id);
    }
    let is_open = |project: &Project| Ok(project.parts.get::<ed_map::session::MapSession>()?.find(BASE).is_some());
    assert!(world.host.read_project(world.id, is_open).unwrap());
    let variation = || {
        world
            .host
            .read_project(world.id, |p| {
                let info = ed_map::visibility::info(p, 0)?;
                assert!(info.options.enabled);
                Ok(info.options.variations.get(BASE).copied())
            })
            .unwrap()
    };
    assert_eq!(variation(), Some(2));
    go(&["sessionpreview", BASE, "3"]).unwrap();
    assert_eq!(variation(), Some(3));
    assert!(go(&["sessionpreview", BASE, "bad"]).is_err());
    assert_eq!(variation(), Some(3));
    assert_eq!(go(&["sessionpreview"]).unwrap_err().code, ErrorCode::Invalid);
}
