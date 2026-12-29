//! Compared with the C# (`parity-app/Generators/MapLighting.cs`)

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use ed_param::bank::{Bank, ParamBanks};
use sb_assets::tpf::{FloatStruct, Texture};
use sb_assets::Tpf;
use sb_containers::binder::{BinderFile, Bnd4, Bxf4, FileFlags};
use sb_contract::ProjectType;
use sb_fields::{FieldType, ObjectValue, Value};
use sb_io::{Matrix4x4, SoulsFile, Vector3, Vector4};
use sb_mapfiles::btpb::{Group, Probe};
use sb_mapfiles::IvInfo;
use sb_maps::read::MapFile;
use sb_render::scene_pipeline::{MapLighting, Record};
use sb_settings::ViewportSettings;
use serde::de::DeserializeOwned;
use serde::Deserialize;

use super::draw_params::{DrawParams, DrawRows, PartLighting, PartRows};
use super::gparams::rendered_fields;
use super::lightmaps::{area_of, AreaLightmaps, AtlasPlace, Lightmap, Piece};
use super::probes::ProbeGrid;
use super::volumes::{auto_exposure, volume_of, BakedVolumes, Bakes, Link, LoadedBake, VolumeBox};
use super::{lighting_map, MapLight};
use crate::common::{add, dds, msb, param, Row, World};
use crate::entities::Places;
use crate::lighting::files::StoredGparams;
use crate::session::{load_map, EntityKind, LoadOptions, MapSession};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lighting").join(name)
}

fn read<T: DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&fs::read(fixture(name)).unwrap()).unwrap()
}

#[track_caller]
fn close(ours: &[f32], theirs: &[f32], within: f32, what: &str) {
    assert_eq!(ours.len(), theirs.len(), "{what}");
    for (a, b) in ours.iter().zip(theirs) {
        assert!((a - b).abs() <= within * b.abs().max(1.0), "{what}: {ours:?} for {theirs:?}");
    }
}

/// All numbers in what something prints, by their path. Switches are 0 or 1, and vectors are one.
fn numbers(value: &impl Debug) -> BTreeMap<String, Vec<f32>> {
    let text = format!("{value:#?}");
    let (mut path, mut found) = (Vec::<&str>::new(), BTreeMap::<String, Vec<f32>>::new());
    for line in text.lines().skip(1).map(str::trim) {
        let Some((name, value)) = line.split_once(": ") else {
            // Something without a name in something else begins or ends
            if line.ends_with(['{', '(', '[']) {
                path.push("");
            } else if line.starts_with(['}', ')', ']']) {
                path.pop();
            }
            continue;
        };
        let number = match value.trim_end_matches(',') {
            "true" => 1.0,
            "false" => 0.0,
            opened if opened.ends_with(['{', '(', '[']) => {
                path.push(name);
                continue;
            }
            number => match number.parse() {
                Ok(number) => number,
                Err(_) => continue,
            },
        };
        let deeper = (!matches!(name, "x" | "y" | "z" | "w")).then_some(name);
        found.entry(path.iter().copied().chain(deeper).collect::<Vec<_>>().join(".")).or_default().push(number);
    }
    found
}

/// All numbers of the C#, and no others of ours but those of the cubes
#[track_caller]
fn same_light(ours: &MapLighting, theirs: &BTreeMap<String, String>, what: &str) {
    let ours = numbers(ours);
    let is_left = |name: &&String| {
        !theirs.contains_key(*name)
            && !["env.", "models.", "shadow.light_angle"].iter().any(|start| name.starts_with(start))
    };
    assert_eq!(ours.keys().filter(is_left).collect::<Vec<_>>(), Vec::<&String>::new(), "{what}");
    for (name, numbers) in theirs {
        let numbers: Vec<f32> = numbers.split(' ').map(|number| number.parse().unwrap()).collect();
        let ours = ours.get(name).unwrap_or_else(|| panic!("{what}: no {name}"));
        close(ours, &numbers, 1e-5, &format!("{what}: {name}"));
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LightCase {
    game: String,
    file: String,
    weather: i32,
    outdoor: bool,
    hours: f32,
    asked: Vec<[String; 2]>,
    chosen: String,
    overlays: Vec<String>,
    sources: BTreeMap<String, String>,
    scene: BTreeMap<String, String>,
    models: BTreeMap<String, String>,
}

fn load(world: &World, map: &str) {
    let options = LoadOptions { select: true, at_once: true };
    world.host.edit_project(world.id, |project| load_map(project, 0, map, options)).unwrap();
    let tasks = world.host.shared.tasks();
    while let Some(task) = tasks.list().into_iter().find(|task| task.command == "map/load-file") {
        tasks.wait(task.id).unwrap();
    }
}

/// With the files of a game
fn world(game: ProjectType) -> World {
    let files = fs::read_dir(fixture(&format!("{game:?}"))).unwrap().map(|file| {
        let path = file.unwrap().path();
        (format!("param/drawparam/{}", path.file_name().unwrap().to_str().unwrap()), fs::read(&path).unwrap())
    });
    World::with(game, &files.collect::<Vec<_>>(), &[], |_| {})
}

#[test]
fn a_map_is_lit_as_in_csharp() {
    let cases: Vec<LightCase> = read("gparams.json");
    for game in [ProjectType::ER, ProjectType::SDT, ProjectType::DS3, ProjectType::BB] {
        let (world, stored) = (world(game), StoredGparams::default());
        for case in cases.iter().filter(|case| case.game == format!("{game:?}")) {
            let what = format!("{game:?} at {}", case.hours);
            if !case.asked.is_empty() {
                let ours: Vec<_> = rendered_fields(game).into_iter().map(|(group, key)| [group, key]).collect();
                let mut theirs = case.asked.clone();
                theirs.sort();
                assert_eq!(ours, theirs, "{what}");
            }
            let settings = ViewportSettings {
                Viewport_Map_Lighting_File: case.file.clone(),
                Viewport_Map_Lighting_Weather: case.weather,
                Viewport_Map_Lighting_Weather_Outdoor: case.outdoor,
                Viewport_Map_Lighting_Hours: case.hours,
                ..Default::default()
            };
            let light = world.host.read_project(world.id, |project| {
                let model = project.parts.get()?;
                MapLight::of(project, "m10_00_00_00", &settings, |name| stored.get(model, name))
            });
            let light = light.unwrap().unwrap();
            assert_eq!((&light.file, &light.overlays), (&case.chosen, &case.overlays), "{what}");
            let sources = light.sources.iter().map(|(key, source)| ((*key).to_owned(), source.clone()));
            assert_eq!(sources.collect::<BTreeMap<_, _>>(), case.sources, "{what}");
            same_light(&light.lighting, &case.scene, &what);
            same_light(light.lighting.models.as_ref().unwrap(), &case.models, &what);
        }
    }
}

#[test]
fn the_first_map_with_a_gparam_lights_a_view() {
    let world = world(ProjectType::SDT);
    let of = |maps: &[&str], file: &str| {
        let settings = ViewportSettings { Viewport_Map_Lighting_File: file.to_owned(), ..Default::default() };
        let find = |project: &_| Ok(lighting_map(project, maps.iter().copied(), &settings)?.map(str::to_owned));
        world.host.read_project(world.id, find).unwrap()
    };
    assert_eq!(of(&["m96_13_00_00", "m95_12_00_00", "m10_00_00_00"], "").as_deref(), Some("m10_00_00_00"));
    assert_eq!(of(&["m96_13_00_00", "m95_12_00_00"], ""), None);
    assert_eq!(of(&["m96_13_00_00", "m95_12_00_00"], "m95_11_0000"), None);
    assert_eq!(of(&["m96_13_00_00", "m95_12_00_00"], "mapbase").as_deref(), Some("m95_12_00_00"));
    assert_eq!(of(&[], "mapbase"), None);
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DrawFixture {
    banks: BTreeMap<String, BTreeMap<i32, BTreeMap<String, f32>>>,
    cases: Vec<DrawCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct DrawCase {
    rows: [i32; 5],
    file: String,
    sources: BTreeMap<String, String>,
    scene: BTreeMap<String, String>,
    models: BTreeMap<String, String>,
    angle: Option<[f32; 2]>,
    textures: Vec<String>,
    env: Vec<f32>,
}

fn rows([light, tone_map, shadow, tone_correct, fog]: [i32; 5]) -> DrawRows {
    DrawRows { light, tone_map, shadow, tone_correct, fog }
}

/// With the params of the fixture for area m02
pub(crate) fn with_draw_params(world: &World) -> Vec<DrawCase> {
    let DrawFixture { banks, cases } = read("draw-params.json");
    let params = banks.into_iter().map(|(bank, rows)| {
        let name = format!("m02_{bank}");
        let row = |(id, values): (i32, BTreeMap<String, f32>)| Row {
            id,
            name: Box::leak(format!("Row {id}").into_boxed_str()),
            values: values.into_iter().map(|(field, value)| (&*field.leak(), value.to_string())).collect(),
        };
        (name.clone(), param(ProjectType::DES, &name, &rows.into_iter().map(row).collect::<Vec<_>>()))
    });
    let bank = Bank::of_params(params);
    let change = |project: &mut sb_contract::Project| {
        let mut banks = ParamBanks::default();
        banks.primary = bank;
        project.parts.insert(banks);
        Ok(())
    };
    world.host.edit_project(world.id, change).unwrap();
    cases
}

#[test]
fn draw_params_light_as_in_csharp() {
    let world = World::with(ProjectType::DES, &[], &[], |_| {});
    let cases = with_draw_params(&world);
    for case in cases {
        let what = format!("{:?}", case.rows);
        let resolve = |project: &_| Ok(DrawParams::of(project, "m02_00_00_00")?.unwrap().resolve(rows(case.rows)));
        let light = world.host.read_project(world.id, resolve).unwrap();
        assert_eq!(light.file, case.file, "{what}");
        let sources = light.sources.iter().map(|(key, source)| ((*key).to_owned(), source.clone()));
        assert_eq!(sources.collect::<BTreeMap<_, _>>(), case.sources, "{what}");
        same_light(&light.lighting, &case.scene, &what);
        same_light(light.lighting.models.as_ref().unwrap(), &case.models, &what);
        let angle = light.lighting.shadow.light_angle.map(|angle| [angle.x, angle.y]);
        assert_eq!(angle.is_some(), case.angle.is_some());
        close(&angle.unwrap_or_default(), &case.angle.unwrap_or_default(), 1e-5, &what);
        let env = &light.lighting.env;
        assert_eq!(env.is_enabled, !case.textures.is_empty(), "{what}");
        let textures = [&env.diffuse_texture].into_iter().chain(&env.specular_textures);
        assert_eq!(textures.flatten().collect::<Vec<_>>(), case.textures.iter().collect::<Vec<_>>(), "{what}");
        let colors = [env.diffuse_color, env.specular_color].map(|color| [color.x, color.y, color.z, color.w]).concat();
        close(&colors, &case.env, 1e-5, &what);
    }
}

#[test]
fn parts_name_the_rows_that_light_them() {
    const MAP: &str = "m02_00_00_00";
    let text = |text: &str| Value::String(text.to_owned());
    let mut map = MapFile::new(ProjectType::DES).unwrap();
    let pieces = [("m0000", 5, 0), ("m0001", 1, 2), ("m0002", 1, 0), ("m0003", 5, 2), ("m0004", 0, 1), ("m0005", 9, 9)];
    for (name, light, fog) in pieces {
        let values = vec![("ModelName", text(name)), ("LightID", Value::U8(light)), ("FogID", Value::U8(fog))];
        add(map.parts_mut(), "MapPiece", name, values);
    }
    add(map.parts_mut(), "Collision", "h0000", vec![("ModelName", text("h0000")), ("LightID", Value::U8(2))]);
    add(map.parts_mut(), "Object", "o0000", vec![("ModelName", text("o0000")), ("LightID", Value::U8(5))]);
    let ground = ("CollisionName", text("h0000"));
    add(map.parts_mut(), "Enemy", "c0000", vec![("ModelName", text("c0000")), ("LightID", Value::U8(1)), ground]);
    map.rebuild_models(MAP);
    let world = World::with(ProjectType::DES, &[msb(MAP, &map)], &[], |_| {});
    with_draw_params(&world);
    load(&world, MAP);
    let look = |project: &sb_contract::Project| {
        let map = project.parts.get::<MapSession>()?.maps().first().unwrap();
        let found = map.derived(PartRows::of);
        assert_eq!(found.most_used, rows([1, 0, 0, 0, 0]));
        let lights = found.parts.iter().map(|(id, rows)| (map.name_of(*id).into_owned(), rows.light));
        let lights: BTreeMap<_, _> = lights.collect();
        assert_eq!((lights["c0000"], lights["o0000"], lights["h0000"], lights["m0005"]), (2, 5, 2, 9));

        let params = DrawParams::of(project, MAP)?.unwrap();
        let chosen = ViewportSettings {
            Viewport_Map_DrawParam_Light_Row: 5,
            Viewport_Map_DrawParam_Fog_Row: 7,
            ..Default::default()
        };
        assert_eq!(params.chosen(found.most_used, &chosen), rows([5, 0, 0, 0, 0]));
        assert!(DrawParams::of(project, "m03_00_00_00")?.is_none());

        let PartLighting { sets, of_parts } = PartLighting::of(project, &[map], ("m02", 1))?;
        let set = |name: &str| {
            let (id, _) = found.parts.iter().find(|(id, _)| map.name_of(*id) == name).unwrap();
            of_parts.get(id).map(|set| sets[usize::from(*set) - 1].sun)
        };
        let sun = |light: i32| Some(params.resolve(rows([light, 0, 0, 0, 0])).lighting.sun);
        assert_eq!(sets.len(), 3);
        assert_eq!([set("m0000"), set("o0000")], [sun(5), sun(5)]);
        assert_eq!([set("h0000"), set("c0000"), set("m0004")], [sun(2), sun(2), sun(0)]);
        assert_eq!([set("m0001"), set("m0002"), set("m0005")], [None; 3]);
        Ok(())
    };
    world.host.read_project(world.id, look).unwrap();
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Volumes {
    regions: Vec<Region>,
    bakes: Vec<BakeCase>,
    probes: Vec<ProbeCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Region {
    game: String,
    name: String,
    is_box: bool,
    values: BTreeMap<String, i32>,
    volume: i32,
    source: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct BakeCase {
    game: String,
    #[serde(flatten)]
    settings: serde_json::Map<String, serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ProbeCase {
    counts: [i32; 3],
    origin: [f32; 3],
    spacing: [f32; 3],
    world: [f32; 16],
    color: [f32; 3],
    record: Vec<f32>,
    textures: [u32; 4],
}

/// The name of a region, whether it is a box, and the fields that it has
type RegionToMake<'a> = (&'a str, bool, Vec<(&'a str, Value)>);

/// The regions of all cases of a game, in a map
fn with_regions<R>(game: ProjectType, regions: &[RegionToMake], look: impl FnOnce(&Places, &[u32]) -> R) -> R {
    const MAP: &str = "m95_12_00_00";
    let kind = if game == ProjectType::ER { "EnvironmentMapEffectBox" } else { "EnvMapEffectBox" };
    let mut map = MapFile::new(game).unwrap();
    let list = map.regions_mut();
    let at = list.kinds().iter().position(|known| known.name == kind).unwrap();
    let ty = list.describe_kind(at).unwrap();
    let FieldType::AnyOf(_, shapes) = ty.field("Shape").unwrap().ty.required().clone() else { panic!() };
    for (number, (_, is_box, values)) in regions.iter().enumerate() {
        let shape = shapes.iter().find(|shape| shape.name.ends_with(if *is_box { "Box" } else { "Sphere" })).unwrap();
        let shape = Value::Object(Box::new(ObjectValue::new(shape.clone())));
        // Names are only once in a file
        let values = values.iter().cloned().chain([("Shape", shape)]).collect();
        add(map.regions_mut(), kind, &format!("Region {number}"), values);
    }
    let world = World::with(game, &[msb(MAP, &map)], &[], |_| {});
    load(&world, MAP);
    let name = |project: &mut sb_contract::Project| {
        let session = project.parts.get_mut::<MapSession>()?;
        let map = session.maps().first().unwrap();
        let (doc, ids) = (map.id(), map.of_kind(EntityKind::Region).map(|(id, _)| id).collect::<Vec<_>>());
        assert_eq!(ids.len(), regions.len());
        let mut map = session.edit(doc)?;
        for (id, (name, ..)) in ids.iter().zip(regions) {
            map.set(*id, &"Name".parse().unwrap(), Value::String((*name).to_owned()))?;
        }
        Ok(ids)
    };
    let ids = world.host.edit_project(world.id, name).unwrap();
    let look = |project: &sb_contract::Project| {
        let map = project.parts.get::<MapSession>()?.maps().first().unwrap();
        Ok(look(&Places::of(project, map), &ids))
    };
    world.host.read_project(world.id, look).unwrap()
}

fn integer(field: &str, value: i32) -> Value {
    match field {
        "UseIrradianceVolume" => Value::U8(value as u8),
        _ => Value::I16(value as i16),
    }
}

#[test]
fn regions_show_the_volumes_that_csharp_finds() {
    let Volumes { regions, .. } = read("volumes.json");
    for game in [ProjectType::ER, ProjectType::NR, ProjectType::AC6] {
        let of_game: Vec<_> = regions.iter().filter(|region| region.game == format!("{game:?}")).collect();
        let values = |region: &'_ Region| -> Vec<(&'static str, Value)> {
            let known = ["EnvMapNumber", "FixedEnvMapNumber", "UseIrradianceVolume"];
            known.into_iter().filter_map(|field| Some((field, integer(field, *region.values.get(field)?)))).collect()
        };
        let made: Vec<_> = of_game.iter().map(|region| (region.name.as_str(), region.is_box, values(region))).collect();
        with_regions(game, &made, |places, ids| {
            for (id, region) in ids.iter().zip(&of_game) {
                let link = match region.source.as_str() {
                    "Name" => Some(Link::Name),
                    "Property" => Some(Link::Property),
                    _ => None,
                };
                let theirs = link.map(|link| (region.volume, link));
                assert_eq!(volume_of(places, game, *id), theirs, "{game:?} {} {:?}", region.name, region.values);
            }
        });
    }
}

#[test]
fn bakes_follow_the_time_and_the_settings_as_in_csharp() {
    let Volumes { bakes, .. } = read("volumes.json");
    assert_eq!(bakes.len(), 120);
    for BakeCase { game, settings } in bakes {
        let number = |name: &str| settings[name].as_f64().unwrap() as f32;
        let whole = |name: &str| settings[name].as_i64().unwrap() as i32;
        let is_on = |name: &str| settings[name].as_bool().unwrap();
        let game = if game == "ER" { ProjectType::ER } else { ProjectType::AC6 };
        let ours = Bakes::of(
            game,
            &ViewportSettings {
                Viewport_Map_Lighting: is_on("Viewport_Map_Lighting"),
                Viewport_Map_Lighting_Follow_Bakes: is_on("Viewport_Map_Lighting_Follow_Bakes"),
                Viewport_Map_Lighting_Hours: number("Viewport_Map_Lighting_Hours"),
                Viewport_GI_Bake: whole("Viewport_GI_Bake"),
                Viewport_GI_Bake_Blend: is_on("Viewport_GI_Bake_Blend"),
                Viewport_GI_Blend_Bake: whole("Viewport_GI_Blend_Bake"),
                Viewport_GI_Blend_Ratio: number("Viewport_GI_Blend_Ratio"),
                ..Default::default()
            },
        );
        assert_eq!(ours.from as i32, whole("From"), "{settings:?}");
        assert_eq!(ours.to.map_or(-1, |(to, _)| to as i32), whole("To"), "{settings:?}");
        close(&[ours.to.map_or(0.0, |(_, amount)| amount)], &[number("Ratio")], 1e-5, "ratio");
    }
}

fn grid(counts: [i32; 3], origin: Vector3, spacing: [f32; 3], world: Matrix4x4, probes: Vec<Probe>) -> ProbeGrid {
    let ([unk10, unk14, unk18], [unk1c, unk20, unk24]) = (counts, spacing);
    let group = Group { unk10, unk14, unk18, unk1c, unk20, unk24, unk28: origin, probes, ..Default::default() };
    ProbeGrid::new(world, Arc::new(group)).unwrap()
}

#[test]
fn probes_are_given_to_the_shaders_as_in_csharp() {
    let Volumes { probes, .. } = read("volumes.json");
    for case in probes {
        let vector = |[x, y, z]: [f32; 3]| Vector3 { x, y, z };
        let rows = case.world.as_chunks::<4>().0.iter().map(|[x, y, z, w]| Vector4::new(*x, *y, *z, *w));
        let world = Matrix4x4::from(<[Vector4; 4]>::try_from(rows.collect::<Vec<_>>()).unwrap());
        let grid = grid(case.counts, vector(case.origin), case.spacing, world, vec![Probe::default()]);
        let record = grid.record(0, case.textures, vector(case.color)).unwrap();
        assert_eq!((record.bake0, record.bake1), (case.textures, case.textures));
        let bytes = record.to_bytes();
        let ours: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|bytes| f32::from_le_bytes(*bytes)).collect();
        close(&ours[..32], &case.record[..32], 1e-3, "record");
        close(&ours[40..48], &case.record[40..48], 1e-5, "light");
        close(&ours[52..60], &case.record[52..], 1e-5, "params");
    }
}

#[test]
fn probes_are_where_they_say() {
    let probe = |x: f32, y: f32, z: f32, light: i16| Probe {
        coefficients: std::array::from_fn(|at| 1024 * (at as i16 + 1)),
        light_mask: light,
        position: Vector3::new(x, y, z),
        ..Default::default()
    };
    // The third isn't in the grid
    let probes = vec![probe(14.1, 5.0, 3.9, 512), probe(10.0, 5.0, 1.0, 3000), probe(16.0, 5.0, 1.0, 1024)];
    let grid = grid([3, 1, 2], Vector3::new(10.0, 5.0, 1.0), [2.0, 1.0, 3.0], Matrix4x4::IDENTITY, probes);
    let textures = grid.textures();
    let texel = |texture: usize, at: usize| -> [f32; 4] {
        let bytes = textures[texture].level(0, 0);
        std::array::from_fn(|part| {
            half::f16::from_le_bytes([bytes[at * 8 + part * 2], bytes[at * 8 + part * 2 + 1]]).to_f32()
        })
    };
    assert_eq!(textures[0].size(), sb_render::wgpu::Extent3d { width: 3, height: 1, depth_or_array_layers: 2 });
    for (at, light) in [(5, 0.5), (0, 1.0)] {
        assert_eq!(texel(3, at), [1.0, 2.0, 3.0, light]);
        assert_eq!(
            [1, 2, 0].map(|texture| texel(texture, at)),
            [[4.0, 5.0, 6.0, 0.0], [7.0, 8.0, 9.0, 0.0], [10.0, 11.0, 12.0, 0.0]]
        );
    }
    assert_eq!([1, 2, 3, 4].map(|at| texel(3, at)), [[0.0; 4]; 4]);
    let empty = Group { unk10: 0, ..(*grid.group).clone() };
    assert!(ProbeGrid::new(Matrix4x4::IDENTITY, Arc::new(empty)).is_none());
    for invalid in [
        Group { unk10: i32::MAX, unk14: i32::MAX, unk18: i32::MAX, ..(*grid.group).clone() },
        Group { unk10: 65_537, unk14: 1, unk18: 1, ..(*grid.group).clone() },
        Group { unk10: 4096, unk14: 4096, unk18: 2, ..(*grid.group).clone() },
        Group { unk20: f32::INFINITY, ..(*grid.group).clone() },
        Group { unk28: Vector3::splat(f32::NAN), ..(*grid.group).clone() },
    ] {
        assert!(ProbeGrid::new(Matrix4x4::IDENTITY, Arc::new(invalid)).is_none());
    }
}

#[test]
fn a_box_has_the_light_of_its_volume() {
    let turned = Value::Vector3(Vector3::new(0.0, 90.0, 0.0));
    let place = Value::Vector3(Vector3::new(100.0, 10.0, -5.0));
    let of = |values: &[(&'static str, Value)]| {
        let usual = [("EnvMapNumber", Value::I16(4)), ("Position", place.clone()), ("Rotation", turned.clone())];
        usual.into_iter().chain(values.iter().cloned()).collect::<Vec<_>>()
    };
    let factors = [
        ("FadeDistance", Value::F32(0.5)),
        ("AmbientDiffuseIntensity", Value::F32(2.0)),
        ("AmbientSpecularIntensity", Value::F32(3.0)),
        ("Priority", Value::U8(9)),
    ];
    let regions = [("Volume_004", true, of(&factors)), ("Volume_004", false, of(&[]))];
    let lit = with_regions(ProjectType::ER, &regions, |places, ids| {
        assert_eq!(VolumeBox::of(places, ProjectType::ER, ids[1]), None);
        VolumeBox::of(places, ProjectType::ER, ids[0]).unwrap()
    });
    assert_eq!((lit.volume, lit.priority, lit.fade, lit.diffuse, lit.specular), (4, 9, 0.5, 2.0, 3.0));
    // 1 m wide in a new box
    let bake = |bake: u32| LoadedBake {
        bake,
        textures: [1, 2, 3, 4].map(|number| number + 10 * bake),
        voxels: [8, 4, 2],
        sh_luminance: Vector4::new(0.0, 0.0, 0.0, bake as f32),
    };
    let size = lit.world.decompose().scale;
    let at = |x: f32, y: f32, z: f32| Vector3::new(x, y, z).transform(&lit.world);
    let record = lit.record(&bake(1), Some((&bake(2), 0.25))).unwrap();
    let local = |point: Vector3| point.transform(&record.world_to_local);
    for (point, of_shader) in [(at(0.5, 1.0, -0.5), [1.0, 1.0, -1.0]), (at(-0.5, 0.0, 0.0), [-1.0, -1.0, 0.0])] {
        let Vector3 { x, y, z } = local(point);
        close(&[x, y, z], &of_shader, 1e-4, "corner");
    }
    assert_eq!((record.bake0, record.bake1), ([11, 12, 13, 14], [21, 22, 23, 24]));
    assert_eq!((record.sh_luminance0.w, record.sh_luminance1.w), (1.0, 2.0));
    assert_eq!(record.info, Vector4::new(4.0, 1.0, 2.0, 0.25));
    close(&[record.extents_fade.x, record.extents_fade.w], &[size.x / 2.0, 2.0], 1e-5, "size");
    assert_eq!(record.voxel_counts_scale, Vector4::new(8.0, 4.0, 2.0, 2.0));
    assert_eq!(record.params.x, 3.0);
    // Turned by a quarter, x goes along z
    let (min, max) = (record.bounds_min, record.bounds_max);
    close(&[min.x, min.y, min.z], &[100.0 - size.z / 2.0, 10.0, -5.0 - size.x / 2.0], 1e-4, "bounds");
    close(&[max.x, max.y, max.z], &[100.0 + size.z / 2.0, 10.0 + size.y, -5.0 + size.x / 2.0], 1e-4, "bounds");
    let alone = lit.record(&bake(1), None).unwrap();
    assert_eq!((alone.bake1, alone.info), ([11, 12, 13, 14], Vector4::new(4.0, 1.0, 1.0, 0.0)));

    assert_eq!(auto_exposure([0.0, -3.0].into_iter()), 1.0);
    assert_eq!(auto_exposure([1.0, 0.0, 3.0].into_iter()), 0.25);
}

#[test]
fn the_files_of_volumes_are_found_by_their_names() {
    const MAP: &str = "m95_12_00_00";
    let info = |light: f32| IvInfo { sh_luminance: Vector4::new(0.0, 0.0, 0.0, light), ..Default::default() };
    let names =
        ["m95_12_00_00_GIIV0004_01.ivInfo", "N:\\a\\b_giiv0012_00.ivinfo", "m95_GIIV004_01.ivinfo", "other.ivinfo"];
    let file = |(at, name): (i32, &str)| {
        BinderFile::new(FileFlags::FLAG1, at, Some(name.to_owned()), info(at as f32).to_bytes().unwrap())
    };
    let binder = Bnd4 { files: (1..).zip(names).map(file).collect(), ..Default::default() }.to_bytes().unwrap();
    let mut files = vec![(format!("map/m95/{MAP}/{MAP}_high.ivinfobnd.dcx"), binder)];
    for name in
        ["envmap_01_high_00", "envmap_01_high_01", "envmap_01_middle_00", "envmap_00_high_rem", "envmap_1_high_00"]
    {
        files.push((format!("map/m95/{MAP}/{MAP}_{name}.tpfbnd.dcx"), Vec::new()));
    }
    let world = World::new(ProjectType::ER, &files, &[]);
    let read = |project: &sb_contract::Project| Ok(BakedVolumes::read(project.parts.get()?, MAP));
    let found = world.host.read_project(world.id, read).unwrap();
    assert_eq!(found.infos.keys().copied().collect::<Vec<_>>(), [(4, 1), (12, 0)]);
    assert_eq!(found.infos[&(12, 0)].sh_luminance.w, 2.0);
    assert!(found.has(4) && found.has(12) && !found.has(1));
    assert_eq!(found.of_bake(0).collect::<Vec<_>>(), [12]);
    let counts: Vec<_> = found.files.iter().map(|(bake, files)| (*bake, files.len())).collect();
    assert_eq!(counts, [(1, 2)]);
    assert_eq!(BakedVolumes::textures(MAP, 4, 1)[3], "m95_12_00_00_GIIV0004_01_W");
}

#[test]
fn map_pieces_have_their_lightmaps() {
    let names = [
        "95120000_m000100_gi_0000_00_dol_00",
        "95120000_m000100_gi_0000_00_dol_01",
        "95120000_m000200_gi_0000_00_dol_00_atlas007",
        "95120000_M000200_gi_0000_00_dol_01_atlas007",
        "95120000_m000200_gi_0000_00_dol_00_atlas008",
        "95120000_m000200_gi_0000_00_dol_01_atlas008_l",
        "95120000_m000200_gi_0001_00_dol_00_atlas013",
        "95120000_m000200_gi_0001_00_dol_01_atlas013",
        "95120000_m000100_gi_0000_00_dol_00_l",
    ];
    let texture = |at: i32| {
        let floats = FloatStruct { unk00: 0, values: vec![at as f32, 2.0, 3.0, 4.0] };
        let texture = Texture {
            name: "any".to_owned(),
            bytes: dds([1; 3]).into(),
            float_struct: Some(floats),
            ..Default::default()
        };
        Tpf { textures: vec![texture], ..Default::default() }.to_bytes().unwrap()
    };
    let file =
        |(at, name): (i32, &str)| BinderFile::new(FileFlags::FLAG1, at, Some(format!("\\{name}.tpf.dcx")), texture(at));
    let (header, data) = Bxf4 { files: (1..).zip(names).map(file).collect(), ..Bxf4::default() }.write().unwrap();
    let files = [("map/m95/gi_env_m95.tpfbhd".to_owned(), header), ("map/m95/gi_env_m95.tpfbdt".to_owned(), data)];
    let world = World::new(ProjectType::DS3, &files, &[]);
    let read = |project: &sb_contract::Project| Ok(AreaLightmaps::read(project.parts.get()?, "m95"));
    let area = world.host.read_project(world.id, read).unwrap();
    let catalog =
        world.host.read_project(world.id, |project| AreaLightmaps::catalog(project.parts.get()?, "m95")).unwrap();
    let ids = |bake| catalog.atlas_ids("m95_12_00_00", "M000200", bake).into_iter().collect::<Vec<_>>();
    assert_eq!(ids("0000"), [7]);
    assert_eq!(ids("0001"), [13]);
    assert!(ids("0002").is_empty());
    let find = |model: &str, atlas: Option<i32>| {
        let atlas = atlas.map(|id| AtlasPlace { id, scale_offset: Vector4::new(0.5, 0.25, 0.1, 0.2) });
        Lightmap::of(&area, "m95_12_00_00", &Piece { object: 1, model: model.to_owned(), atlas })
    };
    let own = find("m000100", None).unwrap();
    assert_eq!(own.textures, [names[0], names[1]]);
    let record = own.record([5, 6]);
    assert_eq!((record.color_texture, record.direction_texture), (5, 6));
    assert_eq!(record.uv_scale_offset, Vector4::new(1.0, 1.0, 0.0, 0.0));
    assert_eq!(record.hdr_scale, Vector4::new(1.0, 2.0, 3.0, 1.0));
    let shared = find("m000200", Some(7)).unwrap();
    assert!(shared.textures[1].eq_ignore_ascii_case(names[3]));
    let record = shared.record([5, 6]);
    assert_eq!(record.uv_scale_offset, Vector4::new(0.5, 0.25, 0.1, 0.2));
    assert_eq!(record.hdr_scale.x, 3.0);
    // Without the second texture, and without any
    assert_eq!([find("m000200", Some(8)), find("m000100", Some(7)), find("m000200", None)], [None, None, None]);
    assert_eq!(area.atlas_ids("m95_12_00_00", "m000200", "0000").into_iter().collect::<Vec<_>>(), [7]);
    assert_eq!([area_of("m95_12_00_00"), area_of("c1000")], [Some("m95"), None]);
}
