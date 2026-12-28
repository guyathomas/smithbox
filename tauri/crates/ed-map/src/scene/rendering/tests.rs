use std::fs;
use std::path::PathBuf;

use sb_containers::binder::{Bnd4, FileFlags};
use sb_containers::BinderFile;
use sb_contract::services::ProjectExtension;
use sb_io::{SoulsFile, Vector2, Vector4};
use sb_mapfiles::IvInfo;
use sb_maps::read::MapFile;
use serde_json::{json, Value as Json};

use super::*;
use crate::common::{add, msb, row, Row, World};
use crate::lighting::environment::VolumeSummary;
use crate::lighting::tests::with_draw_params;

const MAP: &str = "m10_00_00_00";
/// Not one of the games
const NEW: &str = "m95_12_00_00";

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lighting").join(name)
}

fn theirs(part: &str) -> Vec<Json> {
    let all: Json = serde_json::from_slice(&fs::read(fixture("rendering-tool.json")).unwrap()).unwrap();
    all[part].as_array().unwrap().clone()
}

#[test]
fn bindings_are_current() {
    sb_contract::assert_bindings("ed-map/rendering", register);
}

#[test]
fn numbers_are_written_as_in_csharp() {
    let numbers = theirs("Numbers");
    assert!(numbers.len() > 50);
    for number in numbers {
        let value = f32::from_bits(number["Bits"].as_u64().unwrap() as u32);
        let ours = json!({
            "Bits": number["Bits"],
            "General": values::general(value),
            "Three": values::three(value),
            "Color": values::color(Vector4::new(value, 1.0, -value, value)),
            "Angle": values::angle(Vector2::new(value, 0.5)),
        });
        assert_eq!(ours, number);
    }
}

#[test]
fn the_volume_in_the_middle_is_borrowed_as_in_csharp() {
    for round in theirs("Medians") {
        let mut volumes = BakedVolumes::default();
        for info in round["Infos"].as_array().unwrap() {
            let light = info["Light"].as_f64().unwrap() as f32;
            let key = (info["Id"].as_i64().unwrap() as i32, info["Bake"].as_u64().unwrap() as u32);
            let sh_luminance = Vector4::new(0.0, 0.0, 0.0, light);
            volumes.infos.insert(key, IvInfo { sh_luminance, ..Default::default() });
        }
        let median = median_volume(&summaries(&volumes)).unwrap_or(-1);
        assert_eq!(i64::from(median), round["Median"].as_i64().unwrap(), "{round}");
    }
    let volume = |id, bakes, light| VolumeSummary { id, bakes, light };
    assert_eq!(median_volume(&[volume(3, 1, 9.0), volume(4, 2, 1.0), volume(5, 2, 2.0), volume(6, 2, 3.0)]), Some(5));
}

fn gparams(game: ProjectType) -> Vec<(String, Vec<u8>)> {
    let files = fs::read_dir(fixture(&format!("{game:?}"))).unwrap().map(|file| {
        let path = file.unwrap().path();
        (format!("param/drawparam/{}", path.file_name().unwrap().to_str().unwrap()), fs::read(&path).unwrap())
    });
    files.collect()
}

fn world(game: ProjectType, files: &[(String, Vec<u8>)], params: &[(&str, Vec<Row>)]) -> World {
    let world = World::with(game, files, params, |_| {});
    let extensions = world.host.shared.services::<dyn ProjectExtension>();
    let open = |project: &mut Project| extensions.iter().try_for_each(|other| other.opened(&world.host, project));
    world.host.edit_project(world.id, open).unwrap();
    world
}

fn ask(world: &World, view: Option<u32>, with_values: bool) -> Json {
    world.call("map/rendering/light", json!({ "view": view, "withValues": with_values })).unwrap()
}

fn set(world: &World, change: impl FnOnce(&mut ViewportSettings)) {
    world.host.shared.update(|settings: &mut Settings| change(&mut settings.viewport));
}

fn load(world: &World, map: &str) {
    world.call("map/load", json!({ "view": 0, "map": map, "select": true, "atOnce": true })).unwrap();
    let tasks = world.host.shared.tasks();
    while let Some(task) = tasks.list().into_iter().find(|task| task.command == "map/load-file") {
        tasks.wait(task.id).unwrap();
    }
    let is_there =
        |project: &Project| Ok(project.parts.get::<MapSession>()?.maps().iter().any(|open| open.name() == map));
    assert!(world.host.read_project(world.id, is_there).unwrap(), "{map}");
}

/// A map with a collision that names a GPARAM, and with boxes for volumes
fn map_of_elden_ring() -> MapFile {
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    add(map.parts_mut(), "Collision", "h000100", vec![]);
    let regions = map.regions_mut();
    for (name, volume) in [("Volume_001", -1), ("Volume_abc", 4), ("Vol", 4)] {
        add(regions, "EnvironmentMapEffectBox", name, vec![("EnvMapNumber", Value::I16(volume))]);
    }
    map
}

#[test]
fn the_files_and_weathers_of_a_map_can_be_chosen() {
    let mut files = gparams(ProjectType::ER);
    files.push(msb(MAP, &map_of_elden_ring()));
    let weather = |id, name, gparam| row(id, name, &[("GparamId", gparam)]);
    let params = [("WeatherParam", vec![weather(1, "Rain", 77), weather(2, "", 77), weather(3, "Rain", 77)])];
    let world = world(ProjectType::ER, &files, &params);
    let nothing = ask(&world, Some(0), true);
    assert_eq!(
        (&nothing["maps"], &nothing["values"], &nothing["gparams"]["files"]),
        (&json!([]), &json!([]), &json!([]))
    );
    assert_eq!(nothing["gparams"]["weathers"], json!([]));

    load(&world, MAP);
    let light = ask(&world, Some(0), false);
    assert_eq!(light["maps"], json!([MAP]));
    assert_eq!(light["gparams"]["files"][0], "m10_00_0000");
    assert_eq!((&light["values"], &light["drawParams"], &light["borrowed"]), (&json!([]), &Json::Null, &Json::Null));
    assert_eq!((&light["canFollowTime"], &light["times"][1]["hours"]), (&json!(true), &json!(4.0)));
    assert_eq!((&light["volumes"]["unlinked"], &light["volumes"]["skipped"]), (&json!(3), &json!(3)));
    assert_eq!(light["volumes"]["maps"], json!([{ "map": MAP, "baked": 0, "boxes": 3, "linked": 0 }]));
    let weather = |number: i32| {
        let weathers = light["gparams"]["weathers"].as_array().unwrap();
        weathers.iter().find(|weather| weather["number"] == number).map(|weather| weather["name"].clone())
    };
    // What the overlays of all maps are for
    assert_eq!(weather(2), Some(Json::Null));
    assert_eq!((weather(0), weather(77)), (None, None));
    let has = |list: &str, name: &str| light["gparams"][list].as_array().unwrap().iter().any(|file| file == name);
    assert!(has("others", "mapbase") && !has("others", "m10_00_0000") && !has("files", "mapbase"));

    // The collision that is selected names one of the area
    let session = |project: &Project| -> Result<_> {
        let session = project.parts.get::<MapSession>()?;
        let map = session.maps().first().unwrap();
        Ok((map.id(), map.objects().iter().copied().find(|id| map.name_of(*id) == "h000100").unwrap()))
    };
    let (map, collision) = world.host.read_project(world.id, session).unwrap();
    world.call("map/select", json!({ "view": 0, "objects": [collision], "mode": "Replace" })).unwrap();
    let mut of_collision = |number: i8| {
        let change = |project: &mut Project| {
            let mut map = project.parts.get_mut::<MapSession>()?.edit(map)?;
            let path = "SceneGparamConfigStruct.GparamSubID_Base".parse().unwrap();
            map.set(collision, &path, Value::I8(number)).map(drop)
        };
        world.host.edit_project(world.id, change).unwrap();
        ask(&world, Some(0), false)["gparams"]["ofCollision"].clone()
    };
    assert_eq!(
        [0, -1, 98, 101].map(&mut of_collision),
        [json!("m10_00_0000"), json!("m10_00_0000"), json!(null), json!(null)]
    );

    // What they say
    let values = |file: &str| {
        set(&world, |settings| settings.Viewport_Map_Lighting_File = file.to_owned());
        ask(&world, Some(0), true)["values"][0].clone()
    };
    let (own, other) = (values(""), values("m10_00_0002"));
    assert_eq!((&own["map"], &own["lights"].as_array().unwrap().len()), (&json!(MAP), &12));
    assert_eq!((&own["notes"], own["effects"].as_array().unwrap().len() > 10), (&json!([]), true));
    assert!(
        own["file"].as_str().unwrap().starts_with("m10_00_0000")
            && other["file"].as_str().unwrap().starts_with("m10_00_0002")
    );
    let sun = &own["lights"][0];
    assert_eq!(sun["name"], "Sun");
    assert!(sun["scene"].as_str().unwrap().contains(") x ") && sun["source"].is_string());
}

#[test]
fn a_weather_has_the_names_of_the_params() {
    let mut files = gparams(ProjectType::ER);
    files.push(msb(MAP, &map_of_elden_ring()));
    let weather = |id, name, gparam| row(id, name, &[("GparamId", gparam)]);
    let params =
        [("WeatherParam", vec![weather(1, "Rain", 2), weather(2, "", 2), weather(3, "Rain", 2), weather(4, "Sun", 1)])];
    let world = world(ProjectType::ER, &files, &params);
    load(&world, MAP);
    let light = ask(&world, Some(0), false);
    assert!(
        light["gparams"]["weathers"].as_array().unwrap().contains(&json!({ "number": 2, "name": "Rain, 2" })),
        "{light}"
    );
}

#[test]
fn the_rows_of_demons_souls_can_be_chosen() {
    let mut map = MapFile::new(ProjectType::DES).unwrap();
    for (name, light) in [("m0000", 1), ("m0001", 1), ("m0002", 5)] {
        let values = vec![("ModelName", Value::String(name.to_owned())), ("LightID", Value::U8(light))];
        add(map.parts_mut(), "MapPiece", name, values);
    }
    map.rebuild_models("m02_00_00_00");
    let world = world(ProjectType::DES, &[msb("m02_00_00_00", &map)], &[]);
    load(&world, "m02_00_00_00");
    assert_eq!(
        ask(&world, Some(0), true)["drawParams"],
        json!({ "map": null, "banks": [], "selected": null, "litParts": 0, "lights": 0 })
    );
    with_draw_params(&world);
    let light = ask(&world, Some(0), true);
    let choice = &light["drawParams"];
    assert_eq!((&choice["map"], &choice["selected"]), (&json!("m02_00_00_00"), &Json::Null));
    assert_eq!((&choice["litParts"], &choice["lights"]), (&json!(1), &json!(1)));
    let banks: Vec<_> =
        choice["banks"].as_array().unwrap().iter().map(|bank| (&bank["param"], &bank["usual"])).collect();
    assert_eq!(banks[0], (&json!("m02_LightBank"), &json!(1)));
    assert_eq!(banks.len(), 5);
    let rows = choice["banks"][0]["rows"].as_array().unwrap();
    assert!(rows.iter().any(|row| *row == json!({ "id": 5, "name": "Row 5" })), "{rows:?}");
    assert_eq!((&light["gparams"], &light["lightmaps"]), (&Json::Null, &json!("Materials")));
    let values = &light["values"][0];
    assert_eq!((values["notes"].as_array().unwrap().len(), &values["effects"]), (4, &json!([])));

    let find = |project: &Project| -> Result<_> {
        let map = project.parts.get::<MapSession>()?.maps().first().unwrap();
        Ok(map.objects().iter().copied().find(|id| map.name_of(*id) == "m0002").unwrap())
    };
    let piece = world.host.read_project(world.id, find).unwrap();
    world.call("map/select", json!({ "view": 0, "objects": [piece], "mode": "Replace" })).unwrap();
    let selected = &ask(&world, Some(0), false)["drawParams"]["selected"];
    assert_eq!((&selected["name"], &selected["rows"][0]), (&json!("m0002"), &json!(5)));
    // One for all
    set(&world, |settings| settings.Viewport_Map_DrawParam_Light_Row = 5);
    let light = ask(&world, Some(0), true);
    assert_eq!((&light["drawParams"]["litParts"], &light["drawParams"]["lights"]), (&json!(0), &json!(0)));
    assert_ne!(light["values"][0]["lights"], values["lights"]);
}

#[test]
fn the_model_editor_can_choose_a_map() {
    let info = |id: i32, bake: u32, light: f32| {
        let info = IvInfo { sh_luminance: Vector4::new(0.0, 0.0, 0.0, light), ..Default::default() };
        BinderFile::new(
            FileFlags::FLAG1,
            id * 10 + bake as i32,
            Some(format!("{NEW}_GIIV{id:04}_{bake:02}.ivinfo")),
            info.to_bytes().unwrap(),
        )
    };
    let infos = vec![info(3, 0, 9.0), info(4, 0, 1.0), info(4, 1, 2.0), info(6, 0, 3.0), info(6, 1, 3.0)];
    let infos = Bnd4 { files: infos, ..Bnd4::default() }.to_bytes().unwrap();
    let mut files = gparams(ProjectType::ER);
    files.push((format!("map/m95/{NEW}/{NEW}_high.ivinfobnd.dcx"), infos));
    let world = world(ProjectType::ER, &files, &[]);
    let usual = ask(&world, None, true);
    assert_eq!((&usual["borrowed"]["map"], &usual["borrowed"]["defaultMap"]), (&json!(MAP), &json!(MAP)));
    assert_eq!((&usual["maps"], &usual["values"][0]["map"]), (&json!([MAP]), &json!(MAP)));
    assert!(usual["borrowed"]["maps"].as_array().unwrap().contains(&json!(NEW)));
    assert_eq!((&usual["borrowed"]["volumes"], &usual["borrowed"]["volume"]), (&json!([]), &Json::Null));

    set(&world, |settings| {
        settings.Viewport_Environment_Map = NEW.to_owned();
        (settings.Viewport_Map_Lighting_Follow_Bakes, settings.Viewport_GI_Bake) = (false, 1);
    });
    let borrowed = ask(&world, None, false)["borrowed"].clone();
    let volume = |id: i32, bakes: u32, light: f32| json!({ "id": id, "bakes": bakes, "light": light });
    assert_eq!(borrowed["volumes"], json!([volume(3, 1, 9.0), volume(4, 2, 1.5), volume(6, 2, 3.0)]));
    assert_eq!((&borrowed["usual"], &borrowed["volume"], &borrowed["bake"]), (&json!(6), &json!(6), &json!(1)));
    // One that is only there for the first time of day
    set(&world, |settings| settings.Viewport_Environment_Volume = 3);
    let borrowed = ask(&world, None, false)["borrowed"].clone();
    assert_eq!((&borrowed["usual"], &borrowed["volume"], &borrowed["bake"]), (&json!(6), &json!(3), &json!(0)));
}

#[test]
fn games_without_light_have_no_choice() {
    let world = world(ProjectType::DS2S, &[], &[]);
    let nothing = json!({
        "maps": [], "gparams": null, "drawParams": null, "volumes": null, "borrowed": null, "times": [],
        "canFollowTime": false, "lightmaps": null, "modelSet": 1, "values": [],
    });
    let light = ask(&world, None, true);
    assert_eq!(
        (&light["borrowed"], &light["gparams"], &light["volumes"]),
        (&Json::Null, &Json::Null, &Json::Null),
        "{nothing}"
    );
}
