//! Metering, colour grading and displayed pictures from `parity-app/Generators/RendererPostTonemap.cs`.

use std::sync::Arc;

use sb_containers::ReadOptions;
use sb_contract::ProjectType;
use sb_project::vfs::VfsPath;
use serde_json::Value;
use wgpu::TextureUsages;

use super::bloom::{Filter, Source};
use super::exposure::Meter;
use super::fxaa::Fxaa;
use super::post_reference::{input, resources, settings, shader};
use super::surface::Surface;
use crate::gpu_core::{memory_tests, read_buffer, read_texture};
use crate::parity_pictures::{is, number, vector3, whole, Pictures};
use crate::presenter::TARGET_FORMAT;
use crate::scene_pipeline::{
    chain::PostChain, target::texture, tone_map::ToneMap, ColorGradingLuts, Frame, LightingProfile, LutFiles,
    MapLighting, SceneTarget, SCENE_FORMATS,
};

macro_rules! fixture {
    ($name:literal) => {
        concat!("../../../tests/fixtures/post_tonemap/", $name)
    };
}

const WIDTH: u32 = 20;
const HEIGHT: u32 = 14;

fn numbers<const N: usize>(value: &Value) -> [f32; N] {
    std::array::from_fn(|at| number(&value[at]))
}

#[test]
fn shaders_read_what_is_written() {
    shader("ToneMap", Some(("ToneMapParams", 0, 6)));
    shader("AutoExposure", Some(("ExposureParams", 0, 3)));
    shader("Bloom", Some(("BloomParams", 0, 3)));
    shader("Fxaa", None);
    shader("SurfaceView", None);
}

/// With the paths of those that can't be read
fn luts() -> (Option<Arc<ColorGradingLuts>>, Vec<String>) {
    let mut failed = Vec::new();
    let read = |path: &VfsPath| {
        Ok(match path.as_str() {
            "/map/m10/common/m10_cgrading.tpf.dcx" => Some(include_bytes!(fixture!("luts/m10.tpf")).as_slice().into()),
            "/map/m21/common/m21_cgrading.tpf.dcx" => Some(include_bytes!(fixture!("luts/m21.tpf")).as_slice().into()),
            "/map/m60/common/m60_cgrading.tpf.dcx" => Some(include_bytes!(fixture!("luts/m60.tpf")).as_slice().into()),
            _ => None,
        })
    };
    let luts = ColorGradingLuts::load_from(LutFiles::InCommon, &ReadOptions::default(), read, |path, _| {
        failed.push(path.to_owned())
    });
    (luts, failed)
}

#[test]
fn tables_of_colours() {
    let expected: Value = serde_json::from_str(include_str!(fixture!("luts.json"))).unwrap();
    let (luts, failed) = luts();
    let luts = luts.unwrap();
    assert_eq!(serde_json::json!(failed), expected["Failed"]);
    let entries = expected["Entries"].as_array().unwrap();
    for (slot, entry) in entries.iter().enumerate() {
        assert_eq!(luts.owner(slot as u32, whole(&entry["Id"])), entry["Owner"].as_str());
    }
    assert_eq!(luts.width(), 16 * entries.len() as u32);
    assert_eq!(luts.pixels().len(), luts.width() as usize * 256 * 4);
    let sum = luts.pixels().iter().fold(0u64, |sum, &value| sum.wrapping_mul(31).wrapping_add(value.into()));
    assert_eq!(sum.to_string(), expected["Atlas"]);
    for case in expected["Found"].as_array().unwrap() {
        let find = |own| luts.find(case["Area"].as_str().unwrap(), whole(&case["Id"]), own).map_or(-1, |at| at as i32);
        assert_eq!([find(false), find(true)], [whole(&case["Place"]), whole(&case["Own"])], "{case}");
    }
    assert_eq!(
        ColorGradingLuts::load_from(LutFiles::InArea, &ReadOptions::default(), |_| Ok(None), |_, _| panic!()),
        None
    );
    assert_eq!(
        ColorGradingLuts::load_from(LutFiles::None, &ReadOptions::default(), |_| panic!(), |_, _| panic!()),
        None
    );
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

#[test]
fn pictures_end_as_in_the_csharp() {
    let Some((_alone, gpu)) = memory_tests::gpu() else { return };
    let resources = resources(&gpu);
    let pictures = Pictures::new(&resources);
    let luts = luts().0.unwrap();
    let mut bytes = include_bytes!(fixture!("cases.bin")).as_slice();
    let mut take = |count: u32| {
        let (part, rest) = bytes.split_at(count as usize);
        bytes = rest;
        part
    };
    let mut kinds = [0; 2];
    let cases = include_str!(fixture!("cases.jsonl"));
    for (line, case) in (1..).zip(cases.lines()) {
        let case: Value = serde_json::from_str(case).unwrap();
        let pixels = WIDTH * HEIGHT;
        let [color, surface] = [0, 1].map(|_| take(pixels * 8));
        let [indirect, reflection, glow] = [0, 1, 2].map(|_| take(pixels * 4));
        let before = take(pixels * 8);
        let states = [take(16), take(16)];
        let expected = take(pixels * 4);

        let settings = settings(&case["Settings"]);
        let game: ProjectType = serde_json::from_value(case["Game"].clone()).unwrap();
        let mut lighting = (!case["Lighting"].is_null()).then(|| lighting(&case["Lighting"]));
        if let Some(light) = &mut lighting {
            light.grading = luts.resolve(
                case["Area"].as_str().unwrap(),
                &light.post_effects.color_grading,
                LightingProfile::of(game).lut_own_area_only,
            );
        }
        let mut input = input([WIDTH, HEIGHT], game, &settings, lighting.as_ref(), None);
        input.is_map_editor = is(&case["IsMapEditor"]);
        let mut frame = Frame::new(&input);
        frame.can_glow = is(&case["Glows"]);

        let mut chain = PostChain::default();
        let mut meter = Meter::new(&resources).unwrap();
        meter.frame_seconds = Some(number(&case["Seconds"]));
        let probe = meter.probe.clone();
        let state = meter.state.clone();
        chain.add(Box::new(meter));
        for source in [Source::Bloom, Source::Glow] {
            chain.add(Box::new(Filter::new(&resources, &state, source).unwrap()));
        }
        chain.add(Box::new(Surface::new(&resources, Default::default()).unwrap()));
        let mut tone = ToneMap::new(&resources, state.clone()).unwrap();
        let mut fxaa = Fxaa::new(&resources).unwrap();
        let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
        let output = texture(&gpu, "output", [WIDTH, HEIGHT], TARGET_FORMAT, usage).unwrap();
        for (light, expected) in [before, color].into_iter().zip(states) {
            let parts = [light, surface, indirect, reflection, glow];
            let target = SceneTarget::of(
                &gpu,
                std::array::from_fn(|at| pictures.upload(SCENE_FORMATS[at], [WIDTH, HEIGHT], parts[at])),
            );
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            let finished = chain.run(&mut encoder, &resources, &frame, &target);
            let intermediate = fxaa.image(&resources, &frame);
            tone.draw(&mut encoder, &resources, &frame, &finished, intermediate.as_ref().unwrap_or(&output));
            if let Some(source) = intermediate {
                fxaa.draw(&mut encoder, &resources, &frame, &source, &output);
                chain.ran.push("FXAA");
            }
            gpu.queue.submit([encoder.finish()]);
            assert!(gpu.wait());
            if expected.iter().all(|&byte| byte == 0) {
                assert_eq!(probe.reading(), None, "line {line}");
                continue;
            }
            let read =
                |bytes: &[u8]| [0, 1, 2, 3].map(|at| f32::from_le_bytes(*bytes[at * 4..].first_chunk().unwrap()));
            let (ours, theirs) = (read(&read_buffer(&gpu, &state, 0..16).unwrap()), read(expected));
            let is_close = ours.iter().zip(theirs).all(|(ours, theirs)| (ours - theirs).abs() < 2e-4);
            assert!(is_close, "line {line}: {ours:?} {theirs:?}");
            let shown = probe.reading().map(|state| [state.ev, state.target_ev, state.mean_log, 1.0]);
            assert_eq!(shown, Some(ours), "line {line}");
            // Another picture is wanted while it still moves
            let adapt = lighting.as_ref().unwrap().post_effects.auto_exposure;
            let speed = if ours[1] < ours[0] { adapt.light_adapt_speed } else { adapt.dark_adapt_speed };
            let moves = (ours[1] - ours[0]).abs() > 0.005 && speed > 0.0;
            assert_eq!(probe.adapting(), moves, "line {line}");
            kinds[usize::from(moves)] += 1;
        }

        assert_eq!(serde_json::json!(chain.ran), case["Ran"], "line {line}");
        let ours = read_texture(&gpu, output.texture()).unwrap().bytes;
        assert_eq!(ours.len(), expected.len());
        let differs = ours.iter().zip(expected).map(|(ours, theirs)| ours.abs_diff(*theirs)).max().unwrap();
        assert!(differs <= 2, "line {line} differs by {differs}: {case}");
    }
    assert_eq!(cases.lines().count(), 48);
    assert!(bytes.is_empty());
    assert_eq!(gpu.errors(), Vec::<String>::new());
    assert!(kinds.iter().all(|&count| count > 3), "{kinds:?}");
}
