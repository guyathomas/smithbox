//! That the effects make the same of a picture as those of the C#, on the same software card. The files are made by
//! `parity-app/Generators/RendererPostScreenspace.cs`.

use half::f16;
use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};
use sb_settings::ViewportSettings;
use sb_viewport::{CameraView, ViewMode, ViewportRect};
use serde_json::Value;
use wgpu::{TextureFormat, TextureUsages, TextureView};

use super::light_shafts::LightShaftsParams;
use super::occlusion::AmbientOcclusionParams;
use super::reflections::ScreenReflectionsParams;
use super::temporal::TemporalSmoothingParams;
use super::*;
use crate::gpu_core::{self, check_shader, layouts_of, memory_tests, read_texture, Gpu, ShaderKey};
use crate::post_tonemap::{self, AutoExposure};
use crate::scene_core::{SceneResources, SceneSizes};
use crate::scene_pipeline::{
    self, create_texture, AntiAlias, Finish, Frame, FrameInput, LightShaft, LightTables, MapLighting, NavVolumeSlice,
    Record, SceneTarget, Ssao, Ssr, SCENE_FORMATS,
};
use crate::textures::TableSizes;

const WIDTH: u32 = 32;
const HEIGHT: u32 = 20;
const FRAMES: usize = 2;

#[test]
fn shaders_read_what_is_written() {
    let files = [gpu_core::SHADERS, scene_pipeline::SHADERS, SHADERS];
    let records = [
        ("AmbientOcclusion", "ambientOcclusionParams", AmbientOcclusionParams::fields(), AmbientOcclusionParams::SIZE),
        (
            "ScreenReflections",
            "screenReflectionsParams",
            ScreenReflectionsParams::fields(),
            ScreenReflectionsParams::SIZE,
        ),
        (
            "TemporalSmoothing",
            "temporalSmoothingParams",
            TemporalSmoothingParams::fields(),
            TemporalSmoothingParams::SIZE,
        ),
        ("LightShafts", "lightShaftsParams", LightShaftsParams::fields(), LightShaftsParams::SIZE),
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

fn number(value: &Value) -> f32 {
    value.as_f64().unwrap_or_else(|| panic!("{value}")) as f32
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
        Viewport_Post_Ssao Viewport_Post_Ssr Viewport_Post_Taa Viewport_Post_Light_Shafts
        Viewport_Post_Auto_Exposure Viewport_Post_Bloom Viewport_Post_Glow Viewport_Post_Fxaa
        Viewport_Post_Effects Viewport_Map_Lighting Viewport_Render_Mode Viewport_Post_Surface_View
        Viewport_Post_Ssao_Strength Viewport_Post_Ssr_Strength Viewport_Map_Lighting_Exposure_Scale
    }
    assert!(left.is_empty(), "{left:?}");
    settings
}

macro_rules! read {
    ($to:ident, $from:expr, $($field:ident: $name:literal $read:expr,)*) => {
        $($to.$field = $read(&$from[$name]);)*
    };
}

fn lighting(value: &Value) -> MapLighting {
    let is = |value: &Value| value.as_bool().unwrap();
    let whole = |value: &Value| value.as_i64().unwrap() as i32;
    let mut lighting = MapLighting::default();
    read! { lighting, value,
        exposure: "Exposure" number, auto_exposure: "AutoExposure" is, middle_gray: "MiddleGray" number,
    }
    lighting.sun.angle = vector2(&value["Sun"]);
    let effects = &mut lighting.post_effects;
    (effects.auto_exposure.light_adapt_speed, effects.auto_exposure.dark_adapt_speed) = (0.0, 0.0);
    let mut ssao = Ssao::default();
    read! { ssao, value["Ssao"],
        use_normal: "UseNormal" is, sample_offset: "SampleOffset" number, scale: "Scale" number, offset: "Offset" number,
        kernel_base_distance: "KernelBaseDistance" number, kernel_min: "KernelMin" number, kernel_max: "KernelMax" number,
        depth_fade_start: "DepthFadeStart" number, depth_fade_range: "DepthFadeRange" number,
        precision_depth: "PrecisionDepth" number, depth_reject_rate: "DepthRejectRate" number,
    }
    let mut ssr = Ssr::default();
    read! { ssr, value["Ssr"],
        is_enabled: "Enabled" is, shininess_reject_threshold: "ShininessRejectThreshold" number,
        depth_reject_threshold: "DepthRejectThreshold" number, fade_to_viewer_start: "FadeToViewerStart" number,
        fresnel_reject_threshold: "FresnelRejectThreshold" number, step_scale_min: "StepScaleMin" number,
        step_scale_max: "StepScaleMax" number, mip_scale: "MipScale" number, mip_offset: "MipOffset" number,
        depth_fade_range: "DepthFadeRange" number, crack_detect_factor: "CrackDetectFactor" number,
    }
    let mut smooth = AntiAlias::default();
    read! { smooth, value["AntiAlias"],
        is_enabled: "Enabled" is, kind: "Type" whole, feedback_weight: "FeedbackWeight" number,
        jitter_count: "JitterCount" whole, sharpen_intensity: "SharpenIntensity" number,
        sharpen_range_min: "SharpenRangeMin" number, sharpen_range_max: "SharpenRangeMax" number,
        border_depth: "BorderDepth" vector3, cancel_by_depth: "CancelByDepth" vector4,
    }
    let mut shaft = LightShaft::default();
    read! { shaft, value["LightShaft"],
        is_enabled: "Enabled" is, angle: "Angle" vector2, enable_ref_light: "EnableRefLight" is,
        mask_depth_threshold: "MaskDepthThreshold" number, sky_mask_size_angle: "SkyMaskSizeAngle" number,
        sky_mask_center_power: "SkyMaskCenterPower" number, sky_multiply_color: "SkyMultiplyColor" vector4,
        sky_add_color: "SkyAddColor" vector4, sky_color_saturate: "SkyColorSaturate" number,
        sky_color_threshold: "SkyColorThreshold" number,
        exposure_influence_add_color: "ExposureInfluenceAddColor" number,
        parallel_begin_angle: "ParallelBeginAngle" number, parallel_end_angle: "ParallelEndAngle" number,
        fade_out_begin_angle: "FadeOutBeginAngle" number, fade_out_end_angle: "FadeOutEndAngle" number,
        blur_range: "BlurRange" number, blur_range_parallel: "BlurRangeParallel" number,
        blur_falloff: "BlurFalloff" number, blur_count: "BlurCount" whole,
    }
    (effects.ssao, effects.ssr, effects.anti_alias, effects.light_shaft) = (ssao, ssr, smooth, shaft);
    lighting
}

fn upload(gpu: &Gpu, format: TextureFormat, bytes: &[u8]) -> TextureView {
    let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::COPY_SRC;
    let view = create_texture(gpu, "test", [WIDTH, HEIGHT], format, usage).unwrap();
    let texture = view.texture();
    let bytes_per_row = Some(bytes.len() as u32 / HEIGHT);
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row, rows_per_image: None };
    gpu.queue.write_texture(texture.as_image_copy(), bytes, layout, texture.size());
    view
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
fn effects_make_the_same_as_in_the_csharp() {
    let Some((_alone, gpu)) = memory_tests::gpu() else { return };
    let textures = TableSizes { textures: 8, cubes: 4, volumes: 4, fill_up: false };
    let sizes = SceneSizes { instances: 8, grass: 8, materials: 64, bones: 8, textures };
    let shaders = [scene_pipeline::SHADERS, SHADERS, post_tonemap::SHADERS];
    let resources = SceneResources::new(&gpu, sizes, &shaders).unwrap();
    let mut bytes = include_bytes!("../../tests/fixtures/post_screenspace/cases.bin").as_slice();
    let mut take = |size: u32| {
        let (part, rest) = bytes.split_at((WIDTH * HEIGHT * size) as usize);
        bytes = rest;
        part
    };
    let cases = include_str!("../../tests/fixtures/post_screenspace/cases.jsonl");
    // How often each was the only one that changed a picture
    let mut seen = [("SSAO", 0), ("SSR", 0), ("TAA", 0), ("Light Shafts", 0)];
    for (line, case) in (1..).zip(cases.lines()) {
        let case: Value = serde_json::from_str(case).unwrap();
        let [surface, indirect, reflection] = [take(8), take(4), take(4)];
        let settings = settings(&case["Settings"]);
        let lighting = (!case["Lighting"].is_null()).then(|| lighting(&case["Lighting"]));
        let game: ProjectType = serde_json::from_value(case["Game"].clone()).unwrap();

        let mut finish = Finish::new(&resources).unwrap();
        finish.chain.add(Box::new(AmbientOcclusion::new(&resources).unwrap()));
        finish.chain.add(Box::new(ScreenReflections::new(&resources).unwrap()));
        finish.chain.add(Box::new(TemporalSmoothing::new(&resources).unwrap()));
        finish.chain.add(Box::new(AutoExposure::new(&resources).unwrap()));
        finish.chain.add(Box::new(LightShafts::looking(&resources, -Vector3::UNIT_Z).unwrap()));

        let mut depths = Vec::new();
        for number in 0..FRAMES {
            let [light, depth, expected] = [take(8), take(4), take(8)];
            let shown = &case["Frames"][number];
            let (view, projection) = (matrix(&shown["View"]), matrix(&shown["Projection"]));
            let input = FrameInput {
                view: CameraView {
                    mode: ViewMode::Perspective,
                    rect: ViewportRect { x: 0, y: 0, width: WIDTH as i32, height: HEIGHT as i32 },
                    position: vector3(&shown["Eye"]),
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
                lighting: lighting.as_ref(),
                part_lighting: &[],
                lights: &[],
                luts: None,
                tables: LightTables::default(),
                material_time: 0.0,
                nav_volume_slice: NavVolumeSlice::default(),
                env_map: 0,
                cube_texture: &|_| None,
            };
            let mut frame = Frame::new(&input);
            if finish.chain.needs_jitter(&frame) {
                frame.jitter(number as u64);
            }
            depths.push(upload(&gpu, TextureFormat::R32Float, depth));
            let parts = [light, surface, indirect, reflection, &vec![0; indirect.len()]];
            let colors = std::array::from_fn(|at| upload(&gpu, SCENE_FORMATS[at], parts[at]));
            let target = SceneTarget::of(&gpu, colors).with_depths(&depths);
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            let finished = finish.chain.run(&mut encoder, &resources, &frame, &target);
            gpu.queue.submit([encoder.finish()]);
            assert_eq!(serde_json::json!(finish.chain.ran), shown["Ran"], "line {line}");
            let ours = read_texture(&gpu, finished.picture.texture()).unwrap().bytes;
            let apart = differs(&ours, expected, light);
            // The same up to how numbers are rounded, which an orthographic view makes the most of
            assert!(apart < 0.01, "line {line} frame {number} differs by {apart}: {:?}", finish.chain.ran);
            let is_seen = differs(light, expected, light) > 0.1;
            for (name, seen) in &mut seen {
                *seen += usize::from(is_seen && finish.chain.ran == [*name]);
            }
        }
    }
    assert!(bytes.is_empty());
    assert!(seen.iter().all(|(_, count)| *count >= 4), "{seen:?}");
}
