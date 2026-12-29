//! Derived from the C# MapSceneDressing fixtures for collision, edge markers and fog.
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use base64::prelude::{Engine, BASE64_STANDARD};
use ed_preview::edges::{markers, segment, Style};
use sb_contract::ProjectType;
use sb_havok::{HavokDocument, HavokProfile};
use sb_io::{Matrix4x4, SoulsFile, Vector3, Vector4};
use sb_mapfiles::{Edge, NoJumpWall, Wall};
use sb_render::debug_primitives::Marker;
use sb_settings::{Settings, ViewportSettings};
use sb_viewport::Ray;
use serde::de::DeserializeOwned;
use serde::Deserialize;

use super::{
    lighting::{Bank, Options, Parameters},
    walls::Geometry,
};
use crate::common::World;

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
    let geometry = Geometry::of(&document).unwrap().unwrap();
    assert_eq!(case.keys.len() * 3, case.corners.len());
    for (key, corners) in case.keys.iter().zip(case.corners.chunks(3)) {
        let ours = geometry.triangle(*key).unwrap().map(|corner| [corner.x, corner.y, corner.z]).concat();
        close(&ours, &corners.concat(), 1e-5, &format!("triangle {key}"));
    }

    let decode = |text: &str| BASE64_STANDARD.decode(text).unwrap();
    let wall = Wall::from_bytes(&decode(&case.wall)).unwrap();
    let no_jump = NoJumpWall::from_bytes(&decode(&case.no_jump)).unwrap();
    let cells = geometry.cells(Some(&wall), Some(&no_jump));
    for (ours, theirs) in [cells.walls, cells.other_collision_walls, cells.none, cells.no_jump].iter().zip(&case.cells)
    {
        assert_eq!(ours.len(), theirs.len());
        assert!(!ours.is_empty());
        for (ours, theirs) in ours.iter().zip(theirs) {
            close(&ours.map(|corner| [corner.x, corner.y, corner.z]).concat(), theirs, 1e-5, "a cell");
        }
    }

    let mut hits = 0;
    for ray in &case.rays {
        let found = geometry.ray_cast(Ray::new(vector(ray.origin), vector(ray.direction)));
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
    let style = Style::from(&ViewportSettings::default());
    let found = markers(&edge, Some(case.selected));
    assert_eq!(found.len(), case.markers.len());
    for (ours, theirs) in found.iter().zip(&case.markers) {
        let what = format!("{:?} of entry {}", ours.kind, ours.entry);
        assert_eq!(what, format!("{} of entry {}", theirs.kind, theirs.entry));
        assert_eq!(ours.selected, theirs.selected);
        let ([Marker::Edge { color, on_top, .. }, Marker::EdgeFill { color: fill, .. }], place) =
            style.pieces(*ours, false)
        else {
            panic!("Unexpected markers for {what}");
        };
        assert_eq!(on_top, theirs.selected);
        assert_eq!(color, fill);
        assert_eq!(color.map(f32::from), theirs.color, "{what}");
        close(&numbers(&place), &theirs.place, 1e-5, &what);
    }
    assert_eq!(markers(&edge, None).iter().filter(|marker| marker.selected).count(), 0);
    // A cylinder reaches from its end to its start
    let place = segment(Vector3::new(1.0, 2.0, 3.0), Vector3::new(1.0, -4.0, 3.0), 0.5);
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
    let world = World::new(ProjectType::ER, &files.collect::<Vec<_>>(), &[]);
    let mut bank = world
        .host
        .read_project(world.id, |project| Bank::new(project.parts.get()?, &project.shared.get::<Settings>()))
        .unwrap();
    let params = Parameters::default();
    for (number, case) in read::<Vec<FogCase>>("fog.json").iter().enumerate() {
        let options = Options {
            enabled: case.lighting,
            file: case.file.clone(),
            weather: case.weather,
            outdoor: case.outdoor,
            hours: case.hours,
        };
        let area = params.area(&case.map).unwrap();
        let settings = bank.fog(&area, &BTreeSet::from([case.id]), &options);
        let s = &settings[&case.id];
        let ours = [
            s.near_fade_min_distance,
            s.near_fade_max_distance,
            s.far_fade_min_distance,
            s.far_fade_max_distance,
            s.edge_fade_distance,
            s.edge_fade_exponent,
            s.height_fall_off,
            s.fade_distance_for_height_map,
            s.max_injecting_depth,
            s.max_sample_count as f32,
            s.stepping_distance,
            s.suspended_transmittance,
            f32::from(u8::from(s.light_overwrite)),
            s.octave_num_perlin_noise as f32,
            s.color_map_texture_intensity,
            s.color_map_texture_uv_tiling.x,
            s.color_map_texture_uv_tiling.y,
            s.density_intensity,
            s.perlin_noise_frequency,
            s.perlin_noise_lacunarity,
            s.perlin_noise_gain,
            s.perlin_noise_offset,
            s.scroll_speed.x,
            s.scroll_speed.y,
            s.scroll_speed.z,
            s.scroll_detail_scale,
        ];
        let what = format!("case {number}");
        close(&ours, &case.found, 1e-5, &what);
        let angle = s.directional_light_angle;
        close(&[angle.x, angle.y], &case.angle, 1e-5, &what);
        for (Vector4 { x, y, z, w }, theirs) in
            [s.directional_light_color, s.directional_light_opposite_color, s.ambient_color]
                .into_iter()
                .zip(&case.colors)
        {
            close(&[x, y, z, w], theirs, 1e-5, &what);
        }
    }
}

#[test]
fn fog_area_names_follow_map_and_world_tile_conventions() {
    let params = Parameters::default();
    assert_eq!(params.area("m10_01_00_00").as_deref(), Some("m10_01"));
    assert_eq!(params.area("m61_40_36_00").as_deref(), Some("m61_00"));
    assert_eq!(params.area("m10_xx_00_00").as_deref(), Some("m10_xx"));
    assert_eq!(params.area("m10"), None);
}
