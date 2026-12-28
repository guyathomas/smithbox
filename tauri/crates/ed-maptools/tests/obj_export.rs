//! The export of map parts to an OBJ: its text beside that of C#, and whole exports of a made-up project.

#[path = "../../ed-map/tests/common/mod.rs"]
mod common;

use std::fs;
use std::path::Path;

use common::*;
use ed_map::session::MapSession;
use ed_maptools::obj_export::{mtl_text, ObjText, Placed};
use sb_assets::flver::flver2::{Flver2, Texture as MaterialTexture};
use sb_assets::tpf::{Texture, Tpf};
use sb_containers::binder::FileFlags;
use sb_containers::{write_file, BinderFile, Bnd4, DcxType};
use sb_contract::*;
use sb_fields::Value as Field;
use sb_io::{Matrix4x4, Reader, SoulsFile, Vector3, Vector4};
use sb_maps::read::MapFile;
use sb_render::flver_materials::MaterialTexture as Slot;
use sb_settings::settings::MapExtractionTextureFormat;
use sb_settings::Settings;
use serde::Deserialize;
use serde_json::{json, Value};

const MODEL: &[u8] = include_bytes!("fixtures/obj_export/model.flver");
const MAP: &str = "m10_00_00_00";

fn flver() -> Flver2 {
    Flver2::read_from(&mut Reader::new(false, MODEL)).unwrap()
}

#[derive(Deserialize)]
struct Fixture {
    placed: Vec<Part>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Part {
    name: String,
    world: [f32; 16],
}

#[derive(Deserialize)]
struct Case {
    game: String,
    flip: bool,
    mirror: bool,
    centre: [f32; 3],
    obj: String,
    mtl: String,
}

#[test]
fn the_text_is_that_of_c_sharp() {
    let fixture: Fixture = serde_json::from_str(include_str!("fixtures/obj_export/cases.json")).unwrap();
    let flver = flver();
    for case in fixture.cases {
        let [x, y, z] = case.centre;
        let to_file = Matrix4x4::from_translation(Vector3::new(-x, -y, -z))
            * Matrix4x4::from_scale(Vector3::new(if case.mirror { -1.0 } else { 1.0 }, 1.0, 1.0));
        let mut obj = ObjText::new("out.mtl", case.flip, case.game == "ER");
        for part in &fixture.placed {
            let row =
                |at: usize| Vector4::new(part.world[at], part.world[at + 1], part.world[at + 2], part.world[at + 3]);
            let world = Matrix4x4::from_rows([row(0), row(4), row(8), row(12)]);
            let model = ("aeg010_001", 0);
            obj.add(&Placed { name: &part.name, model, flver: &flver, transform: world * to_file }).unwrap();
        }
        let what = format!("{} {} {}", case.game, case.flip, case.mirror);
        for (line, (ours, theirs)) in obj.text.lines().zip(case.obj.lines()).enumerate() {
            assert_eq!(ours, theirs, "{what}, line {}", line + 1);
        }
        assert_eq!(obj.text, case.obj, "{what}");
        // By mesh, as in the fixture
        let mtl = mtl_text(&obj.materials, |material, slot| match (material.index, slot) {
            (0, Slot::Albedo(0)) => Some(("Textures/wall_a.png", false)),
            (0, Slot::Normal(0)) => Some(("Textures/wall__n.png", false)),
            (1, Slot::Albedo(0)) => Some(("Textures/glass_a.png", true)),
            (1, Slot::Specular(0)) => Some(("Textures/wall_a.png", false)),
            (1, Slot::Emissive) => Some(("Textures/glass_a.png", true)),
            _ => None,
        });
        assert_eq!(mtl, case.mtl, "{what}");
    }
}

/// One pixel of R8G8B8A8.
fn texture(name: &str, alpha: u8) -> Texture {
    let mut dds = vec![0; 132];
    dds[..4].copy_from_slice(b"DDS ");
    let numbers = [(4, 124), (8, 0x1007), (12, 1), (16, 1), (76, 32), (80, 0x41), (88, 32), (108, 0x1000)];
    let masks = [(92, 0xFF), (96, 0xFF00), (100, 0xFF_0000), (104, 0xFF00_0000_u32)];
    for (at, value) in numbers.into_iter().chain(masks) {
        dds[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    dds[131] = alpha;
    Texture { name: name.to_owned(), bytes: dds.into(), ..Default::default() }
}

fn tpf(textures: Vec<Texture>) -> Vec<u8> {
    write_file(&Tpf { textures, ..Default::default() }, DcxType::DcxZstd).unwrap()
}

/// A model with a texture of its own and one that another asset has.
fn model_file() -> Vec<u8> {
    let mut flver = flver();
    for (kind, path) in [("g_DiffuseTexture", "AET010_001_a.tif"), ("g_BumpmapTexture", "AET020_005_n.tif")] {
        let texture = MaterialTexture { param_name: kind.to_owned(), path: path.to_owned(), ..Default::default() };
        flver.materials[0].textures.push(texture);
    }
    let file =
        BinderFile::new(FileFlags::FLAG1, 0, Some("N:\\GR\\AEG010_001.flver".to_owned()), flver.to_bytes().unwrap());
    let binder = Bnd4 { version: "07D7R6".to_owned(), files: vec![file], ..Default::default() };
    write_file(&binder, DcxType::DcxZstd).unwrap()
}

fn files() -> Vec<(String, Vec<u8>)> {
    let mut map = MapFile::new(ProjectType::ER).unwrap();
    let text = |value: &str| Field::String(value.to_owned());
    let models =
        [("Asset", "AEG010_001", "asset"), ("Asset", "AEG099_999", "gone"), ("Collision", "h000100", "ground")];
    for (kind, model, name) in models {
        add(map.parts_mut(), kind, name, vec![("ModelName", text(model))]);
    }
    map.rebuild_models(MAP);
    vec![
        msb(MAP, &map),
        ("asset/aeg/aeg010/aeg010_001.geombnd.dcx".to_owned(), model_file()),
        ("asset/aet/aet010/aet010_001.tpf.dcx".to_owned(), tpf(vec![texture("AET010_001_a", 10)])),
        (
            "asset/aet/aet020/aet020_005.tpf.dcx".to_owned(),
            tpf(vec![texture("AET020_005_a", 0), texture("AET020_005_n", 255)]),
        ),
    ]
}

fn world() -> World {
    let world = World::with(ProjectType::ER, &files(), &[("NpcParam", vec![row(1, "", &[])])], ed_maptools::register);
    world.call("map/load-all", json!({ "view": 0, "maps": [MAP], "preferred": null })).unwrap();
    let find = || world.host.shared.tasks().list().into_iter().find(|task| task.command == "map/load-file");
    while let Some(task) = find() {
        let _ = world.host.shared.tasks().wait(task.id);
    }
    fs::create_dir_all(world.folder.join("out")).unwrap();
    let folder = world.folder.join("out").display().to_string();
    world.host.shared.update::<Settings, _>(|settings| {
        settings.map_editor.MapEditor_MapExtraction_OutputDirectory = folder;
        settings.map_editor.MapEditor_MapExtraction_FileName = "my map.obj".to_owned();
        settings.map_editor.MapEditor_MapExtraction_IncludeMaterialMaps = true;
        settings.map_editor.MapEditor_MapExtraction_CentreAtOrigin = true;
    });
    world
}

impl World {
    fn export(&self) -> Result<Value> {
        self.call("map/obj-export/run", json!({ "view": 0 }))
    }

    fn out(&self, name: &str) -> String {
        fs::read_to_string(self.folder.join("out").join(name)).unwrap()
    }

    fn set(&self, change: impl FnOnce(&mut sb_settings::MapEditorSettings)) {
        self.host.shared.update::<Settings, _>(|settings| change(&mut settings.map_editor));
    }
}

#[test]
fn a_selected_map_is_written_with_its_textures() {
    let world = world();
    let report = world.export().unwrap();
    let text = report["text"].as_str().unwrap();
    assert!(text.starts_with("Exported 1 objects and 2 textures to "), "{text}");
    assert!(text.ends_with("my_map.obj\n2 objects were skipped:"), "{text}");
    let notes: Vec<_> = report["notes"].as_array().unwrap().iter().map(|note| note.as_str().unwrap()).collect();
    assert_eq!(
        notes,
        [
            "Map Extraction skipped ground: it doesn't draw a FLVER model",
            "Map Extraction skipped gone: the file of its model isn't there",
        ]
    );
    let obj = world.out("my_map.obj");
    assert!(
        obj.starts_with("# Exported from the Smithbox Map Editor\nmtllib my_map.mtl\n\no asset\ng asset_0\n"),
        "{obj}"
    );
    assert!(obj.contains("usemtl aeg010_001_0_wall\n"));
    let mtl = world.out("my_map.mtl");
    let first = "newmtl aeg010_001_0_wall\nKd 1.0 1.0 1.0\nKs 0.0 0.0 0.0\nillum 2\nmap_Kd Textures/aet010_001_a.png\n\
        map_d Textures/aet010_001_a.png\nmap_Bump Textures/aet020_005_n.png\nnorm Textures/aet020_005_n.png\n\n";
    assert!(mtl.contains(first), "{mtl}");
    assert!(fs::read(world.folder.join("out/Textures/aet010_001_a.png")).unwrap().starts_with(b"\x89PNG"));
    // The middle of all of it is at the origin
    let places = obj.lines().filter_map(|line| line.strip_prefix("v "));
    let xs: Vec<f32> = places.map(|place| place.split(' ').next().unwrap().parse().unwrap()).collect();
    let (low, high) = xs.iter().fold((f32::MAX, f32::MIN), |(low, high), x| (low.min(*x), high.max(*x)));
    assert!((low + high).abs() < 1e-4, "{low} to {high}");
}

#[test]
fn textures_can_stay_as_they_are_or_be_left_out() {
    let world = world();
    world.set(|settings| {
        settings.MapEditor_MapExtraction_TextureFormat = MapExtractionTextureFormat::DDS;
        settings.MapEditor_MapExtraction_IncludeMaterialMaps = false;
    });
    world.export().unwrap();
    let dds = fs::read(world.folder.join("out/Textures/aet010_001_a.dds")).unwrap();
    assert_eq!(dds, *texture("", 10).bytes);
    assert!(!world.folder.join("out/Textures/aet020_005_n.dds").exists());
    // Nothing is decoded, so nothing is known of the alpha
    assert!(!world.out("my_map.mtl").contains("map_d"));

    world.set(|settings| settings.MapEditor_MapExtraction_IncludeTextures = false);
    assert_eq!(world.export().unwrap_err().code, ErrorCode::Conflict);
    let mut next = world.call("map/extract/selection", json!({"view":0})).unwrap();
    next["view"] = json!(0);
    next["replace"] = json!(true);
    world.call("map/extract/export", next).unwrap();
    assert!(!world.out("my_map.mtl").contains("Textures/"));
}

#[test]
fn both_routes_require_consent_and_never_replace_unrelated_files() {
    let world = world();
    let out = world.folder.join("out");
    fs::create_dir(out.join("Textures")).unwrap();
    fs::write(out.join("Textures/aet010_001_a.png"), b"existing").unwrap();
    fs::write(out.join("Textures/unrelated.png"), b"keep").unwrap();
    let mut request = world.call("map/extract/selection", json!({"view":0})).unwrap();
    request["view"] = json!(0);
    request["replace"] = json!(false);
    assert_eq!(world.export().unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(world.call("map/extract/export", request.clone()).unwrap_err().code, ErrorCode::Conflict);
    assert!(!out.join("my_map.obj").exists());
    assert!(!out.join("my_map.mtl").exists());
    assert_eq!(world.out("Textures/aet010_001_a.png"), "existing");
    request["replace"] = json!(true);
    let mut stale = request.clone();
    stale["objects"] = json!([]);
    assert_eq!(world.call("map/extract/export", stale).unwrap_err().code, ErrorCode::Conflict);
    world.set(|s| s.MapEditor_MapExtraction_FileName = "changed.obj".into());
    assert_eq!(world.call("map/extract/export", request.clone()).unwrap_err().code, ErrorCode::Conflict);
    world.set(|s| s.MapEditor_MapExtraction_FileName = "my map.obj".into());
    let result = world.call("map/extract/export", request).unwrap();
    assert_eq!(result["parts"], 1);
    assert_eq!(result["textures"], 2);
    assert!(out.join("my_map.obj").is_file());
    assert!(out.join("my_map.mtl").is_file());
    assert_eq!(world.out("Textures/unrelated.png"), "keep");
    assert_eq!(fs::read_dir(out).unwrap().count(), 3);
}

#[test]
fn it_says_what_is_missing() {
    let world = world();
    let ground = |project: &Project| {
        let map = project.parts.get::<MapSession>()?.find(MAP).unwrap();
        Ok(map.objects().iter().copied().find(|id| map.name_of(*id) == "ground").unwrap())
    };
    let ground = world.host.read_project(world.id, ground).unwrap();
    let select = |project: &mut Project| {
        ed_map::session::select(project, 0, &[ground], list::SelectMode::Replace)?;
        Ok(())
    };
    world.host.edit_project(world.id, select).unwrap();
    let error = world.export().unwrap_err();
    assert_eq!(
        (error.code, &*error.message),
        (ErrorCode::Refused, "Map Extraction: none of the selected objects has a loaded model.")
    );
    world.set(|settings| settings.MapEditor_MapExtraction_OutputDirectory = "/nowhere".to_owned());
    assert_eq!(world.export().unwrap_err().message, "Map Extraction: set an output folder that exists.");
}

/// It needs the files of a project: `UPDATE_FIXTURES=1`.
#[test]
fn the_project_of_the_browser_test() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/obj_export_project/project");
    for (path, data) in files() {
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
    sb_contract::bindings::assert_bindings("ed-maptools/obj_export", ed_maptools::obj_export::register);
}
