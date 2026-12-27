//! That the fog looks as that of the C#, on the same software card. The files are made by `parity-app/Generators/RendererFog.cs`.

use std::sync::Arc;

use half::f16;
use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};
use sb_settings::ViewportSettings;
use sb_viewport::{CameraView, ViewMode, ViewportRect};
use serde_json::Value;
use wgpu::{BufferUsages, TextureFormat, TextureUsages, TextureView};

use super::boxes::FogBoxRecord;
use super::distance::DistanceFogParams;
use super::volumetric::FogVolumeParams;
use super::*;
use crate::basic_shaders;
use crate::debug_primitives::{ProxyLook, Shape};
use crate::gpu_core::{self, check_shader, layouts_of, memory_tests, read_texture, Gpu, ShaderFiles};
use crate::lighting::{self, LightClusters};
use crate::scene_core::{InstanceData, RenderScene, RenderSet, SceneResources, SceneSizes};
use crate::scene_pipeline::{
    self, create_texture, Frame, FrameInput, LightTables, LightingBuffer, MapLighting, NavVolumeSlice, Record,
    ScenePass, SceneTarget, TableRange, ViewGroup, ViewTextures, DEPTH_FORMAT, SCENE_FORMATS,
};
use crate::textures::{self, TableSizes, TextureKind, TextureSlot};

const WIDTH: u32 = 32;
const HEIGHT: u32 = 20;
const MAP_SIZE: u32 = 32;
const FILES: &[ShaderFiles] =
    &[scene_pipeline::SHADERS, lighting::SHADERS, basic_shaders::SHADERS, SHADERS, TEST_FILES];
/// Puts a colour into a depth texture, which nothing can be copied to
const TEST_FILES: ShaderFiles = &[(
    "TestDepth.wgsl",
    "#include \"FullScreen.wgsl\"
    @group(0) @binding(0) var colors: texture_2d<f32>;
    @fragment fn fs_main(in: FullScreenVertex) -> @builtin(frag_depth) f32 {
        return textureLoad(colors, vec2<i32>(in.position.xy), 0).r;
    }",
)];

#[test]
fn shaders_read_what_is_written() {
    let files = [&[gpu_core::SHADERS, textures::SHADERS, crate::scene_core::SHADERS], FILES].concat();
    let records = [
        ("VolumetricFogBuild", "fogVolumeParams", FogVolumeParams::fields(), FogVolumeParams::SIZE),
        ("DistanceFog", "distanceFogParams", DistanceFogParams::fields(), DistanceFogParams::SIZE),
        ("FogBox", "fogBox", FogBoxRecord::fields(), FogBoxRecord::SIZE),
    ];
    check_shader(&files, &ShaderKey::new("VolumetricFog")).unwrap();
    for (shader, name, fields, size) in records {
        check_shader(&files, &ShaderKey::new(shader)).unwrap();
        let layouts = layouts_of(&files, &ShaderKey::new(shader)).unwrap();
        let (members, theirs) = &layouts[name];
        let starts: Vec<u64> = members.iter().map(|member| member.1).collect();
        assert_eq!(fields.iter().map(|field| field.1).collect::<Vec<_>>(), starts, "{name}: {members:?}");
        assert_eq!(size, *theirs, "{name}");
    }
    assert_eq!(FogBoxRecord::SIZE, 16 * 16);
}

fn number(value: &Value) -> f32 {
    value.as_f64().unwrap_or_else(|| panic!("{value}")) as f32
}

fn whole(value: &Value) -> i32 {
    value.as_i64().unwrap() as i32
}

fn is(value: &Value) -> bool {
    value.as_bool().unwrap()
}

fn vector2(value: &Value) -> Vector2 {
    Vector2::new(number(&value["X"]), number(&value["Y"]))
}

fn vector3(value: &Value) -> Vector3 {
    Vector3::new(number(&value["X"]), number(&value["Y"]), number(&value["Z"]))
}

fn vector4(value: &Value) -> Vector4 {
    vector3(value).extend(number(&value["W"]))
}

fn matrix(value: &Value) -> Matrix4x4 {
    let row = |at: usize| {
        Vector4::new(number(&value[at]), number(&value[at + 1]), number(&value[at + 2]), number(&value[at + 3]))
    };
    Matrix4x4::from([row(0), row(4), row(8), row(12)])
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

fn fog_box(value: &Value) -> FogBoxLook {
    let fog = &value["Fog"];
    let range = |name: &str| ["Min", "Max"].map(|end| number(&fog[format!("{name}Fade{end}Distance")]));
    let count = |value: &Value| whole(value) as u32;
    let mut settings = FogBoxSettings {
        near_fade: range("Near"),
        far_fade: range("Far"),
        light_angle: is(&fog["LightOverwrite"]).then(|| vector2(&fog["DirectionalLightAngle"])),
        ..Default::default()
    };
    read! { settings, fog,
        edge_fade_distance: "EdgeFadeDistance" number, edge_fade_exponent: "EdgeFadeExponent" number,
        height_fall_off: "HeightFallOff" number, height_map_fade_distance: "FadeDistanceForHeightMap" number,
        max_injecting_depth: "MaxInjectingDepth" number, max_sample_count: "MaxSampleCount" count,
        stepping_distance: "SteppingDistance" number, suspended_transmittance: "SuspendedTransmittance" number,
        light_color: "DirectionalLightColor" vector4, opposite_color: "DirectionalLightOppositeColor" vector4,
        ambient_color: "AmbientColor" vector4, color_map_intensity: "ColorMapTextureIntensity" number,
        color_map_tiling: "ColorMapTextureUVTiling" vector2, density: "DensityIntensity" number,
        noise_octaves: "OctaveNumPerlinNoise" count, noise_frequency: "PerlinNoiseFrequency" number,
        noise_lacunarity: "PerlinNoiseLacunarity" number, noise_gain: "PerlinNoiseGain" number,
        noise_offset: "PerlinNoiseOffset" number, scroll_speed: "ScrollSpeed" vector3,
        scroll_detail_scale: "ScrollDetailScale" number,
    }
    FogBoxLook { world: matrix(&value["World"]), settings, ..Default::default() }
}

/// What all cases are drawn with
struct Bench {
    gpu: Arc<Gpu>,
    resources: Arc<SceneResources>,
    layout: Arc<ViewLayout>,
    depth: (wgpu::RenderPipeline, wgpu::BindGroupLayout),
    fog_box: wgpu::RenderPipeline,
    corners: wgpu::Buffer,
}

impl Bench {
    fn new(gpu: &Arc<Gpu>) -> Self {
        let textures = TableSizes { textures: 8, cubes: 4, volumes: 4, fill_up: false };
        let sizes = SceneSizes { instances: 8, grass: 8, materials: 256, bones: 8, textures };
        let resources = SceneResources::new(gpu, sizes, FILES).unwrap();
        let layout = Arc::new(ViewLayout::new(&resources).unwrap());
        let slot = scene_pipeline::Slot::Pixels.entry(0, wgpu::ShaderStages::FRAGMENT);
        let colors = resources.pipelines.layout("test", &[slot]);
        let mut desc = RenderPipelineDesc::full_screen(ShaderKey::new("TestDepth"), vec![colors.clone()], DEPTH_FORMAT);
        desc.targets = Vec::new();
        desc.depth = Some(scene_pipeline::depth_state(true));
        let shape = FogBox::shape(&resources).unwrap();
        let corners = Shape::solid_box(Vector3::splat(-0.5), Vector3::splat(0.5)).points;
        let corners: Vec<u8> =
            corners.iter().flat_map(|corner| [corner.x, corner.y, corner.z]).flat_map(f32::to_le_bytes).collect();
        let buffer = scene_pipeline::create_buffer(gpu, "test", corners.len() as u64, BufferUsages::VERTEX).unwrap();
        gpu.queue.write_buffer(&buffer, 0, &corners);
        let corners = buffer;
        let (fog_box, _) = FogBoxLook::describe(&shape, (), RenderSet::Scene, &layout.all(&resources));
        Self {
            depth: (resources.pipelines.render(&desc).unwrap(), colors),
            fog_box: resources.pipelines.render(&fog_box).unwrap(),
            gpu: gpu.clone(),
            layout,
            resources,
            corners,
        }
    }

    fn upload(&self, format: TextureFormat, size: [u32; 2], bytes: &[u8]) -> TextureView {
        let usage = TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_DST
            | TextureUsages::COPY_SRC
            | TextureUsages::RENDER_ATTACHMENT;
        let view = create_texture(&self.gpu, "test", size, format, usage).unwrap();
        let texture = view.texture();
        let bytes_per_row = Some(bytes.len() as u32 / size[1]);
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row, rows_per_image: None };
        self.gpu.queue.write_texture(texture.as_image_copy(), bytes, layout, texture.size());
        view
    }

    fn depth(&self, size: [u32; 2], bytes: &[u8]) -> TextureView {
        let colors = self.upload(TextureFormat::R32Float, size, bytes);
        let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT;
        let depth = create_texture(&self.gpu, "test", size, DEPTH_FORMAT, usage).unwrap();
        let group =
            scene_pipeline::bind(&self.gpu, "test", &self.depth.1, &[wgpu::BindingResource::TextureView(&colors)]);
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            depth_stencil_attachment: Some(scene_pipeline::depth_attachment(&depth, true)),
            ..Default::default()
        });
        pass.set_pipeline(&self.depth.0);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        self.gpu.queue.submit([encoder.finish()]);
        depth
    }

    fn texture(&self, bytes: &[u8]) -> TextureSlot {
        let slot = self.resources.textures.reserve(TextureKind::D2).unwrap();
        slot.fill(self.upload(TextureFormat::Rgba8Unorm, [WIDTH, HEIGHT], bytes).texture().clone()).unwrap();
        slot
    }
}

fn halves(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks::<2>().0.iter().map(|&bytes| f16::from_le_bytes(bytes).to_f32()).collect()
}

/// How far apart two pictures are at the worst place, as a part of the light that is there or was there before
fn differs(ours: &[u8], theirs: &[u8], before: &[u8]) -> f32 {
    let numbers = halves(ours).into_iter().zip(halves(theirs)).zip(halves(before));
    let apart = numbers.map(|((ours, theirs), before)| {
        assert!(ours.is_finite() && theirs.is_finite(), "{ours} {theirs}");
        (ours - theirs).abs() / theirs.abs().max(before.abs()).max(0.05)
    });
    apart.fold(0.0, f32::max)
}

#[test]
fn fog_looks_as_in_the_csharp() {
    let Some((_alone, gpu)) = memory_tests::gpu() else { return };
    let bench = Bench::new(&gpu);
    let Bench { resources, layout, .. } = &bench;
    let mut bytes = include_bytes!("../../tests/fixtures/fog/cases.bin").as_slice();
    let mut take = |size: u32| {
        let (part, rest) = bytes.split_at(size as usize);
        bytes = rest;
        part
    };
    // How often the volume, the plain fog and boxes changed a picture on their own
    let mut seen = [0; 3];
    for (line, case) in (1..).zip(include_str!("../../tests/fixtures/fog/cases.jsonl").lines()) {
        let case: Value = serde_json::from_str(case).unwrap();
        let pixels = WIDTH * HEIGHT;
        let (light, depth, shadows) = (take(pixels * 8), take(pixels * 4), take(MAP_SIZE * MAP_SIZE * 4));
        let maps = [take(pixels * 4), take(pixels * 4)].map(|bytes| bench.texture(bytes));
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
            luts: None,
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

        let shadow_map = Some(bench.depth([MAP_SIZE; 2], shadows));
        let mut textures = ViewTextures { shadow_map, ..Default::default() };
        let lighting = LightingBuffer::new(&gpu).unwrap();
        lighting.write(&gpu, &frame.lighting_sets);
        let mut passes: [Box<dyn ScenePass>; 3] = [
            Box::new(LightClusters::new(resources).unwrap()),
            Box::new(DistanceFog::new(resources, layout).unwrap()),
            Box::new(VolumetricFog::new(resources, layout, &lighting).unwrap()),
        ];
        let scene = RenderScene::new();
        for pass in &mut passes {
            pass.prepare(&mut frame, &scene, &mut textures);
        }
        let ran = [frame.params.fog_volume_texture == 1, is(&case["Ran"][1])];
        assert_eq!(serde_json::json!(ran), case["Ran"], "line {line}");

        let boxes: Vec<_> = case["Boxes"].as_array().unwrap().iter().map(|value| (value, fog_box(value))).collect();
        let boxes: Vec<_> = boxes
            .iter()
            .map(|(value, look)| {
                let of = |name: &str, map: &TextureSlot| if is(&value[name]) { map.index().into() } else { 0 };
                let mut record = look.record();
                [record.numbers[0], record.numbers[1]] = [of("Height", &maps[0]), of("Color", &maps[1])];
                let material = resources.materials.allocate(FogBoxRecord::SIZE, FogBoxRecord::SIZE).unwrap();
                material.write(&record.to_bytes());
                let instance = resources.instances.allocate(InstanceData::SIZE, InstanceData::SIZE).unwrap();
                let data =
                    InstanceData { material: material.index(FogBoxRecord::SIZE), ..InstanceData::new(look.place()) };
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
            bench.upload(SCENE_FORMATS[at], [WIDTH, HEIGHT], bytes)
        });
        let target = SceneTarget::of(&gpu, colors);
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
        textures.scene_depth = Some(bench.depth([WIDTH, HEIGHT], depth));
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
        let apart = differs(&ours, expected, light);
        assert!(apart < 0.01, "line {line} differs by {apart}");
        if differs(light, expected, light) > 0.1 {
            for (number, only) in [[true, false, false], [false, true, false], [false, false, true]].iter().enumerate()
            {
                seen[number] += usize::from([ran[0], ran[1], !boxes.is_empty()] == *only);
            }
        }
    }
    assert!(bytes.is_empty());
    assert!(seen.iter().all(|count| *count >= 5), "{seen:?}");
}
