//! That the end of a picture is that of the C#, on the same software card. The files are made by
//! `parity-app/Generators/RendererPostTonemap.cs`.

use std::sync::{Arc, Mutex};

use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector3};
use sb_settings::ViewportSettings;
use sb_viewport::{CameraView, ViewMode, ViewportRect};
use serde_json::Value;
use wgpu::{TextureUsages, TextureView};

use super::auto_exposure::AutoExposureParams;
use super::bloom::BloomParams;
use super::surface_view::SurfaceViewParams;
use super::*;
use crate::gpu_core::{self, check_shader, layouts_of, memory_tests, read_buffer, read_texture, Gpu, ShaderKey};
use crate::presenter::TARGET_FORMAT;
use crate::scene_core::SceneSizes;
use crate::scene_pipeline::{
    self, create_buffer, create_texture, ColorLuts, Finish, Frame, FrameInput, LightTables, LutFiles, MapLighting,
    MapLuts, NavVolumeSlice, Record, SceneTarget, ToneMapParams, SCENE_FORMATS,
};
use crate::textures::TableSizes;

macro_rules! fixture {
    ($name:literal) => {
        concat!("../../tests/fixtures/post_tonemap/", $name)
    };
}

const WIDTH: u32 = 20;
const HEIGHT: u32 = 14;

fn number(value: &Value) -> f32 {
    value.as_f64().unwrap_or_else(|| panic!("{value}")) as f32
}

fn whole(value: &Value) -> i32 {
    value.as_i64().unwrap_or_else(|| panic!("{value}")) as i32
}

fn is(value: &Value) -> bool {
    value.as_bool().unwrap_or_else(|| panic!("{value}"))
}

fn numbers<const N: usize>(value: &Value) -> [f32; N] {
    std::array::from_fn(|at| number(&value[at]))
}

fn vector3(value: &Value) -> Vector3 {
    Vector3::new(number(&value["X"]), number(&value["Y"]), number(&value["Z"]))
}

#[test]
fn shaders_read_what_is_written() {
    let files = [gpu_core::SHADERS, scene_pipeline::SHADERS, SHADERS];
    check_shader(&files, &ShaderKey::new("Fxaa")).unwrap();
    let records = [
        ("ToneMap", "toneMapParams", ToneMapParams::fields(), ToneMapParams::SIZE),
        ("AutoExposure", "autoExposureParams", AutoExposureParams::fields(), AutoExposureParams::SIZE),
        ("Bloom", "bloomParams", BloomParams::fields(), BloomParams::SIZE),
        ("SurfaceView", "surfaceViewParams", SurfaceViewParams::fields(), SurfaceViewParams::SIZE),
    ];
    for (shader, name, fields, size) in records {
        check_shader(&files, &ShaderKey::new(shader)).unwrap();
        let layouts = layouts_of(&files, &ShaderKey::new(shader)).unwrap();
        let (members, theirs) = &layouts[name];
        let named = fields.iter().filter(|field| !field.0.starts_with('_'));
        let starts: Vec<u64> = members.iter().map(|member| member.1).collect();
        assert_eq!(named.map(|field| field.1).collect::<Vec<_>>(), starts, "{name}: {members:?}");
        assert!(size >= *theirs && size.is_multiple_of(16), "{name}");
    }
}

/// With the paths of those that can't be read
fn luts() -> (Option<ColorLuts>, Vec<String>) {
    let mut failed = Vec::new();
    let read = |path: &str| {
        Ok(match path {
            "/map/m10/common/m10_cgrading.tpf.dcx" => Some(include_bytes!(fixture!("luts/m10.tpf")).to_vec()),
            "/map/m21/common/m21_cgrading.tpf.dcx" => Some(include_bytes!(fixture!("luts/m21.tpf")).to_vec()),
            "/map/m60/common/m60_cgrading.tpf.dcx" => Some(include_bytes!(fixture!("luts/m60.tpf")).to_vec()),
            _ => None,
        })
    };
    let luts = ColorLuts::load(LutFiles::InCommon, read, |path, _| failed.push(path.to_owned()));
    (luts, failed)
}

#[test]
fn tables_of_colours() {
    let expected: Value = serde_json::from_str(include_str!(fixture!("luts.json"))).unwrap();
    let (luts, failed) = luts();
    let luts = luts.unwrap();
    assert_eq!(serde_json::json!(failed), expected["Failed"]);
    let entries = expected["Entries"].as_array().unwrap().iter();
    let entries: Vec<_> =
        entries.map(|entry| (entry["Owner"].as_str().unwrap().to_owned(), whole(&entry["Id"]))).collect();
    assert_eq!(luts.entries(), entries);
    assert_eq!(luts.size(), [16 * entries.len() as u32, 256]);
    let sum = luts.pixels().iter().fold(0u64, |sum, &value| sum.wrapping_mul(31).wrapping_add(value.into()));
    assert_eq!(sum.to_string(), expected["Atlas"]);
    for case in expected["Found"].as_array().unwrap() {
        let find = |own| luts.find(case["Area"].as_str().unwrap(), whole(&case["Id"]), own).map_or(-1, |at| at as i32);
        assert_eq!([find(false), find(true)], [whole(&case["Place"]), whole(&case["Own"])], "{case}");
    }
    assert_eq!(ColorLuts::load(LutFiles::InArea, |_| Ok(None), |_, _| panic!()), None);
    assert_eq!(ColorLuts::load(LutFiles::None, |_| panic!(), |_, _| panic!()), None);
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
        Viewport_Post_Ssao Viewport_Post_Ssr Viewport_Post_Taa Viewport_Post_Light_Shafts
        Viewport_Post_Auto_Exposure Viewport_Post_Bloom Viewport_Post_Glow Viewport_Post_Fxaa
        Viewport_Post_Color_Grading Viewport_Post_Tone_Correction Viewport_Post_Effects
        Viewport_Map_Lighting Viewport_Render_Mode Viewport_ToneMap Viewport_ToneMap_Exposure
        Viewport_ToneMap_White_Point Viewport_Post_Bloom_Strength Viewport_Post_Glow_Strength
        Viewport_Map_Lighting_Exposure_Scale Viewport_Post_Surface_View Viewport_Texturing_Mode
    }
    assert!(left.is_empty(), "{left:?}");
    settings
}

fn lighting(value: &Value) -> MapLighting {
    let mut lighting = MapLighting {
        exposure: number(&value["Exposure"]),
        auto_exposure: is(&value["AutoExposure"]),
        middle_gray: number(&value["MiddleGray"]),
        reinhard_contrast: number(&value["ReinhardContrast"]),
        reinhard_white_balance: number(&value["ReinhardWhiteBalance"]),
        tone_map_mode: whole(&value["ToneMapMode"]),
        ..Default::default()
    };
    let (correction, theirs) = (&mut lighting.tone_correction, &value["ToneCorrection"]);
    correction.is_enabled = is(&theirs["Enabled"]);
    correction.brightness = vector3(&theirs["Brightness"]);
    correction.contrast = vector3(&theirs["Contrast"]);
    correction.saturation = number(&theirs["Saturation"]);
    correction.hue = number(&theirs["Hue"]);
    let effects = &mut lighting.post_effects;
    let adapt = &mut effects.auto_exposure;
    [adapt.adaption_min, adapt.adaption_max, adapt.light_adapt_speed, adapt.dark_adapt_speed, adapt.center_weight] =
        numbers(&value["Adapt"]);
    let bloom = &mut effects.bloom;
    bloom.is_enabled = is(&value["Bloom"]["Enabled"]);
    bloom.num_levels = whole(&value["Bloom"]["NumLevels"]);
    [bloom.luminance, bloom.threshold, bloom.alpha, bloom.gaussian_radius_scale, bloom.saturate_control] =
        numbers(&value["Bloom"]["Numbers"]);
    let glow = &mut effects.glow;
    glow.is_enabled = is(&value["Glow"]["Enabled"]);
    glow.num_levels = whole(&value["Glow"]["NumLevels"]);
    [glow.blur_smoothness, glow.blur_sample_scale, glow.blur_rgb_scale] = numbers(&value["Glow"]["Numbers"]);
    let smooth = &mut effects.anti_alias;
    smooth.is_enabled = is(&value["Fxaa"]["Enabled"]);
    [smooth.fxaa_alpha, smooth.fxaa_reduce_min, smooth.fxaa_reduce_mul, smooth.fxaa_span_max] =
        numbers(&value["Fxaa"]["Numbers"]);
    let (grading, theirs) = (&mut effects.color_grading, &value["Grading"]);
    grading.is_enabled = is(&theirs["Enabled"]);
    grading.lut_source_id = whole(&theirs["LutSourceId"]);
    grading.next_lut_source_id = whole(&theirs["NextLutSourceId"]);
    grading.blend = number(&theirs["Blend"]);
    lighting
}

fn upload(gpu: &Gpu, number: usize, bytes: &[u8]) -> TextureView {
    let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    let view = create_texture(gpu, "test", [WIDTH, HEIGHT], SCENE_FORMATS[number], usage).unwrap();
    let texture = view.texture();
    let bytes_per_row = Some(bytes.len() as u32 / HEIGHT);
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row, rows_per_image: None };
    gpu.queue.write_texture(texture.as_image_copy(), bytes, layout, texture.size());
    view
}

#[test]
fn pictures_end_as_in_the_csharp() {
    let Some((_alone, gpu)) = memory_tests::gpu() else { return };
    let textures = TableSizes { textures: 8, cubes: 4, volumes: 4, fill_up: false };
    let sizes = SceneSizes { instances: 8, grass: 8, materials: 64, bones: 8, textures };
    let resources = SceneResources::new(&gpu, sizes, &[scene_pipeline::SHADERS, SHADERS]).unwrap();
    let luts = Arc::new(luts().0.unwrap());
    let mut bytes = include_bytes!(fixture!("cases.bin")).as_slice();
    let mut take = |count: u32| {
        let (part, rest) = bytes.split_at(count as usize);
        bytes = rest;
        part
    };
    let state_buffer = create_buffer(&gpu, "state", 16, wgpu::BufferUsages::COPY_SRC).unwrap();
    let identity = Matrix4x4::IDENTITY;
    let mut kinds = [0; 2];
    for (line, case) in (1..).zip(include_str!(fixture!("cases.jsonl")).lines()) {
        let case: Value = serde_json::from_str(case).unwrap();
        let pixels = WIDTH * HEIGHT;
        let [color, surface] = [0, 1].map(|_| take(pixels * 8));
        let [indirect, reflection, glow] = [0, 1, 2].map(|_| take(pixels * 4));
        let before = take(pixels * 8);
        let states = [take(16), take(16)];
        let expected = take(pixels * 4);

        let settings = settings(&case["Settings"]);
        let lighting = (!case["Lighting"].is_null()).then(|| lighting(&case["Lighting"]));
        let game: ProjectType = serde_json::from_value(case["Game"].clone()).unwrap();
        let input = FrameInput {
            view: CameraView {
                mode: ViewMode::Perspective,
                rect: ViewportRect { x: 0, y: 0, width: WIDTH as i32, height: HEIGHT as i32 },
                position: Vector3::ZERO,
                forward: Vector3::UNIT_Z,
                view: identity,
                drawn_view: identity,
                projection: identity,
                view_projection: identity,
                is_slicing: false,
            },
            focus_distance: 1.0,
            settings: &settings,
            game,
            is_map_editor: is(&case["IsMapEditor"]),
            lighting: lighting.as_ref(),
            part_lighting: &[],
            lights: &[],
            luts: Some(MapLuts { luts: &luts, area: case["Area"].as_str().unwrap() }),
            tables: LightTables::default(),
            material_time: 0.0,
            nav_volume_slice: NavVolumeSlice::default(),
            env_map: 0,
            cube_texture: &|_| None,
        };
        let mut frame = Frame::new(&input);
        frame.can_glow = is(&case["Glows"]);

        let mut finish = Finish::new(&resources).unwrap();
        let seconds = number(&case["Seconds"]);
        let exposure = AutoExposure::with_clock(&resources, Box::new(move |_| seconds)).unwrap();
        let watch = exposure.watch();
        finish.chain.add(Box::new(exposure));
        finish.chain.add(Box::new(Bloom::new(&resources).unwrap()));
        finish.chain.add(Box::new(Bloom::of_glow(&resources).unwrap()));
        let state = Arc::new(Mutex::new(None));
        finish.chain.add(Box::new(TakeState(state.clone())));
        finish.chain.add(Box::new(SurfaceView::new(&resources).unwrap()));
        let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
        let output = create_texture(&gpu, "output", [WIDTH, HEIGHT], TARGET_FORMAT, usage).unwrap();
        for (light, expected) in [before, color].into_iter().zip(states) {
            let parts = [light, surface, indirect, reflection, glow];
            let target = SceneTarget::of(&gpu, std::array::from_fn(|number| upload(&gpu, number, parts[number])));
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            finish.draw(&mut encoder, &resources, &frame, &target, &output);
            // Not where nothing measures the light
            let is_measured = expected.iter().any(|&byte| byte != 0);
            let exposure: Option<wgpu::Buffer> = state.lock().unwrap().take().filter(|_| is_measured);
            if let Some(exposure) = &exposure {
                encoder.copy_buffer_to_buffer(exposure, 0, &state_buffer, 0, 16);
            }
            gpu.queue.submit([encoder.finish()]);
            assert!(gpu.wait());
            if exposure.is_none() {
                assert_eq!(watch.get(), None, "line {line}");
                continue;
            }
            let read =
                |bytes: &[u8]| [0, 1, 2, 3].map(|at| f32::from_le_bytes(*bytes[at * 4..].first_chunk().unwrap()));
            let (ours, theirs) = (read(&read_buffer(&gpu, &state_buffer, 0..16).unwrap()), read(expected));
            let is_close = ours.iter().zip(theirs).all(|(ours, theirs)| (ours - theirs).abs() < 2e-4);
            assert!(is_close, "line {line}: {ours:?} {theirs:?}");
            let shown = watch.get().map(|state| [state.ev, state.target, state.mean, 1.0]);
            assert_eq!(shown, Some(ours), "line {line}");
            // Another picture is wanted while it still moves
            let adapt = lighting.as_ref().unwrap().post_effects.auto_exposure;
            let speed = if ours[1] < ours[0] { adapt.light_adapt_speed } else { adapt.dark_adapt_speed };
            let moves = (ours[1] - ours[0]).abs() > 0.005 && speed > 0.0;
            assert_eq!(finish.chain.again.take(), moves, "line {line}");
            kinds[usize::from(moves)] += 1;
        }

        let mut ran = finish.chain.ran.clone();
        ran.retain(|name| *name != TakeState::NAME);
        assert_eq!(serde_json::json!(ran), case["Ran"], "line {line}");
        let ours = read_texture(&gpu, output.texture()).unwrap().bytes;
        let differs = ours.iter().zip(expected).map(|(ours, theirs)| ours.abs_diff(*theirs)).max().unwrap();
        assert!(differs <= 2, "line {line} differs by {differs}: {case}");
    }
    assert!(bytes.is_empty());
    assert!(kinds.iter().all(|&count| count > 3), "{kinds:?}");
}

/// Keeps the buffer of the exposure
struct TakeState(Arc<Mutex<Option<wgpu::Buffer>>>);

impl TakeState {
    const NAME: &'static str = "takes the state";
}

impl scene_pipeline::PostPass for TakeState {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn kind(&self) -> scene_pipeline::PostKind {
        scene_pipeline::PostKind::Measures
    }

    fn is_active(&self, _frame: &Frame) -> bool {
        true
    }

    fn run(&mut self, draw: &mut scene_pipeline::PostDraw) -> Option<scene_pipeline::Addition> {
        *self.0.lock().unwrap() = Some(draw.found.exposure.clone());
        None
    }
}
