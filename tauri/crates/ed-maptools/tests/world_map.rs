//! The world map and the map information of Elden Ring. The files and what is painted into them come from the C# code
//! (`parity-app/Generators/MaptoolsWorldMap.cs`).

#[path = "../../ed-map/tests/common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use sb_assets::{tpf, Tpf};
use sb_containers::binder::FileFlags;
use sb_containers::{unwrap_dcx, BinderFile, Bnd4, Bxf4, DcxType, ReadOptions};
use sb_contract::*;
use sb_io::SoulsFile;
use sb_texture::dds::HeaderStyle;
use sb_texture::{encode_image, EncodeRequest, Image};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const NAMES: [&str; 5] = ["m60_08_10_02", "m60_09_10_02", "m60_08_11_02", "m60_09_11_02", "m61_11_09_02"];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn cases() -> Value {
    serde_json::from_slice(&fs::read(fixtures().join("world_map/cases.json")).unwrap()).unwrap()
}

fn info(name: &str) -> Vec<u8> {
    fs::read(fixtures().join(format!("world_map/{name}.mapinfotexbnd"))).unwrap()
}

fn info_path(name: &str) -> String {
    format!("other/mapinfotex/{name}.mapinfotexbnd.dcx")
}

/// A square of one colour, as a texture of the menu.
fn square(name: &str, color: [u8; 4]) -> tpf::Texture {
    let format = sb_assets::tpf::DxgiFormat(28);
    let image = Image::new(format, 256, 256, color.repeat(256 * 256)).unwrap();
    // Small enough to be a fixture
    let bc1 = sb_assets::tpf::DxgiFormat(71);
    let request = EncodeRequest { format: bc1, header: HeaderStyle::Legacy, four_cc: None, mip_levels: 1, size: None };
    let bytes = encode_image(image, &request).unwrap().dds.into();
    tpf::Texture { name: name.to_owned(), mipmaps: 1, bytes, ..tpf::Texture::default() }
}

fn dcx(data: &[u8]) -> Vec<u8> {
    sb_containers::compress(data, DcxType::DcxZstd).unwrap()
}

/// The menu's images of Elden Ring: of each level the squares in the middle, and one with several variants.
fn menu() -> Vec<(String, Vec<u8>)> {
    let mut binder = Bxf4 { version: "07D7R6".into(), ..Bxf4::default() };
    let mut add = |name: String, color: [u8; 4]| {
        let tpf = Tpf { textures: vec![square(&name, color)], ..Tpf::default() };
        let id = binder.files.len() as i32;
        let file =
            BinderFile::new(FileFlags::FLAG1, id, Some(format!("{name}.tpf.dcx")), dcx(&tpf.to_bytes().unwrap()));
        binder.files.push(file);
    };
    for (level, range) in [(0, 14..26), (1, 10..20), (2, 0..9)] {
        for x in range.clone() {
            for y in range.clone() {
                let shade = if (x + y) % 2 == 0 { 90 } else { 60 };
                let color = [shade, shade / (level + 1), 40 * level, 255];
                add(format!("MENU_MapTile_M00_L{level}_{x:02}_{y:02}_00000003"), color);
            }
        }
    }
    add("MENU_MapTile_M00_L0_00_00_00000000".into(), [255, 0, 0, 255]);
    add("MENU_MapTile_M00_L0_00_00_00000001".into(), [0, 255, 0, 255]);
    add("MENU_MapTile_M00_L0_00_00_00000005".into(), [0, 0, 255, 255]);
    add("MENU_MapTile_M10_L2_04_04_00000000".into(), [0, 0, 255, 255]);
    let masks = |name: &str, masks: &[(u32, u32)]| {
        let masks = masks.iter().map(|(id, mask)| format!("<MapTileMask id=\"{id}\" mask=\"{mask}\"/>"));
        let xml = format!("\u{feff}<?xml version=\"1.0\"?><Masks>{}</Masks>", masks.collect::<String>());
        (format!("MENU_MapTile_{name}.mtmsk"), xml.into_bytes())
    };
    let ranges = [(0, 14..26), (1, 10..20), (2, 0..9)];
    let all = ranges.iter().flat_map(|(level, range)| {
        let range = range.clone();
        range.clone().flat_map(move |x| range.clone().map(move |y| (level * 10000 + x * 100 + y, 3)))
    });
    let all: Vec<_> = all.chain([(0, 3)]).collect();
    let files = [masks("M00", &all), masks("M10", &[])];
    let files = (0..).zip(files).map(|(id, (name, data))| BinderFile::new(FileFlags::FLAG1, id, Some(name), data));
    let masks = Bnd4 { files: files.collect(), version: "07D7R6".into(), ..Bnd4::default() };
    let (header, data) = binder.write().unwrap();
    vec![
        ("menu/71_maptile.tpfbhd".into(), header),
        ("menu/71_maptile.tpfbdt".into(), data),
        ("menu/71_maptile.mtmskbnd.dcx".into(), dcx(&masks.to_bytes().unwrap())),
    ]
}

fn infos() -> Vec<(String, Vec<u8>)> {
    NAMES.map(|name| (info_path(name), info(name))).to_vec()
}

fn weather() -> Vec<Row> {
    let colors = |r, g, b, log| [("srcR", r), ("srcG", g), ("srcB", b), ("weatherLogId", log)];
    vec![
        row(1, "Clear", &colors(200, 180, 60, 10)),
        row(0, "Rain", &colors(40, 90, 220, 20)),
        row(2, "", &colors(120, 40, 160, 30)),
        row(300, "Not for pixels", &[]),
    ]
}

fn elden_ring() -> World {
    World::with(ProjectType::ER, &infos(), &[("WeatherLotTexParam", weather())], ed_maptools::register)
}

impl World {
    fn bytes(&self, name: &str, args: Value) -> Result<Vec<u8>> {
        let answer = self.host.call(Call { name: name.to_owned(), project: Some(self.id), args })?;
        let Answer::Json(id) = answer else { panic!() };
        self.host.shared.tasks().wait(serde_json::from_str(&id).unwrap())?.into_bytes()
    }

    fn state(&self) -> Value {
        self.call("map/world/info", Value::Null).unwrap()
    }

    fn dirty(&self) -> usize {
        self.state()["tiles"].as_array().unwrap().iter().filter(|t| t["dirty"] == true).count()
    }

    fn saved(&self, name: &str) -> Vec<u8> {
        let file = fs::read(self.folder.join("project").join(info_path(name))).unwrap();
        // The C# fixture records the binder before optional DCX compression.
        unwrap_dcx(&file, &ReadOptions::default()).unwrap().0.into_owned()
    }

    fn paint(&self, layer: &Value, value: &Value, change: Value) {
        let tool = if change.get("points").is_some() { json!({"Brush": change}) } else { json!({"Fill": change}) };
        let args =
            json!({ "revision": self.state()["revision"], "area": 60, "layer": layer, "value": value, "tool": tool });
        self.call("map/world/paint", args).unwrap();
    }

    fn history(&self, redo: bool) {
        self.call("map/world/history", json!({ "revision": self.state()["revision"], "redo": redo })).unwrap();
    }

    fn at(&self, x: i32, y: i32) -> Value {
        self.call("map/world/at", json!({ "area": 60, "x": x, "y": y })).unwrap()
    }
}

#[test]
fn strokes_and_fills_change_what_they_do_in_c_sharp() {
    let world = elden_ring();
    assert!(world.state().is_null());
    world.call("map/world/load", Value::Null).unwrap();
    let state = world.state();
    let tiles = state["tiles"].as_array().unwrap();
    assert_eq!((tiles.len(), world.dirty(), &state["errors"]), (5, 0, &json!([])));
    let damaged: Vec<_> =
        tiles.iter().filter(|tile| tile["errors"] != json!([null, null])).map(|t| &t["name"]).collect();
    assert_eq!(damaged, ["m60_08_11_02", "m60_09_11_02"]);
    let cases = cases();
    for case in cases["pixels"].as_array().unwrap() {
        let tile = tiles.iter().find(|t| t["name"] == case["name"]).unwrap();
        for (i, layer) in ["MapPiece", "MapName", "Weather", "Mimicry"].iter().enumerate() {
            let args = json!({"doc": tile["doc"], "version": tile["version"], "layer": layer});
            let plane = world.bytes("map/world/plane", args);
            if case["values"][i].is_null() {
                assert!(plane.is_err());
            } else {
                let at = case["y"].as_u64().unwrap() * 256 + case["x"].as_u64().unwrap();
                assert_eq!(plane.unwrap()[at as usize], case["values"][i]);
            }
        }
    }
    let mut before: BTreeMap<_, _> = NAMES.iter().map(|name| (name.to_string(), info(name))).collect();
    for (number, step) in cases["steps"].as_array().unwrap().iter().enumerate() {
        let is_same = before.iter().all(|(name, data)| step["after"][name] == json!(hash(data)));
        world.paint(&step["layer"], &step["value"], step["change"].clone());
        assert_eq!(world.dirty() == 0, is_same, "{number}");
        if !is_same {
            world.history(false);
            assert_eq!(world.dirty(), 0, "{number}");
            world.history(true);
        }
        let save = world.call("map/world/save", json!({"revision":world.state()["revision"], "doc": null})).unwrap();
        assert_eq!(save["failed"], json!([]));
        assert_eq!(world.dirty(), 0, "{number}");
        for (name, data) in &mut before {
            *data = world.saved(name);
            assert_eq!(json!(hash(data)), step["after"][name], "{number} {name}");
        }
    }
}

fn hash(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|byte| format!("{byte:02X}")).collect()
}

#[test]
fn the_page_learns_what_a_spot_and_a_value_are() {
    let world = elden_ring();
    world.call("map/world/load", Value::Null).unwrap();
    let of = json!({ "area": 60, "layer": "Weather" });
    let palette = world.call("map/world/palette", of).unwrap()["entries"].clone();
    let ids: Vec<_> = palette.as_array().unwrap().iter().map(|entry| entry["id"].clone()).collect();
    assert_eq!(ids, [0, 1, 2]);
    let fields = json!(["weatherLogId = 20"]);
    assert_eq!(palette[0], json!({ "id": 0, "name": "Rain", "color": [40, 90, 220], "fields": fields }));
    let find = |search: &str| {
        let args = json!({ "area": 60, "layer": "Weather", "search": search, "exact": false });
        world.call("map/world/find", args).unwrap()
    };
    assert_eq!([find("rain"), find("1"), find("x")], [json!([0]), json!([1]), json!([])]);
    assert_eq!(find("clear | 20"), json!([0, 1]));
    let of = json!({ "area": 61, "layer": "Mimicry" });
    assert_eq!(world.call("map/world/palette", of).unwrap()["entries"], json!([]));
    let spot = world.at(2304 + 5, -2816 + 250);
    assert_eq!(spot[2], json!({"layer":"Weather","value":0,"name":"Rain"}));
    assert_eq!(spot.as_array().unwrap().len(), 3);
    assert_eq!(world.at(0, 0), json!([]));
}

#[test]
fn reload_drops_what_is_unsaved_only_after_all_reads_succeed() {
    let world = elden_ring();
    world.call("map/world/load", Value::Null).unwrap();
    let old_revision = world.state()["revision"].clone();
    world.paint(&json!("Weather"), &json!(200), json!({"x": 2310, "y": -2540}));
    assert_eq!(world.at(2310, -2540)[2]["value"], 200);
    let state = world.state();
    let tile = state["tiles"].as_array().unwrap().iter().find(|t| t["name"] == "m60_09_10_02").unwrap();
    let old = json!({"doc":tile["doc"],"version":tile["version"],"layer":"Weather"});
    let pixels = world.bytes("map/world/plane", old.clone()).unwrap();
    assert_eq!((pixels.len(), pixels[20 * 256 + 6]), (65536, 200));

    assert!(world.call("map/world/reload", old_revision).is_err());
    let path = world.folder.join("project").join(info_path(NAMES[4]));
    let intact = fs::read(&path).unwrap();
    fs::write(&path, b"invalid").unwrap();
    assert!(world.call("map/world/reload", state["revision"].clone()).is_err());
    assert_eq!(world.at(2310, -2540)[2]["value"], 200);
    fs::write(&path, intact).unwrap();
    world.call("map/world/reload", state["revision"].clone()).unwrap();
    assert_eq!(world.dirty(), 0);
    assert_ne!(world.at(2310, -2540)[2]["value"], 200);
    assert!(world.bytes("map/world/plane", old).is_err());
    assert_eq!(world.state()["undo"], false);
}

#[test]
fn elden_ring_shows_the_squares_with_all_fragments() {
    let world = World::with(ProjectType::ER, &menu(), &[("WeatherLotTexParam", weather())], ed_maptools::register);
    assert_eq!(world.call("map/world/game", Value::Null).unwrap(), "ER");
    let sheet = world.call("map/world/open", Value::Null).unwrap();
    assert_eq!(sheet["size"], 10496);
    let cells = sheet["cells"].as_array().unwrap();
    let level = |map: &str, level: u8| {
        cells
            .iter()
            .filter(|c| c["map"] == map && c["level"] == level)
            .map(|c| json!([c["x"], c["y"]]))
            .collect::<Vec<_>>()
    };
    let levels = [0, 1, 2].map(|i| level("M00", i));
    assert_eq!(
        levels.map(|cells| (cells.len(), cells[0].clone())),
        [(145, json!([0, 0])), (100, json!([10, 10])), (81, json!([0, 0]))]
    );
    assert_eq!(level("M10", 2), [json!([4, 4])]);
    let picture = |x: u32| world.bytes("map/world/image", json!({ "map": "M00", "level": 0, "x": x, "y": x }));
    let square = picture(0).unwrap();
    assert_eq!(square.len(), 8 + 256 * 256 * 4);
    assert_eq!((&square[..8], &square[8..12]), (&[0, 1, 0, 0, 0, 1, 0, 0][..], &[0, 255, 0, 255][..]));
    assert!(picture(1).is_err());
    let maps = world.call("map/world/blocks", Value::Null).unwrap();
    let first = maps.as_array().unwrap().iter().find(|m| m["name"] == "m60_44_50_00").unwrap();
    assert_eq!((&first["x"], &first["y"], &first["size"]), (&json!(4096), &json!(3584), &json!(256)));
    assert_eq!((&first["level"], &first["variant"]), (&json!(0), &json!(0)));
}

#[test]
fn nightreign_has_an_underground() {
    let tpf = |squares: &[(&str, [u8; 4])]| {
        let textures = squares.iter().map(|(name, color)| square(&format!("MENU_MapTile_{name}"), *color)).collect();
        dcx(&Tpf { textures, ..Tpf::default() }.to_bytes().unwrap())
    };
    let (red, green, blue) = ([255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]);
    let files = [
        (
            "menu/71_maptile_m00.tpf.dcx".to_owned(),
            tpf(&[("L0_00_00", red), ("L0_01_00", green), ("L0_00_00_B1", blue)]),
        ),
        ("menu/71_maptile_m02.tpf.dcx".to_owned(), tpf(&[("L1_02_01", red), ("L2_00_00", red)])),
    ];
    let world = World::with(ProjectType::NR, &files, &[], ed_maptools::register);
    let sheet = world.call("map/world/open", Value::Null).unwrap();
    assert_eq!(sheet["size"], 1536);
    let color = |image: &str, x: u32| {
        let args = json!({ "map": image, "level": 0, "x": x, "y": 0 });
        world.bytes("map/world/image", args).unwrap()[8..12].to_vec()
    };
    assert_eq!(color("M00", 0), red);
    assert_eq!([color("M00_B1", 0), color("M00_B1", 1)], [blue, green]);
    let crater: Vec<_> =
        sheet["cells"].as_array().unwrap().iter().filter(|c| c["map"].as_str().unwrap().starts_with("M02")).collect();
    assert_eq!(crater, [&json!({"map":"M02","x":2,"y":1,"level":1})]);
}

#[test]
fn the_page_has_a_project_to_test_with() {
    // Written with UPDATE_FIXTURES=1, for the test of the page in a browser
    let folder = fixtures().join("world_map_project/project");
    let regulation = regulation(ProjectType::ER, &[("WeatherLotTexParam", weather())]);
    let files = menu().into_iter().chain(infos().into_iter().map(|(path, data)| (path, dcx(&data))));
    for (path, data) in files.chain([("regulation.bin".into(), regulation)]) {
        let file = folder.join(&path);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, &data).unwrap();
        }
        assert!(fs::read(&file).unwrap() == data, "{path} is old: UPDATE_FIXTURES=1");
    }
}
