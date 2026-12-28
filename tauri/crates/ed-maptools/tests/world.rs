mod support;

use sb_assets::{
    tpf::{Platform, Texture},
    Tpf,
};
use sb_containers::{read_file, BinderFile, Bnd4, Bxf4};
use sb_contract::{Call, ProjectType, SaveScope, TaskContext};
use sb_io::SoulsFile;
use serde_json::{json, Value};
use std::{fs, path::Path};
use support::{World, OTHER};

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/world", ed_maptools::world::register);
}

const FILE: &str = "map/m60/m60_08_10_02/m60_08_10_02.mapinfotexbnd.dcx";
const BEFORE: &[u8] = include_bytes!("fixtures/world/tile.before");
const AFTER: &[u8] = include_bytes!("fixtures/world/tile.after");
const DDS: &[u8] = include_bytes!("../../ed-texture/tests/fixtures/ui_project/images/small.dds");

fn write(root: &Path, path: &str, bytes: &[u8]) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, bytes).unwrap()
}

fn open() -> World {
    let w = World::with_project(ProjectType::ER, |root| {
        write(root, FILE, BEFORE);
        write(root, "map/m61/m61_08_11_02.mapinfotexbnd.dcx", b"bad binder");
    });
    w.call("map/world/load", Value::Null);
    let page = info(&w);
    assert_eq!(page["tiles"].as_array().unwrap().len(), 1, "{page}");
    assert_eq!(page["errors"].as_array().unwrap().len(), 1);
    w
}
fn info(w: &World) -> Value {
    w.call("map/world/info", Value::Null)
}
fn paint(w: &World, layer: &str, x: u32, y: u32, value: u8) -> Value {
    let page = info(w);
    let point = [(8 * 256 + x) as f32 + 0.5, y as f32 - 2560.0 + 0.5];
    let request = json!({"revision":page["revision"],"area":60,"layer":layer,"value":value,
        "tool":{"Brush":{"size":1,"points":[point]}}});
    assert_eq!(w.call("map/world/paint", request.clone()), 1);
    request
}
fn bytes(w: &World, name: &str, args: Value) -> Vec<u8> {
    let answer = w.host.call(Call { name: name.into(), project: Some(w.id), args }).unwrap();
    let id = serde_json::from_str(&answer.into_json().unwrap()).unwrap();
    w.host.shared.tasks().wait(id).unwrap().into_bytes().unwrap()
}
fn pixel(w: &World, layer: &str, x: usize, y: usize) -> u8 {
    let tile = &info(w)["tiles"][0];
    let data = bytes(w, "map/world/plane", json!({"doc":tile["doc"],"version":tile["version"],"layer":layer}));
    data[256 * y + x]
}
fn history(w: &World, redo: bool) {
    w.call("map/world/history", json!({"revision":info(w)["revision"],"redo":redo}));
}

#[test]
fn paint_the_original_reference_coordinates_then_save_all_and_reopen() {
    let w = open();
    let disk = w.folder.join("project").join(FILE);
    let original = info(&w);
    let doc = &original["tiles"][0]["doc"];
    assert!(w.call("map/world/blocks", Value::Null).as_array().unwrap().iter().any(|m| m["name"] == OTHER));
    w.open(&[OTHER]);
    assert!(w
        .call("map/maps", json!({"view":0}))
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["name"] == OTHER && m["state"] == "Open"));
    let palette = w.call("map/world/palette", json!({"area":61,"layer":"Weather"}));
    assert_eq!(palette["param"], "WeatherLotTexParam_m61");
    assert_eq!(original["undo"], false);
    for (i, layer) in ["MapPiece", "MapName", "Weather", "Mimicry"].into_iter().enumerate() {
        let x = i * 43;
        let y = 255 - i * 29;
        let old = pixel(&w, layer, x, y);
        let request = paint(&w, layer, x as u32, y as u32, 250);
        assert!(w.try_call("map/world/paint", request).is_err());
        assert_eq!(pixel(&w, layer, x, y), 250);
        history(&w, false);
        assert_eq!(pixel(&w, layer, x, y), old);
        if i == 0 {
            assert_eq!(info(&w)["tiles"][0]["dirty"], false);
        }
        history(&w, true);
    }
    assert_eq!(info(&w)["tiles"][0]["dirty"], true);
    assert!(w.try_call("map/world/save", json!({"revision":original["revision"],"doc":doc})).is_err());
    w.call("edit/undo", json!({"editor":"map","view":0}));
    assert_eq!(pixel(&w, "Mimicry", 129, 168), 250);
    assert!(fs::read(&disk).unwrap() == BEFORE);
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let report = w.host.shared.editor("map").unwrap().save(&cx, SaveScope::All).unwrap();
    assert!(report.failed.is_empty(), "{report:?}");
    let (saved, mode) = read_file::<Bnd4>(&fs::read(&disk).unwrap()).unwrap();
    let (expected, compression) = read_file::<Bnd4>(AFTER).unwrap();
    assert_eq!(mode, compression);
    assert!(saved == expected);
    assert_eq!(info(&w)["tiles"][0]["dirty"], false);
    history(&w, false);
    assert_eq!(info(&w)["tiles"][0]["dirty"], true);
    w.call("map/world/revert", json!({"revision":info(&w)["revision"],"doc":doc}));
    assert_eq!(pixel(&w, "Mimicry", 129, 168), 250);
    let now = info(&w);
    assert_eq!(now["tiles"][0]["dirty"], false);
    assert_eq!(now["undo"], false);
    assert_eq!(now["redo"], false);
}

fn save_tile(w: &World) -> Value {
    let tile = info(w);
    w.call("map/world/save", json!({"revision":tile["revision"], "doc":tile["tiles"][0]["doc"]}))
}

fn weather_at_origin(bmp: &BinderFile) -> usize {
    assert_eq!(bmp.name.as_deref(), Some("M60_08_10_02.BMP"));
    u32::from_le_bytes(bmp.bytes[10..14].try_into().unwrap()) as usize + 255 * 256 * 3
}

#[test]
fn saving_uses_the_latest_binder_order_compression_and_unedited_members() {
    let w = open();
    let path = w.folder.join("project").join(FILE);
    let (mut changed, _) = read_file::<Bnd4>(BEFORE).unwrap();
    // Another tool updated Mimicry and an unrelated entry, then changed the file order.
    changed.files[0].bytes[100] ^= 0xff;
    changed.files[1].bytes.extend_from_slice(b"external edit");
    changed.files.swap(0, 2);
    let expected_compression = sb_containers::DcxType::DcxZstd;
    fs::write(&path, sb_containers::compress(&changed.to_bytes().unwrap(), expected_compression).unwrap()).unwrap();
    let index = weather_at_origin(&changed.files[0]);
    // Both saves must keep the external Mimicry pixels, still unseen in this view.
    for value in [253, 252] {
        paint(&w, "Weather", 0, 0, value);
        assert_eq!(save_tile(&w)["failed"], json!([]));
        let (saved, compression) = read_file::<Bnd4>(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(compression, expected_compression);
        changed.files[0].bytes[index] = value;
        assert!(saved == changed);
    }
    let other = pixel(&w, "Mimicry", 0, 0).wrapping_add(1);
    paint(&w, "Mimicry", 0, 0, other);
    assert_eq!(save_tile(&w)["failed"][0]["error"]["code"], "Conflict");
    assert!(read_file::<Bnd4>(&fs::read(path).unwrap()).unwrap().0 == changed);
}

#[test]
fn changed_or_missing_edited_bitmaps_are_conflicts_and_leave_the_paint_unsaved() {
    let w = open();
    paint(&w, "Weather", 0, 0, 253);
    let path = w.folder.join("project").join(FILE);
    let (mut changed, compression) = read_file::<Bnd4>(BEFORE).unwrap();
    let index = weather_at_origin(&changed.files[2]);
    changed.files[2].bytes[index] = 241;
    for missing in [false, true] {
        if missing {
            changed.files.remove(2);
        }
        let bytes = sb_containers::compress(&changed.to_bytes().unwrap(), compression).unwrap();
        fs::write(&path, &bytes).unwrap();
        let report = save_tile(&w);
        assert_eq!(report["failed"].as_array().unwrap().len(), 1);
        assert_eq!(report["failed"][0]["error"]["code"], "Conflict");
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(info(&w)["tiles"][0]["dirty"], true);
        assert_eq!(pixel(&w, "Weather", 0, 0), 253);
    }
}

#[test]
fn a_writer_after_the_tile_merge_is_preserved_until_the_next_fresh_save() {
    use sb_project::vfs::{ProjectFiles, WriteCheck};

    let w = open();
    paint(&w, "Weather", 0, 0, 253);
    let path = w.folder.join("project").join(FILE);
    let (mut changed, compression) = read_file::<Bnd4>(BEFORE).unwrap();
    changed.files[1].bytes.extend_from_slice(b"late external edit");
    let outside = sb_containers::compress(&changed.to_bytes().unwrap(), compression).unwrap();
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let files = cx.read(|p| Ok(p.parts.get::<ProjectFiles>()?.clone())).unwrap();
    let (target, bytes) = (path.clone(), outside.clone());
    files.before_checked_write(move |_, check| {
        assert!(matches!(check, WriteCheck::Edit));
        fs::write(&target, &bytes)?;
        Ok(())
    });
    let failed = save_tile(&w);
    assert_eq!(failed["failed"][0]["error"]["code"], "Conflict", "{failed}");
    assert_eq!(fs::read(&path).unwrap(), outside);
    assert_eq!(info(&w)["tiles"][0]["dirty"], true);
    files.before_write(|_| Ok(()));
    assert_eq!(save_tile(&w)["failed"], json!([]));
    let (saved, _) = read_file::<Bnd4>(&fs::read(path).unwrap()).unwrap();
    assert_eq!(saved.files[1].bytes, changed.files[1].bytes);
    let weather = &saved.files[2];
    assert_eq!(weather.bytes[weather_at_origin(weather)], 253);
    assert_eq!(info(&w)["tiles"][0]["dirty"], false);
}

#[test]
fn saving_a_stroke_does_not_acknowledge_a_later_stroke() {
    use sb_project::vfs::ProjectFiles;
    use std::sync::{mpsc::channel, Mutex};
    use std::time::Duration;

    let w = open();
    paint(&w, "Weather", 0, 0, 253);
    let cx = TaskContext::detached(&w.host, Some(w.id));
    let files = cx.read(|p| Ok(p.parts.get::<ProjectFiles>()?.clone())).unwrap();
    let (entered, pending) = channel();
    let (resume, wait) = channel();
    let wait = Mutex::new(wait);
    let timeout = Duration::from_secs(60);
    files.before_write(move |_| {
        entered.send(()).unwrap();
        wait.lock().unwrap().recv_timeout(timeout).unwrap();
        Ok(())
    });
    std::thread::scope(|scope| {
        let saving = scope.spawn(|| {
            let cx = TaskContext::detached(&w.host, Some(w.id));
            w.host.shared.editor("map").unwrap().save(&cx, SaveScope::All).unwrap()
        });
        pending.recv_timeout(timeout).unwrap();
        paint(&w, "Weather", 0, 0, 252);
        resume.send(()).unwrap();
        assert!(saving.join().unwrap().failed.is_empty());
    });
    files.before_write(|_| Ok(()));
    let disk = || {
        let (binder, _) = read_file::<Bnd4>(&fs::read(w.folder.join("project").join(FILE)).unwrap()).unwrap();
        let bitmap = &binder.files[2];
        bitmap.bytes[weather_at_origin(bitmap)]
    };
    assert_eq!(disk(), 253);
    assert_eq!(pixel(&w, "Weather", 0, 0), 252);
    assert_eq!(info(&w)["tiles"][0]["dirty"], true);
    assert_eq!(save_tile(&w)["failed"], json!([]));
    assert_eq!(disk(), 252);
    assert_eq!(info(&w)["tiles"][0]["dirty"], false);
}

#[test]
fn one_hundred_strokes_and_a_saved_tile_have_separate_lifetimes() {
    let w = open();
    paint(&w, "Weather", 0, 0, 253);
    let before = info(&w);
    let result = w.call("map/world/save", json!({"revision":before["revision"],"doc":before["tiles"][0]["doc"]}));
    assert_eq!(result["failed"], json!([]));
    for i in 1..=101 {
        paint(&w, "Weather", 0, 0, i);
    }
    for _ in 0..100 {
        history(&w, false);
    }
    let after = info(&w);
    assert_eq!(after["undo"], false);
    assert_eq!(after["redo"], true);
    assert_eq!(after["tiles"][0]["dirty"], true);
    assert_eq!(pixel(&w, "Weather", 0, 0), 1);
}

fn tpf(names: &[&str]) -> Vec<u8> {
    let textures = names
        .iter()
        .map(|s| Texture {
            name: s.to_string(),
            platform: Platform::Pc,
            format: 9,
            mipmaps: 1,
            bytes: DDS.into(),
            ..Texture::default()
        })
        .collect();
    Tpf { textures, platform: Platform::Pc, encoding: 1, flag2: 3, ..Tpf::default() }.to_bytes().unwrap()
}
fn check_pixels(w: &World, cell: &Value) {
    let data = bytes(w, "map/world/image", cell.clone());
    let width = u32::from_le_bytes(data[..4].try_into().unwrap());
    let height = u32::from_le_bytes(data[4..8].try_into().unwrap());
    assert!(width != 0 && height != 0);
    assert_eq!(data.len(), 8 + (width * height * 4) as usize);
}

#[test]
fn er_mask_selects_the_right_image_without_loading_other_textures() {
    let w = World::with_project(ProjectType::ER, |folder| {
        let masks = Bnd4 {
            files: vec![BinderFile {
                name: Some("MENU_MapTile_M00.mtmsk".into()),
                bytes: br#"<Tiles><MapTileMask id="203" mask="11"/></Tiles>"#.to_vec(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let files = [(0, b"not a tpf".to_vec()), (11, tpf(&["sample"])), (15, vec![])]
            .into_iter()
            .map(|(id, bytes)| BinderFile {
                name: Some(format!(r"N:\menu\MENU_MapTile_M00_L0_02_03_{id:08x}.tpf")),
                id,
                bytes,
                ..Default::default()
            })
            .collect();
        let (header, data) = Bxf4 { files, ..Default::default() }.write().unwrap();
        write(folder, "menu/71_maptile.tpfbhd", &header);
        write(folder, "menu/71_maptile.tpfbdt", &data);
        write(folder, "menu/71_maptile.mtmskbnd.dcx", &masks.to_bytes().unwrap());
    });
    let sheet = w.call("map/world/open", Value::Null);
    assert_eq!(sheet["size"], 10496);
    assert_eq!(sheet["cells"], json!([{"level":0,"x":2,"y":3,"map":"M00"}]));
    check_pixels(&w, &sheet["cells"][0]);
}

#[test]
fn nr_underground_replaces_only_the_named_cells() {
    let w = World::with_project(ProjectType::NR, |folder| {
        write(
            folder,
            "menu/71_maptile_m03.tpf.dcx",
            &tpf(&[
                "MENU_MapTile_L1_01_02",
                "MENU_MapTile_L1_01_03",
                "MENU_MapTile_L1_01_03_B1",
                "MENU_MapTile_L2_01_03_B1",
            ]),
        )
    });
    assert!(w.try_call("map/world/load", Value::Null).is_err());
    let sheet = w.call("map/world/open", Value::Null);
    assert_eq!(sheet["size"], 1536);
    let cells = sheet["cells"].as_array().unwrap();
    assert_eq!(cells.len(), 4);
    for cell in cells {
        assert_eq!(cell["level"], 1);
        check_pixels(&w, cell)
    }
    assert_eq!(cells[2]["map"], "M03_B1");
    assert_eq!(cells[2]["y"], 2);
}
