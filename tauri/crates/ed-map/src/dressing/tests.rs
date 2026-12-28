//! Compared with the C# (`parity-app/Generators/MapSceneDressing.cs`)

use std::fs;
use std::path::PathBuf;

use base64::prelude::{Engine, BASE64_STANDARD};
use sb_contract::ProjectType;
use sb_havok::{HavokDocument, HavokProfile};
use sb_io::{Matrix4x4, SoulsFile, Vector2, Vector3, Vector4};
use sb_mapfiles::grass::{Face, Grass, Vertex};
use sb_mapfiles::{Edge, NoJumpWall, Wall};
use sb_settings::ViewportSettings;
use sb_viewport::Ray;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;

use super::edges::{edge_markers, segment};
use super::fog::{texture_binder, MapFog};
use super::gparams::{area, StoredGparams};
use super::grass::{layers, scatter, GrassType};
use super::walls::{wall_cells, WallGeometry};

use crate::common::{add, msb, World};
use crate::session::{load_map, LoadOptions};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dressing").join(name)
}

fn read<T: DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&fs::read(fixture(name)).unwrap()).unwrap()
}

fn vector([x, y, z]: [f32; 3]) -> Vector3 {
    Vector3::new(x, y, z)
}

fn numbers(matrix: &Matrix4x4) -> [f32; 16] {
    let rows = matrix.rows().map(|Vector4 { x, y, z, w }| [x, y, z, w]);
    rows.concat().try_into().unwrap()
}

#[track_caller]
fn close(ours: &[f32], theirs: &[f32], within: f32, what: &str) {
    assert_eq!(ours.len(), theirs.len(), "{what}");
    for (a, b) in ours.iter().zip(theirs) {
        assert!((a - b).abs() <= within * b.abs().max(1.0), "{what}: {ours:?} for {theirs:?}");
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct GrassCase {
    points: Vec<[f32; 3]>,
    densities: Vec<[f32; 6]>,
    faces: Vec<[i32; 3]>,
    normals: Vec<[f32; 3]>,
    r#type: [f32; 11],
    slot: usize,
    density: f32,
    seed: i32,
    places: Vec<[f32; 16]>,
}

impl GrassCase {
    fn grass(&self) -> Grass {
        let vertex = |(point, densities): (&[f32; 3], &[f32; 6])| Vertex {
            position: vector(*point),
            grass_densities: *densities,
        };
        let face = |(corners, normal): (&[i32; 3], &[f32; 3])| Face {
            vertex_index_a: corners[0],
            vertex_index_b: corners[1],
            vertex_index_c: corners[2],
            normal: vector(*normal),
        };
        Grass {
            vertices: self.points.iter().zip(&self.densities).map(vertex).collect(),
            faces: self.faces.iter().zip(&self.normals).map(face).collect(),
            ..Grass::default()
        }
    }

    fn kind(&self) -> GrassType {
        let t = self.r#type;
        GrassType {
            model: "AEG001_001".to_owned(),
            base_density: t[0],
            normal_influence: t[1],
            inclination_max: t[2],
            inclination_jitter: t[3],
            scale_base: [t[4], t[5]],
            scale_height: [t[6], t[7]],
            orientation_angle: t[8],
            orientation_range: t[9],
            spacing: t[10],
        }
    }
}

#[test]
fn grass_grows_where_it_does_in_csharp() {
    let cases: Vec<GrassCase> = read("grass.json");
    let mut plants = 0;
    for (number, case) in cases.iter().enumerate() {
        let places = scatter(&case.grass(), case.slot, &case.kind(), case.density, case.seed);
        assert_eq!(places.len(), case.places.len(), "case {number}");
        for (ours, theirs) in places.iter().zip(&case.places) {
            close(&numbers(ours), theirs, 1e-5, &format!("case {number}"));
        }
        plants += places.len();
    }
    assert!(plants > 200, "{plants}");
}

#[test]
fn each_kind_of_grass_is_a_layer_of_its_own() {
    let mut case: GrassCase = read::<Vec<GrassCase>>("grass.json").remove(0);
    case.densities.fill([1.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
    let (grass, kind) = (case.grass(), case.kind());
    let other = GrassType { model: "AEG002_002".to_owned(), ..kind.clone() };
    let kinds = [Some(kind.clone()), Some(kind.clone()), Some(other.clone()), None, None, None];
    let made = layers(&grass, &kinds, 1.0, 5);
    let models: Vec<_> = made.iter().map(|layer| layer.model.as_str()).collect();
    assert_eq!(models, ["AEG001_001", "AEG002_002"]);
    // They don't grow in the same places
    assert_eq!(made[1].places[..], scatter(&grass, 2, &other, 1.0, 7)[..]);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WallCase {
    wall: String,
    no_jump: String,
    keys: Vec<u32>,
    corners: Vec<[f32; 3]>,
    cells: [Vec<[f32; 9]>; 4],
    rays: Vec<RayCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RayCase {
    origin: [f32; 3],
    direction: [f32; 3],
    key: Option<u32>,
    distance: f32,
}

#[test]
fn walls_are_those_of_csharp() {
    let case: WallCase = read("walls.json");
    let shapes = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sb-collision/tests/fixtures/shapes");
    let bytes = fs::read(shapes.join("sdt.hkx")).unwrap();
    let document = HavokDocument::read(&bytes, HavokProfile::from_game("SDT").unwrap(), None).unwrap();
    let geometry = WallGeometry::read(&document).unwrap().unwrap();
    for (key, corners) in case.keys.iter().zip(case.corners.chunks(3)) {
        let ours = geometry.triangle(*key).unwrap().map(|corner| [corner.x, corner.y, corner.z]).concat();
        close(&ours, &corners.concat(), 1e-5, &format!("triangle {key}"));
    }

    let decode = |text: &str| BASE64_STANDARD.decode(text).unwrap();
    let wall = Wall::from_bytes(&decode(&case.wall)).unwrap();
    let no_jump = NoJumpWall::from_bytes(&decode(&case.no_jump)).unwrap();
    let cells = wall_cells(Some(&wall), Some(&no_jump), &geometry);
    for (ours, theirs) in [cells.walls, cells.of_others, cells.none, cells.no_jump].iter().zip(&case.cells) {
        assert_eq!(ours.len(), theirs.len());
        assert!(!ours.is_empty());
        for (ours, theirs) in ours.iter().zip(theirs) {
            close(&ours.map(|corner| [corner.x, corner.y, corner.z]).concat(), theirs, 1e-5, "a cell");
        }
    }

    let mut hits = 0;
    for ray in &case.rays {
        let found = geometry.ray_cast(&Ray::new(vector(ray.origin), vector(ray.direction)));
        // Two triangles can meet where it hits
        assert_eq!(found.is_some(), ray.key.is_some());
        if let Some((_, distance)) = found {
            close(&[distance], &[ray.distance], 1e-4, "a ray");
            hits += 1;
        }
    }
    assert!(hits > 5 && hits < case.rays.len(), "{hits}");
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EdgeCase {
    file: String,
    selected: usize,
    markers: Vec<MarkerCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct MarkerCase {
    kind: String,
    entry: usize,
    selected: bool,
    color: [f32; 3],
    place: [f32; 16],
}

#[test]
fn ledges_are_drawn_as_in_csharp() {
    let case: EdgeCase = read("edges.json");
    let edge = Edge::from_bytes(&BASE64_STANDARD.decode(case.file).unwrap()).unwrap();
    let settings = ViewportSettings::default();
    let markers = edge_markers(&edge, Some(case.selected));
    assert_eq!(markers.len(), case.markers.len());
    for (ours, theirs) in markers.iter().zip(&case.markers) {
        let what = format!("{:?} of entry {}", ours.kind, ours.entry);
        assert_eq!(what, format!("{} of entry {}", theirs.kind, theirs.entry));
        assert_eq!(ours.is_selected, theirs.selected);
        assert_eq!(ours.color(&settings).map(f32::from), theirs.color, "{what}");
        close(&numbers(&ours.place(&settings)), &theirs.place, 1e-5, &what);
    }
    assert_eq!(edge_markers(&edge, None).iter().filter(|marker| marker.is_selected).count(), 0);
    // A cylinder reaches from its end to its start
    let place = segment([Vector3::new(1.0, 2.0, 3.0), Vector3::new(1.0, -4.0, 3.0)], 0.5);
    assert_eq!(Vector3::ZERO.transform(&place), Vector3::new(1.0, -4.0, 3.0));
    assert_eq!(Vector3::UNIT_Y.transform(&place), Vector3::new(1.0, 2.0, 3.0));
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FogCase {
    lighting: bool,
    file: String,
    weather: i32,
    outdoor: bool,
    hours: f32,
    map: String,
    id: i32,
    found: Vec<f32>,
    angle: [f32; 2],
    colors: [[f32; 4]; 3],
}

#[test]
fn fog_is_that_of_the_same_files_as_in_csharp() {
    let files: Vec<_> = fs::read_dir(fixture("gparams")).unwrap().map(|file| file.unwrap().path()).collect();
    let files = files.iter().map(|path| {
        let name = path.file_name().unwrap().to_str().unwrap();
        (format!("param/drawparam/{name}.dcx"), fs::read(path).unwrap())
    });
    let world = World::with(ProjectType::ER, &files.collect::<Vec<_>>(), &[], |_| {});
    let stored = StoredGparams::default();
    for (number, case) in read::<Vec<FogCase>>("fog.json").iter().enumerate() {
        let settings = ViewportSettings {
            Viewport_Map_Lighting: case.lighting,
            Viewport_Map_Lighting_File: case.file.clone(),
            Viewport_Map_Lighting_Weather: case.weather,
            Viewport_Map_Lighting_Weather_Outdoor: case.outdoor,
            Viewport_Map_Lighting_Hours: case.hours,
            ..Default::default()
        };
        let read = |project: &_| Ok(MapFog::of(project, &stored, &case.map, &settings)?.unwrap().settings(case.id));
        let s = world.host.read_project(world.id, read).unwrap();
        let ours = [
            s.near_fade[0],
            s.near_fade[1],
            s.far_fade[0],
            s.far_fade[1],
            s.edge_fade_distance,
            s.edge_fade_exponent,
            s.height_fall_off,
            s.height_map_fade_distance,
            s.max_injecting_depth,
            s.max_sample_count as f32,
            s.stepping_distance,
            s.suspended_transmittance,
            f32::from(u8::from(s.light_angle.is_some())),
            s.noise_octaves as f32,
            s.color_map_intensity,
            s.color_map_tiling.x,
            s.color_map_tiling.y,
            s.density,
            s.noise_frequency,
            s.noise_lacunarity,
            s.noise_gain,
            s.noise_offset,
            s.scroll_speed.x,
            s.scroll_speed.y,
            s.scroll_speed.z,
            s.scroll_detail_scale,
        ];
        let what = format!("case {number}");
        close(&ours, &case.found, 1e-5, &what);
        if let Some(Vector2 { x, y }) = s.light_angle {
            close(&[x, y], &case.angle, 1e-5, &what);
        }
        for (Vector4 { x, y, z, w }, theirs) in
            [s.light_color, s.opposite_color, s.ambient_color].into_iter().zip(&case.colors)
        {
            close(&[x, y, z, w], theirs, 1e-5, &what);
        }
    }
}

#[test]
fn maps_and_textures_name_other_files() {
    let world = World::with(ProjectType::ER, &[], &[], |_| {});
    let area = |map: &str| world.host.read_project(world.id, |project| Ok(area(project, map))).unwrap();
    assert_eq!(area("m10_01_00_00").as_deref(), Some("m10_01"));
    assert_eq!(area("m61_40_36_00").as_deref(), Some("m61_00"));
    assert_eq!(area("m10_xx_00_00").as_deref(), Some("m10_xx"));
    assert_eq!(area("m10"), None);
    assert_eq!(texture_binder("AET822_009_1m").as_deref(), Some("aet822_009"));
    assert_eq!(texture_binder("AET822"), None);
}

#[test]
fn regions_are_shown_by_their_type() {
    let mut map = sb_maps::read::MapFile::new(ProjectType::SDT).unwrap();
    for (kind, name) in [("SFX", "A"), ("SFX", "B"), ("EnvironmentMapEffectBox", "C")] {
        add(map.regions_mut(), kind, name, vec![]);
    }
    let world = World::with(ProjectType::SDT, &[msb("m10_00_00_00", &map)], &[], |_| {});
    let options = LoadOptions { select: true, at_once: true };
    world.host.edit_project(world.id, |project| load_map(project, 0, "m10_00_00_00", options)).unwrap();
    let tasks = world.host.shared.tasks();
    while let Some(task) = tasks.list().into_iter().find(|task| task.command == "map/load-file") {
        tasks.wait(task.id).unwrap();
    }
    let types = || world.call("map/regions/types", json!({ "view": 0 })).unwrap();
    let show = |r#type: Option<&str>, is_visible: bool| {
        world.call("map/regions/show", json!({ "view": 0, "type": r#type, "isVisible": is_visible })).unwrap()
    };
    let row =
        |r#type: &str, name: &str, is_visible: bool| json!({ "type": r#type, "name": name, "isVisible": is_visible });
    let effect = "Environment Map Effect";
    assert_eq!(types(), json!([row("EnvironmentMapEffectBox", effect, true), row("SFX", "SFX", true)]));
    show(Some("SFX"), false);
    assert_eq!(types(), json!([row("EnvironmentMapEffectBox", effect, true), row("SFX", "SFX", false)]));
    show(None, false);
    assert_eq!(types(), json!([row("EnvironmentMapEffectBox", effect, false), row("SFX", "SFX", false)]));
    show(None, true);
    assert_eq!(types(), json!([row("EnvironmentMapEffectBox", effect, true), row("SFX", "SFX", true)]));
}

#[test]
fn bindings_are_current() {
    sb_contract::assert_bindings("ed-map/dressing", super::register);
}
