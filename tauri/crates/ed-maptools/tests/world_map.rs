//! The world map and the map information of Elden Ring. The files and what is painted into them come from the C# code
//! (`parity-app/Generators/MaptoolsWorldMap.cs`).

#[path = "../../ed-map/tests/common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use ed_maptools::list_files::ListFile;
use ed_maptools::world_map::info::{InfoTile, Layer};
use ed_maptools::world_map::layout::{tiles, WorldMapSource};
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
        self.call("map/map-info/state", json!({ "area": "m60" })).unwrap()
    }

    /// Without the compression, which that of the C# doesn't have here
    fn saved(&self, name: &str) -> Vec<u8> {
        let file = fs::read(self.folder.join("project").join(info_path(name))).unwrap();
        unwrap_dcx(&file, &ReadOptions::default()).unwrap().0.into_owned()
    }

    fn undo(&self, name: &str) {
        self.call(name, json!({ "editor": "map", "view": u32::MAX })).unwrap();
    }

    fn at(&self, area: &str, x: i32, y: i32) -> Value {
        self.call("map/map-info/at", json!({ "area": area, "x": x, "y": y })).unwrap()
    }
}

#[test]
fn maps_are_where_the_c_sharp_program_has_them() {
    let cases = cases();
    let mut names = Vec::new();
    for area in [60, 61] {
        for last in [0, 1, 2, 3, 10, 11, 12, 52] {
            for x in (7..62).step_by(3) {
                names.extend((6..66).step_by(5).map(|y| format!("m{area}_{x:02}_{y:02}_{last:02}")));
            }
        }
    }
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let placed = |source| {
        let of = |tile: ed_maptools::world_map::layout::Tile| json!({ "name": tile.name, "kind": tile.kind, "x": tile.x, "y": tile.y, "size": tile.size });
        tiles(&names, source).into_iter().map(of).collect::<Vec<_>>()
    };
    let expected = |list: &Value| {
        let number = |value: &Value| json!(value.as_f64().unwrap() as f32);
        let tile = |tile: &Value| json!({ "name": tile["name"], "kind": tile["kind"], "x": number(&tile["x"]), "y": number(&tile["y"]), "size": number(&tile["size"]) });
        list.as_array().unwrap().iter().map(tile).collect::<Vec<_>>()
    };
    let (er, nr) = (&cases["er"], &cases["nr"]);
    assert!(er["VanillaLayout"].as_array().unwrap().len() > 50);
    assert_eq!(placed(WorldMapSource::LandsBetween), expected(&er["VanillaLayout"]));
    assert_eq!(placed(WorldMapSource::ShadowOfTheErdtree), expected(&er["SoteLayout"]));
    assert!(nr["LimveldLayout"].as_array().unwrap().len() > 100);
    assert_eq!(placed(WorldMapSource::Crater), expected(&nr["LimveldLayout"]));
    let of_crater = ["m60_41_40_20", "m60_41_40_23", "m60_41_40_10"].map(|name| WorldMapSource::Crater.has(name));
    assert_eq!(of_crater, [true, false, false]);
}

#[test]
fn pixels_are_read_and_written_as_in_c_sharp() {
    for name in NAMES {
        let data = info(name);
        assert!(InfoTile::read(name, &data).unwrap().write().unwrap() == data, "{name}");
    }
    for case in cases()["pixels"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let tile = InfoTile::read(name, &info(name)).unwrap();
        let (x, y) = (case["x"].as_u64().unwrap() as usize, case["y"].as_u64().unwrap() as usize);
        let values = Layer::ALL.map(|layer| tile.get(layer, x, y));
        assert_eq!(json!(values), case["values"], "{name}");
        let of_layer = Layer::ALL.map(|layer| tile.values(layer).map(|values| values[y * 256 + x]));
        assert_eq!(of_layer, values, "{name}");
    }
}

#[test]
fn strokes_and_fills_change_what_they_do_in_c_sharp() {
    let world = elden_ring();
    assert_eq!(world.state()["isOpen"], false);
    world.call("map/map-info/open", json!(null)).unwrap();
    let state = world.state();
    let tiles = state["tiles"].as_array().unwrap();
    assert_eq!((tiles.len(), &state["unsaved"], &state["failed"]), (4, &json!(0), &json!(0)));
    let errors: Vec<_> = tiles.iter().filter(|tile| tile["hasErrors"] == true).map(|tile| &tile["name"]).collect();
    assert_eq!(errors, ["m60_08_11_02", "m60_09_11_02"]);
    assert_eq!((&tiles[0]["x"], &tiles[0]["y"], &tiles[0]["size"]), (&json!(1024.0), &json!(5376.0), &json!(1024.0)));

    let cases = cases();
    let mut before: BTreeMap<_, _> = NAMES.iter().map(|name| (name.to_string(), info(name))).collect();
    for (number, step) in cases["steps"].as_array().unwrap().iter().enumerate() {
        let mut args = json!({ "area": "m60", "layer": step["layer"], "value": step["value"] });
        let change = step["change"].as_object().unwrap().clone();
        let name = if change.contains_key("points") { "map/map-info/paint" } else { "map/map-info/fill" };
        args.as_object_mut().unwrap().extend(change);
        let is_same = before.iter().all(|(name, data)| step["after"][name] == json!(hash(data)));
        world.call(name, args).unwrap();
        assert_eq!(world.state()["unsaved"] == 0, is_same, "{number}");
        if !is_same {
            // Back and forth, which has to end at the same pixels
            world.undo("edit/undo");
            assert_eq!(world.state()["unsaved"], 0, "{number}");
            world.undo("edit/redo");
        }
        world.call("map/map-info/save", json!(null)).unwrap();
        assert_eq!(world.state()["unsaved"], 0, "{number}");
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
    world.call("map/map-info/open", json!(null)).unwrap();
    let of = json!({ "area": "m60", "layer": "Weather" });
    let palette = world.call("map/map-info/palette", of).unwrap();
    let ids: Vec<_> = palette.as_array().unwrap().iter().map(|entry| entry["id"].clone()).collect();
    assert_eq!(ids, [0, 1, 2]);
    let fields = json!(["weatherLogId = 20"]);
    assert_eq!(palette[0], json!({ "id": 0, "name": "Rain", "color": [40, 90, 220], "fields": fields }));
    let find = |search: &str| {
        let args = json!({ "area": "m60", "layer": "Weather", "search": search, "exact": false });
        world.call("map/map-info/find", args).unwrap()
    };
    assert_eq!([find("rain"), find("1"), find("x")], [json!([0]), json!([1]), json!([])]);
    let of = json!({ "area": "m61", "layer": "Mimicry" });
    assert_eq!(world.call("map/map-info/palette", of).unwrap(), json!([]));
    assert_eq!(world.state()["layers"][3]["param"], "MimicryEstablishmentTexParam");

    let spot = world.at("m60", 2304 + 5, -2816 + 250);
    assert_eq!(spot["layers"][2]["value"], json!(0), "{spot}");
    assert!(spot["layers"][2]["text"].as_str().unwrap().contains("0 Rain"), "{spot}");
    assert_eq!(spot["layers"][3]["value"], json!(null), "{spot}");
    assert_eq!(world.at("m60", 0, 0)["layers"], json!([]));
}

#[test]
fn reload_drops_what_is_unsaved() {
    let world = elden_ring();
    world.call("map/map-info/open", json!(null)).unwrap();
    let fill = json!({ "area": "m60", "layer": "Weather", "value": 200, "x": 2310, "y": -2540 });
    world.call("map/map-info/fill", fill).unwrap();
    assert_eq!(world.at("m60", 2310, -2540)["layers"][2]["value"], 200);
    let stamp = |state: Value| state["tiles"][2]["stamp"].clone();
    let old = stamp(world.state());
    let pixels = world.bytes("map/map-info/pixels", json!({ "stamp": old, "layer": "Weather" })).unwrap();
    assert_eq!((pixels.len(), pixels[20 * 256 + 6]), (65536, 200));

    world.call("map/map-info/reload", json!(null)).unwrap();
    assert_eq!(world.state()["unsaved"], 0);
    assert_ne!(world.at("m60", 2310, -2540)["layers"][2]["value"], 200);
    assert!(world.bytes("map/map-info/pixels", json!({ "stamp": old, "layer": "Weather" })).is_err());
    let steps = world.call("edit/steps", json!({ "editor": "map", "view": u32::MAX })).unwrap();
    assert_eq!(steps["undo"], json!([]));
}

#[test]
fn elden_ring_shows_the_squares_with_all_fragments() {
    let world = World::with(ProjectType::ER, &menu(), &[("WeatherLotTexParam", weather())], ed_maptools::register);
    let sources = world.call("map/world-map/sources", json!(null)).unwrap();
    assert_eq!(sources[1]["area"], "m61");
    let image = |source: &str| {
        let args = json!({ "source": source, "underground": true });
        world.call("map/world-map/image", args).unwrap()
    };
    let map = image("LandsBetween");
    assert_eq!((&map["image"], &map["size"], &map["hasUnderground"]), (&json!("M00"), &json!(10496.0), &json!(false)));
    let levels = map["levels"].as_array().unwrap();
    let level = |level: &Value| {
        (level["topRow"].as_u64().unwrap(), level["cells"].as_array().unwrap().len(), level["cells"][0].clone())
    };
    let levels: Vec<_> = levels.iter().map(level).collect();
    assert_eq!(levels, [(40, 145, json!([0, 0])), (30, 100, json!([10, 10])), (8, 81, json!([0, 0]))]);
    assert_eq!(image("ShadowOfTheErdtree")["levels"][2]["cells"], json!([[4, 4]]));

    let picture = |x: u32| world.bytes("map/world-map/picture", json!({ "image": "M00", "level": 0, "x": x, "y": x }));
    let square = picture(0).unwrap();
    assert_eq!(square.len(), 8 + 256 * 256 * 4);
    // The variants with one and with two others: only the first has no fragment that isn't on the map
    assert_eq!((&square[..8], &square[8..12]), (&[0, 1, 0, 0, 0, 1, 0, 0][..], &[0, 255, 0, 255][..]));
    assert!(picture(1).is_err());

    let maps = world.call("map/world-map/tiles", json!({ "source": "LandsBetween" })).unwrap();
    let find = |name: &str| maps.as_array().unwrap().iter().find(|map| map["name"] == name).cloned();
    let first = find("m60_44_50_00").unwrap();
    assert_eq!((&first["x"], &first["y"], &first["size"]), (&json!(4096.0), &json!(3584.0), &json!(256.0)));
    assert_eq!((&first["kind"], &first["isOfSource"]), (&json!("Small"), &json!(true)));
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
    let image = |source: &str, underground: bool| {
        world.call("map/world-map/image", json!({ "source": source, "underground": underground })).unwrap()
    };
    let color = |image: &Value, x: u32| {
        let args = json!({ "image": image["image"], "level": 0, "x": x, "y": 0 });
        world.bytes("map/world-map/picture", args).unwrap()[8..12].to_vec()
    };
    let (above, below) = (image("Limveld", false), image("Limveld", true));
    assert_eq!(
        (&above["hasUnderground"], &above["size"], &below["image"]),
        (&json!(true), &json!(1536.0), &json!("M00_B1"))
    );
    assert_eq!(color(&above, 0), red);
    assert_eq!([color(&below, 0), color(&below, 1)], [blue, green]);
    let crater = image("Crater", true);
    assert_eq!((&crater["hasUnderground"], &crater["levels"][1]["cells"]), (&json!(false), &json!([[2, 1]])));
    assert_eq!(world.call("map/world-map/sources", json!(null)).unwrap().as_array().unwrap().len(), 6);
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

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-maptools/world_map", ed_maptools::world_map::register);
}
