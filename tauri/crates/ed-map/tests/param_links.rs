//! What the Param Editor shows of the maps. The C# draws and decides in one go, so there is nothing to compare with: the
//! cases are its rules (`ParamMapReferences`, `RandomAppearPanel`, `MapPlacementPanel`, `MapPatternTool`).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_map::param_links::*;
use ed_param::bank::ParamBanks;
use ed_param::edit_core::ParamViews;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::*;
use sb_fields::ObjectValue;
use sb_io::SoulsFile;
use sb_maps::read::MapFile;
use sb_msb::MsbParam;
use sb_params::{FormatFlags1, Param, ParamDef};
use sb_project::project_model::ProjectModel;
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

struct Row {
    id: i32,
    name: &'static str,
    values: Vec<(&'static str, String)>,
}

fn row(id: i32, name: &'static str, values: &[(&'static str, i64)]) -> Row {
    Row { id, name, values: values.iter().map(|(field, value)| (*field, value.to_string())).collect() }
}

fn param(game: ProjectType, name: &str, rows: &[Row]) -> Param {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Smithbox.Data/Assets/PARAM");
    let folder = assets.join(format!("{game:?}/Defs"));
    let file = match name {
        "ItemLotParam_map" => "ItemLotParam",
        "AssetEnvironmentGeometryParam" => "AssetGeometryParam",
        "Bullet" => "BulletParam",
        name => name,
    };
    let xml = fs::read(folder.join(format!("{file}.xml"))).unwrap();
    let mut param = Param::from_paramdef(Arc::new(ParamDef::from_xml(&xml, true).unwrap()), false, u64::MAX).unwrap();
    // For names of paramdefs with more than 32 letters
    param.format_2d =
        FormatFlags1(FormatFlags1::FLAG01.0 | FormatFlags1::LONG_DATA_OFFSET.0 | FormatFlags1::OFFSET_PARAM_TYPE.0);
    for (index, row) in rows.iter().enumerate() {
        param.add_row(param.new_row(row.id, Some(row.name.to_owned()))).unwrap();
        for (field, text) in &row.values {
            let column = *param.column(field).unwrap();
            param.set_value(index, &column, &column.parse_value(text).unwrap()).unwrap();
        }
    }
    param
}

/// The file of all params, of a version that has every field of the paramdefs.
fn regulation(game: ProjectType, params: &[(&str, Vec<Row>)]) -> Vec<u8> {
    let file = |(id, (name, rows)): (i32, &(&str, Vec<Row>))| {
        BinderFile::new(
            FileFlags::FLAG1,
            id,
            Some(format!("{name}.param")),
            param(game, name, rows).to_bytes().unwrap(),
        )
    };
    let files = (0..).zip(params).map(file).collect();
    Bnd4 { files, version: "99999999".into(), ..Bnd4::default() }.to_bytes().unwrap()
}

struct World {
    host: Arc<Host>,
    id: ProjectId,
    folder: PathBuf,
}

impl World {
    /// The files are below the project's folder.
    fn new(game: ProjectType, files: &[(String, Vec<u8>)], params: &[(&str, Vec<Row>)]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("ed-map-param-links-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("game")).unwrap();
        fs::write(folder.join("game/regulation.bin"), regulation(game, params)).unwrap();
        for (path, data) in files {
            let path = folder.join("project").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }
        fs::create_dir_all(folder.join("project")).unwrap();
        let shared = Shared::default();
        sb_settings::load_from(&shared, &folder.join("settings"));
        let descriptor = Descriptor {
            project_type: game,
            project_path: folder.join("project").display().to_string(),
            data_path: folder.join("game").display().to_string(),
            enable_map_editor: true,
            enable_model_editor: true,
            enable_param_editor: true,
            ..Descriptor::default()
        };
        let text = sb_project::vfs::english();
        let model = ProjectModel::open(&descriptor, &shared.get::<Settings>(), &text, |_| Ok(())).unwrap().0;
        let mut registry = Registry::default();
        sb_edit::register(&mut registry);
        registry.module("sb-core/props", sb_core::props::register);
        ed_param::register(&mut registry);
        registry.module("ed-map/session", ed_map::session::register);
        registry.module("ed-map/placement-rules", ed_map::placement_rules::register);
        registry.module("ed-map/param-links", ed_map::param_links::register);
        let host = Host::new(shared, registry);
        let fill = |project: &mut Project| {
            project.parts.insert(model.files.clone());
            project.parts.insert(model);
            Ok(())
        };
        let id = host.add_project(fill).unwrap();
        let world = Self { host, id, folder };
        let cx = TaskContext::detached(&world.host, Some(id));
        for editor in ["param", "map"] {
            world.host.shared.editor(editor).unwrap().clone().load(&cx).unwrap();
        }
        world
    }

    /// Calls a command as the page does, and waits for a task.
    fn call(&self, name: &str, args: Value) -> Result<Value> {
        let kind = self.host.registry().commands().find(|(known, _)| *known == name).unwrap().1;
        let mut answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        if kind == CommandKind::Task {
            let Answer::Json(id) = answer else { panic!() };
            answer = self.host.shared.tasks().wait(serde_json::from_str(&id).unwrap())?;
        }
        let Answer::Json(answer) = answer else { panic!() };
        Ok(serde_json::from_str(&answer).unwrap())
    }

    fn uid(&self, param: &str, id: i32) -> u32 {
        let find = |project: &Project| {
            let doc = project.parts.get::<ParamBanks>()?.primary.get(param).unwrap();
            Ok(doc.row_uid(doc.rows_with_id(id).next().unwrap()))
        };
        self.host.read_project(self.id, find).unwrap()
    }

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

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn add(list: &mut dyn MsbParam, kind: &str, name: &str, values: Vec<(&str, sb_fields::Value)>) {
    let kind = list.kinds().iter().position(|known| known.name == kind).unwrap();
    let mut entry = ObjectValue::new(list.describe_kind(kind).unwrap());
    sb_fields::set(&mut entry, "Name", sb_fields::Value::String(name.to_owned())).unwrap();
    for (field, value) in values {
        sb_fields::set(&mut entry, field, value).unwrap();
    }
    list.insert(list.len(), &entry).unwrap();
}

fn msb(name: &str, map: &MapFile) -> (String, Vec<u8>) {
    (format!("map/mapstudio/{name}.msb.dcx"), map.to_bytes().unwrap())
}

// ---- Buttons ----

/// A map of Elden Ring with a treasure on an asset, and one without a part.
fn with_treasure() -> MapFile {
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    let part = "AEG099_610_9000";
    let of_lot = |lot: i32| ("ItemLotID", sb_fields::Value::I32(lot));
    add(map.events_mut(), "Treasure", "empty", vec![of_lot(10_000_020)]);
    let holder = ("TreasurePartName", sb_fields::Value::String(part.to_owned()));
    add(map.events_mut(), "Treasure", "treasure", vec![of_lot(10_000_010), holder]);
    add(map.parts_mut(), "Asset", part, vec![("ModelName", sb_fields::Value::String("AEG099_610".to_owned()))]);
    map.rebuild_models(DUNGEON);
    map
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
    go(&["sessionpreview", BASE, "3"]).unwrap();
    assert_eq!(go(&["sessionpreview"]).unwrap_err().code, ErrorCode::Invalid);
}
