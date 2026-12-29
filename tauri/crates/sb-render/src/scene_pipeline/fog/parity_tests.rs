//! That the fog looks as that of the C#, on the same software card. The files are made by `parity-app/Generators/RendererFog.cs`.

use std::sync::Arc;

use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector3};
use sb_settings::ViewportSettings;
use sb_viewport::{CameraView, ViewMode, ViewportRect};
use serde_json::Value;
use wgpu::BufferUsages;

use super::*;
use crate::basic_shaders;
use crate::debug_primitives::{FogVolume, FogVolumeMaterial, FogVolumeSettings, Primitive, Shape};
use crate::gpu_core::{self, check_shader, layouts_of, memory_tests, read_texture, Gpu, ShaderFiles};
use crate::lighting::{self, LightClusters};
use crate::parity_pictures::*;
use crate::scene_core::{InstanceData, RenderScene, SceneResources, SceneSizes};
use crate::scene_pipeline::{
    self, Frame, FrameInput, LightTables, LightingBuffer, MapLighting, NavVolumeSlice, Record, ScenePass, SceneTarget,
    TableRange, ViewGroup, ViewTextures, SCENE_FORMATS,
};
use crate::textures::{self, TableSizes, TextureSlot};

const WIDTH: u32 = 32;
const HEIGHT: u32 = 20;
const MAP_SIZE: u32 = 32;
const FILES: &[ShaderFiles] = &[scene_pipeline::SHADERS, lighting::SHADERS, basic_shaders::SHADERS, TEST_FILES];
#[test]
fn shaders_read_what_is_written() {
    let files = [&[gpu_core::SHADERS, textures::SHADERS, crate::scene_core::SHADERS], FILES].concat();
    for name in ["FogBuild", "VolumetricFog", "DistanceFog", "FogVolume"] {
        check_shader(&files, &ShaderKey::new(name)).unwrap();
    }
    for (shader, name, count) in [("FogBuild", "FogParams", 14), ("DistanceFog", "DistanceFog", 2)] {
        let layouts = layouts_of(&files, &ShaderKey::new(shader)).unwrap();
        let (members, size) = &layouts[name];
        assert_eq!(*size, count * 16);
        assert!(members.iter().all(|field| field.1 % 16 == 0), "{members:?}");
    }
}

/// Each setting by its name, as there is no other way in from outside of its crate
fn settings(values: &Value) -> ViewportSettings {
    let mut settings = ViewportSettings::default();
    let mut left = values.as_object().unwrap().clone();
    macro_rules! fill {
        ($($name:ident)*) => {$(
            settings.$name = serde_json::from_value(left.remove(stringify!($name)).unwrap()).unwrap();
        )*};
    }
    fill! {
        Viewport_Post_Volumetric_Fog Viewport_Post_Distance_Fog Viewport_Post_Effects Viewport_Post_Fog_Shadows
        Viewport_Post_Fog_Local_Lights Viewport_Post_Fog_Density_Scale Viewport_Map_Lighting Viewport_Render_Mode
        Viewport_Map_Lighting_Exposure_Scale
    }
    assert!(left.is_empty(), "{left:?}");
    settings
}

macro_rules! read {
    ($to:ident, $from:expr, $($field:ident: $name:literal $read:expr,)*) => {
        $($to.$field = $read(&$from[$name]);)*
    };
}

fn map_lighting(value: &Value) -> MapLighting {
    let mut lighting = MapLighting { exposure: number(&value["Exposure"]), ..Default::default() };
    lighting.sun.angle = vector2(&value["Sun"]);
    let fog = &mut lighting.post_effects.volumetric_fog;
    read! { fog, value["VolumetricFog"],
        is_enabled: "Enabled" is, game_scale: "GameScale" number, volume_width: "VolumeWidth" whole,
        volume_depth: "VolumeDepth" whole, near_depth: "NearDepth" number, far_depth: "FarDepth" number,
        fog_end_depth: "FogEndDepth" number, enable_analytical_fog: "EnableAnalyticalFog" is,
        fixed_density: "FixedDensity" number, scattering_g: "ScatteringG" number,
        local_light_scale: "LocalLightScale" number, local_light_dist_scale: "LocalLightDistScale" number,
        height_fog_distribution: "HeightFogDistribution" number, height_fog_offset: "HeightFogOffset" number,
        height_fog_density_scale: "HeightFogDensityScale" number, absorption_scale: "AbsorptionScale" vector3,
        sky_color: "SkyColor" vector4, sky_height_atten: "SkyHeightAtten" number,
        sky_start_distance: "SkyStartDistance" number, direct_color: "DirectColor" vector4,
        opposite_color: "OppositeColor" vector4, dir_height_atten: "DirHeightAtten" number,
        dir_start_distance: "DirStartDistance" number, sample_count: "SampleCount" whole,
    }
    let fog = &mut lighting.post_effects.distance_fog;
    read! { fog, value["DistanceFog"],
        is_enabled: "Enabled" is, begin: "Begin" number, end: "End" number, max_density: "MaxDensity" number,
        color: "Color" vector4, is_exponential: "Exponential" is, density: "Density" number,
    }
    lighting
}

fn fog_box(value: &Value) -> (Matrix4x4, FogVolume) {
    let fog = &value["Fog"];
    let count = |value: &Value| whole(value) as u32;
    let mut settings = FogVolumeSettings::default();
    read! { settings, fog,
        near_fade_min_distance: "NearFadeMinDistance" number, near_fade_max_distance: "NearFadeMaxDistance" number,
        far_fade_min_distance: "FarFadeMinDistance" number, far_fade_max_distance: "FarFadeMaxDistance" number,
        light_overwrite: "LightOverwrite" is, directional_light_angle: "DirectionalLightAngle" vector2,
        edge_fade_distance: "EdgeFadeDistance" number, edge_fade_exponent: "EdgeFadeExponent" number,
        height_fall_off: "HeightFallOff" number, fade_distance_for_height_map: "FadeDistanceForHeightMap" number,
        max_injecting_depth: "MaxInjectingDepth" number, max_sample_count: "MaxSampleCount" count,
        stepping_distance: "SteppingDistance" number, suspended_transmittance: "SuspendedTransmittance" number,
        directional_light_color: "DirectionalLightColor" vector4, directional_light_opposite_color: "DirectionalLightOppositeColor" vector4,
        ambient_color: "AmbientColor" vector4, color_map_texture_intensity: "ColorMapTextureIntensity" number,
        color_map_texture_uv_tiling: "ColorMapTextureUVTiling" vector2, density_intensity: "DensityIntensity" number,
        octave_num_perlin_noise: "OctaveNumPerlinNoise" count, perlin_noise_frequency: "PerlinNoiseFrequency" number,
        perlin_noise_lacunarity: "PerlinNoiseLacunarity" number, perlin_noise_gain: "PerlinNoiseGain" number,
        perlin_noise_offset: "PerlinNoiseOffset" number, scroll_speed: "ScrollSpeed" vector3,
        scroll_detail_scale: "ScrollDetailScale" number,
    }
    (matrix(&value["World"]), FogVolume { settings, ..Default::default() })
}

/// What all cases are drawn with
struct Bench {
    resources: Arc<SceneResources>,
    layout: Arc<ViewLayout>,
    pictures: Pictures,
    fog_box: wgpu::RenderPipeline,
    corners: wgpu::Buffer,
}

impl Bench {
    fn new(gpu: &Arc<Gpu>) -> Self {
        let textures = TableSizes { textures: 8, cubes: 4, volumes: 4, fill_up: false };
        let sizes = SceneSizes { instances: 8, grass: 8, materials: 256, bones: 8, textures };
        let resources = SceneResources::new(gpu, sizes, FILES).unwrap();
        let layout = Arc::new(ViewLayout::new(&resources).unwrap());
        let shape = Shape::solid_box(Vector3::splat(-0.5), Vector3::splat(0.5));
        let fog_box = Primitive::new(&resources, &shape).unwrap().fog_pipeline(&layout.all(&resources));
        let corners = shape.points;
        let corners: Vec<u8> =
            corners.iter().flat_map(|corner| [corner.x, corner.y, corner.z]).flat_map(f32::to_le_bytes).collect();
        let buffer = scene_pipeline::create_buffer(gpu, "test", corners.len() as u64, BufferUsages::VERTEX).unwrap();
        gpu.queue.write_buffer(&buffer, 0, &corners);
        let corners = buffer;
        Self {
            pictures: Pictures::new(&resources),
            fog_box: resources.pipelines.render(&fog_box).unwrap(),
            layout,
            resources,
            corners,
        }
    }
}

#[test]
fn fog_looks_as_in_the_csharp() {
    let Some((_alone, gpu)) = memory_tests::gpu() else { return };
    let bench = Bench::new(&gpu);
    let Bench { resources, layout, .. } = &bench;
    let mut bytes = include_bytes!("../../../tests/fixtures/fog/cases.bin").as_slice();
    let mut take = |size: u32| {
        let (part, rest) = bytes.split_at(size as usize);
        bytes = rest;
        part
    };
    // How often the volume, the plain fog and boxes changed a picture on their own
    let mut seen = [0; 3];
    // The fractional part of sin(x) * 43758 in the fog box shader varies between
    // software drivers. Require every scene to match the same C# run, including the noise.
    let mut alternate = include_bytes!("../../../tests/fixtures/fog/boxes-mesa25.bin").as_slice();
    let mut wrong = [Vec::new(), Vec::new()];
    for (line, case) in (1..).zip(include_str!("../../../tests/fixtures/fog/cases.jsonl").lines()) {
        let case: Value = serde_json::from_str(case).unwrap();
        let pixels = WIDTH * HEIGHT;
        let (light, depth, shadows) = (take(pixels * 8), take(pixels * 4), take(MAP_SIZE * MAP_SIZE * 4));
        let maps = [take(pixels * 4), take(pixels * 4)].map(|bytes| bench.pictures.texture([WIDTH, HEIGHT], bytes));
        let expected = take(pixels * 8);
        let settings = settings(&case["Settings"]);
        let map_lighting = map_lighting(&case["Lighting"]);
        let game: ProjectType = serde_json::from_value(case["Game"].clone()).unwrap();
        let (view, projection) = (matrix(&case["View"]), matrix(&case["Projection"]));

        let lamps = case["Lamps"].as_str().unwrap().as_bytes().as_chunks::<2>().0.iter();
        let lamps: Vec<u8> = lamps.map(|hex| u8::from_str_radix(str::from_utf8(hex).unwrap(), 16).unwrap()).collect();
        let lamp_room = resources.materials.allocate(8 * 96, 96).unwrap();
        lamp_room.write(&lamps);
        let lights = TableRange { start: lamp_room.index(96), count: lamps.len() as u32 / 96 };
        let input = FrameInput {
            view: CameraView {
                mode: ViewMode::Perspective,
                rect: ViewportRect { x: 0, y: 0, width: WIDTH as i32, height: HEIGHT as i32 },
                position: vector3(&case["Eye"]),
                forward: Vector3::UNIT_Z,
                view,
                drawn_view: view,
                projection,
                view_projection: view * projection,
                is_slicing: false,
            },
            focus_distance: 1.0,
            settings: &settings,
            game,
            is_map_editor: false,
            lighting: Some(&map_lighting),
            part_lighting: &[],
            lights: &[],
            tables: LightTables { lights: Some(lights), ..Default::default() },
            material_time: number(&case["MaterialTime"]),
            nav_volume_slice: NavVolumeSlice::default(),
            env_map: 0,
            cube_texture: &|_| None,
        };
        let mut frame = Frame::new(&input);
        let (params, theirs) = (&mut frame.params, &case["Shadows"]);
        params.scene_depth_texture = 1;
        params.scene_brightness = number(&case["SceneBrightness"]);
        params.shadow_matrix = std::array::from_fn(|at| matrix(&theirs["Matrices"][at]));
        params.shadow_splits = vector4(&theirs["Splits"]);
        params.shadow_texel_sizes = vector4(&theirs["TexelSizes"]);
        params.shadow_depth_scales = vector4(&theirs["DepthScales"]);
        params.shadow_cascade_count = whole(&theirs["Count"]) as u32;
        params.shadow_texture = params.shadow_cascade_count.min(1);
        params.shadow_fade_start = number(&theirs["FadeStart"]);
        params.shadow_fade_end = number(&theirs["FadeEnd"]);
        params.shadow_strength = number(&theirs["Strength"]);
        params.shadow_map_size = MAP_SIZE as f32;

        let shadow_map = Some(bench.pictures.depth([MAP_SIZE; 2], shadows));
        let mut textures = ViewTextures { shadow_map, ..Default::default() };
        let lighting = LightingBuffer::new(&gpu).unwrap();
        lighting.write(&gpu, &frame.lighting_sets);
        let mut clusters = LightClusters::new(resources).unwrap();
        let mut fog = Fog::new(resources, layout).unwrap();
        let scene = RenderScene::new();
        clusters.prepare(&mut frame, &scene, &mut textures);
        fog.prepare(&mut frame, &scene, &mut textures);
        let ran = [fog.settings.is_some(), fog.distance.is_some()];
        let mut passes: [&mut dyn ScenePass; 2] = [&mut clusters, &mut fog];
        assert_eq!(serde_json::json!(ran), case["Ran"], "line {line}");

        let boxes: Vec<_> = case["Boxes"].as_array().unwrap().iter().map(|value| (value, fog_box(value))).collect();
        let boxes: Vec<_> = boxes
            .iter()
            .map(|(value, (world, look))| {
                let of = |name: &str, map: &TextureSlot| if is(&value[name]) { map.index().into() } else { 0 };
                let mut record = look.material(*world);
                [record.textures[0], record.textures[1]] = [of("Height", &maps[0]), of("Color", &maps[1])];
                let material = resources.materials.allocate(FogVolumeMaterial::SIZE, FogVolumeMaterial::SIZE).unwrap();
                material.write(&record.to_bytes());
                let instance = resources.instances.allocate(InstanceData::SIZE, InstanceData::SIZE).unwrap();
                let data =
                    InstanceData { material: material.index(FogVolumeMaterial::SIZE), ..InstanceData::new(*world) };
                instance.write(&data.to_bytes());
                (material, instance)
            })
            .collect();

        let groups = resources.update();
        let mut main = ViewGroup::new(layout, &lighting).unwrap();
        main.write(&gpu, &frame.params);
        let empty = vec![0; expected.len()];
        let colors = std::array::from_fn(|at| {
            let bytes = if at == 0 { light } else { &empty[..(pixels * if at == 1 { 8 } else { 4 }) as usize] };
            bench.pictures.upload(SCENE_FORMATS[at], [WIDTH, HEIGHT], bytes)
        });
        let depth = bench.pictures.depth([WIDTH, HEIGHT], depth);
        let target = SceneTarget::of(&gpu, colors).with_depths(std::slice::from_ref(&depth));
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        macro_rules! draw {
            ($step:ident) => {
                for pass in &mut passes {
                    let view = main.with(layout, &textures);
                    pass.$step(&mut SceneDraw {
                        encoder: &mut encoder,
                        resources,
                        groups: &groups,
                        view,
                        frame: &frame,
                        target: &target,
                    });
                }
            };
        }
        draw!(before_scene);
        textures.scene_depth = Some(depth);
        draw!(after_opaque);
        for (_, instance) in &boxes {
            let mut pass = target.begin(&mut encoder, "box", None);
            pass.set_pipeline(&bench.fog_box);
            let textures = [&groups.textures, &groups.cubes_and_volumes, &groups.materials, &groups.samplers];
            pass.set_bind_group(0, main.group(), &[]);
            pass.set_bind_group(1, &groups.instances, &[]);
            for (at, group) in (2..).zip(textures) {
                pass.set_bind_group(at, group, &[]);
            }
            pass.set_bind_group(6, &groups.bones, &[]);
            pass.set_vertex_buffer(0, bench.corners.slice(..));
            let at = instance.index(InstanceData::SIZE);
            pass.draw(0..36, at..at + 1);
        }
        gpu.queue.submit([encoder.finish()]);
        let ours = read_texture(&gpu, target.color().texture()).unwrap().bytes;
        let other = if boxes.is_empty() { expected } else { alternate.split_off(..expected.len()).unwrap() };
        for (run, reference) in wrong.iter_mut().zip([expected, other]) {
            let apart = differs(&ours, reference, light);
            if apart >= 0.01 {
                run.push(format!("line {line} differs by {apart}"));
            }
        }
        if differs(light, expected, light) > 0.1 {
            for (number, only) in [[true, false, false], [false, true, false], [false, false, true]].iter().enumerate()
            {
                seen[number] += usize::from([ran[0], ran[1], !boxes.is_empty()] == *only);
            }
        }
    }
    assert!(bytes.is_empty());
    assert!(alternate.is_empty());
    assert!(wrong.iter().any(Vec::is_empty), "{:?} {wrong:#?}", gpu.info);
    assert!(seen.iter().all(|count| *count >= 5), "{seen:?}");
}
