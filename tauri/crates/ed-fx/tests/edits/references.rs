//! The uses of effects in time acts, maps and params.

use super::*;
use ed_tae::tae_data::TimeActBanks;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_io::SoulsFile;
use sb_maps::meta::MapData;
use sb_maps::read::MapFile;
use sb_params::{Param, ParamDef};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::english;
use sb_scripts::tae::{Event, Tae};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

fn sample_of(crate_: &str, path: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(crate_).join("tests/fixtures").join(path)).unwrap()
}

/// A binder of a character whose first animation starts an effect too.
fn with_event(data: &[u8], effect: i32) -> Vec<u8> {
    let (mut binder, _) = sb_containers::read_file::<Bnd4>(data).unwrap();
    let is_time_act = |file: &&mut BinderFile| file.name.as_ref().is_some_and(|name| name.ends_with(".tae"));
    let file = binder.files.iter_mut().find(is_time_act).unwrap();
    let mut time_act = Tae::from_bytes(&file.bytes).unwrap();
    let mut parameters = effect.to_le_bytes().to_vec();
    parameters.resize(16, 0);
    // SpawnOneShotFFX
    time_act.animations[0].events.push(Event::new(0.0, 1.0, 96, 0, parameters));
    file.bytes = time_act.to_bytes().unwrap();
    binder.to_bytes().unwrap()
}

/// A map whose first emitter has the effect.
fn with_emitter(data: &[u8], effect: i32) -> (Vec<u8>, String) {
    let mut map = MapFile::read(ProjectType::BB, data, &Default::default()).unwrap();
    let count = map.events().len();
    let index = (0..count).find(|index| map.events().entry(*index).unwrap().kind().name == "SFX").unwrap();
    let entry = map.events_mut().entry_mut(index).unwrap();
    sb_fields::set(entry, "EffectID", effect.into()).unwrap();
    let name = entry.name().to_owned();
    (map.to_compressed_bytes().unwrap(), name)
}

#[test]
fn time_acts_and_maps_are_searched() {
    let time_acts: Value = serde_json::from_slice(&sample_of("ed-tae", "tae_data/bb.json")).unwrap();
    let mut files: Files = (time_acts["Files"].as_object().unwrap().iter())
        .map(|(path, data)| (path.clone(), world::from_base64(data.as_str().unwrap())))
        .collect();
    let character = files.get_mut("project/chr/c3000.anibnd.dcx").unwrap();
    *character = with_event(character, 300);
    let (map, emitter) = with_emitter(&sample_of("sb-maps", "read/bb_original.msb.dcx"), 300);
    files.insert("game/map/mapstudio/m24_01_00_00.msb.dcx".to_owned(), map);
    let world = World::new(ProjectType::BB, &files);
    let scan_all = || ed_fx::edits::scan_references(&world.cx());
    let info = || call::<Value>(&world, "fx/references/info", json!(null)).unwrap();
    assert_eq!(info(), Value::Null);
    assert_eq!(scan_all().unwrap_err().code, ErrorCode::NotLoaded);

    ed_tae::tae_data::load(&world.cx()).unwrap();
    let start = Instant::now();
    let is_scanning = |project: &Project| Ok(project.parts.get::<TimeActBanks>()?.is_scanning());
    while world.host.read_project(world.id, is_scanning).unwrap() {
        assert!(start.elapsed() < Duration::from_secs(60), "the time acts aren't found");
        std::thread::sleep(Duration::from_millis(5));
    }
    world.edit(|project| {
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        project.parts.insert(MapData::load(ProjectType::BB, &files, &english()).0);
        Ok(())
    });
    let found = scan_all().unwrap();
    assert!(!found.is_stale);
    assert_eq!(info()["uses"], found.uses);
    let uses = || call::<Value>(&world, "fx/references/uses", json!({ "id": 300 })).unwrap();
    let time_act = json!({
        "Id": 300,
        "Kind": "TAE",
        "Source": "c3000",
        "Label": "c3000  a000_003000  [96] SpawnOneShotFFX.FFXID",
        "Command": "tae/select/c3000/3000",
    });
    let map = json!({
        "Id": 300,
        "Kind": "MSB",
        "Source": "m24_01_00_00",
        "Label": format!("m24_01_00_00  {emitter}  [SFX]  EffectID"),
        "Command": format!("map/select/m24_01_00_00/{emitter}/Event"),
    });
    assert_eq!(uses(), json!([time_act, map]));

    // Another session reads the file. A map that is written after it makes it stale
    let forget = || {
        world.edit(|project| {
            project.parts.remove::<ed_fx::edits::FxReferences>();
            Ok(())
        })
    };
    let kept = uses();
    forget();
    assert_eq!((uses(), info()["isStale"].clone()), (kept.clone(), json!(false)));
    std::thread::sleep(Duration::from_millis(20));
    fs::create_dir_all(world.folder.join("project/map/mapstudio")).unwrap();
    world.write("project/map/mapstudio/m24_01_00_00.msb.dcx", b"");
    forget();
    assert_eq!((uses(), info()["isStale"].clone()), (kept, json!(true)));
}

#[test]
fn params_are_searched_by_their_known_fields() {
    let xml = fs::read(sb_settings::Assets::path("PARAM").join("SDT/Defs/BulletParam.xml")).unwrap();
    let mut param = Param::from_paramdef(Arc::new(ParamDef::from_xml(&xml, true).unwrap()), false, 0).unwrap();
    for (index, (id, name, fields)) in [
        (10, "Arrow", vec![("sfxId_Bullet", "300"), ("sfxId_Hit", "7")]),
        (11, "Bolt", vec![("life", "300"), ("sfxId_Hit", "300"), ("sfxId_Flick", "301")]),
    ]
    .into_iter()
    .enumerate()
    {
        param.add_row(param.new_row(id, Some(name.to_owned()))).unwrap();
        for (field, value) in fields {
            let column = *param.column(field).unwrap();
            param.set_value(index, &column, &column.parse_value(value).unwrap()).unwrap();
        }
    }
    let file = BinderFile::new(FileFlags::FLAG1, 0, Some("Bullet.param".to_owned()), param.to_bytes().unwrap());
    let binder = Bnd4 { files: vec![file], ..Bnd4::default() }.to_bytes().unwrap();
    let effects = bnd4(&[(0, "f000000300.fxr", &sample("small_SDT.fxr"))]);
    let files =
        [(format!("game/{BINDER}"), effects), ("game/param/gameparam/gameparam.parambnd.dcx".to_owned(), binder)];
    let world = World::new(ProjectType::SDT, &files.into());
    let uses = || {
        let of_doc = json!({ "doc": world.main(300) });
        call::<Value>(&world, "fx/lookups/used-by", of_doc).unwrap()["params"].clone()
    };
    assert_eq!(uses(), Value::Null);
    ed_param::bank::ParamEditor.load(&world.cx()).unwrap();
    let of = |row: i32, name: &str, field: &str| {
        let command = format!("param/select/-1/Bullet/{row}");
        json!({ "effect": 300, "param": "Bullet", "row": row, "rowName": name, "field": field, "command": command })
    };
    assert_eq!(uses(), json!([of(10, "Arrow", "sfxId_Bullet"), of(11, "Bolt", "sfxId_Hit")]));
}
