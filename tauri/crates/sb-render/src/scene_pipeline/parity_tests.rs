//! That shaders are told the same of a frame as by the C#, and that they read it at the right places. The files are made by
//! `parity-app/Generators/RendererScenePipeline.cs`. No graphics card is needed.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Debug;

use sb_contract::ProjectType;
use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};
use sb_settings::ViewportSettings;
use sb_viewport::{CameraView, ViewMode, ViewportRect};
use serde_json::Value;

use super::*;
use crate::gpu_core::{self, check_shader, layouts_of, ShaderFile, ShaderKey};

macro_rules! lines {
    ($name:literal) => {
        lines(include_str!(concat!("../../tests/fixtures/scene_pipeline/", $name, ".jsonl")))
    };
}

fn lines(text: &str) -> Vec<Value> {
    text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

fn number(value: &Value) -> f32 {
    value.as_f64().unwrap_or_else(|| panic!("{value}")) as f32
}

fn whole(value: &Value) -> u32 {
    value.as_u64().unwrap_or_else(|| panic!("{value}")) as u32
}

fn is(value: &Value) -> bool {
    value.as_bool().unwrap_or_else(|| panic!("{value}"))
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
    let v: Vec<f32> = value.as_array().unwrap().iter().map(number).collect();
    Matrix4x4::from_rows([0, 4, 8, 12].map(|i| Vector4::new(v[i], v[i + 1], v[i + 2], v[i + 3])))
}

fn all(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().unwrap().iter()
}

fn game(value: &Value) -> ProjectType {
    serde_json::from_value(value.clone()).unwrap()
}

fn plain(name: &str) -> String {
    name.replace('_', "").to_lowercase()
}

type Fields = Vec<(&'static str, u64, u64)>;

/// Where each of the C# fields begins, by its plain name, and the size of all
fn csharp(layout: &Value) -> (HashMap<String, u64>, u64) {
    let mut starts: HashMap<String, u64> =
        all(layout).map(|field| (plain(field["Name"].as_str().unwrap()), field["Start"].as_u64().unwrap())).collect();
    let size = starts.remove("").unwrap();
    (starts, size)
}

/// Other names, and what are arrays here
fn csharp_name(name: &str) -> String {
    match name {
        "color" => "color".to_owned(),
        "specular_color" => "speccolor".to_owned(),
        "shadow_matrix" => "shadowmatrix0".to_owned(),
        "model_lights" => "modellight0".to_owned(),
        "env_specular_textures" => "envspecular0".to_owned(),
        _ => plain(name),
    }
}

#[test]
fn fields_are_where_those_of_the_csharp_are() {
    let layouts = lines!("layouts");
    let records: [(Fields, u64, u64); 3] = [
        // The cursor, 16 bytes after the eye, isn't here
        (SceneParams::fields(), SceneParams::SIZE, 16),
        (LightingSet::fields(), LightingSet::SIZE, 0),
        (DirectionalLightRecord::fields(), DirectionalLightRecord::SIZE, 0),
    ];
    for ((fields, size, gone), layout) in records.into_iter().zip(&layouts) {
        let (starts, csharp_size) = csharp(layout);
        assert_eq!(size + gone, csharp_size);
        for (name, start, _) in fields.iter().filter(|(name, ..)| !name.starts_with('_')) {
            let gone = if *start > 128 + 15 { gone } else { 0 };
            assert_eq!(starts.get(&csharp_name(name)), Some(&(start + gone)), "{name}");
        }
    }
}

#[test]
fn shaders_read_what_is_written() {
    const PROBE: ShaderFile = (
        "Probe.wgsl",
        "#include \"SceneParams.wgsl\"
        #include \"SceneLighting.wgsl\"
        #include \"SceneTextures.wgsl\"
        @fragment fn fs_main() -> @location(0) vec4<f32> {
            return sceneparam.eye + lightingSets[0].sun.direction + textureLoad(sceneColor, vec2<i32>(0), 0);
        }",
    );
    let files = [gpu_core::SHADERS, SHADERS, &[PROBE]];
    check_shader(&files, &ShaderKey::new("Probe")).unwrap();
    for name in [
        "ToneMap",
        "SurfaceView",
        "Bloom",
        "AutoExposure",
        "Fxaa",
        "SnapDepth",
        "IconOcclusion",
        "Ssao",
        "Ssr",
        "Taa",
        "LightShaft",
        "Downsample",
        "FogBuild",
        "DistanceFog",
        "VolumetricFog",
    ] {
        check_shader(&files, &ShaderKey::new(name)).unwrap();
    }

    let layouts = layouts_of(&files, &ShaderKey::new("Probe")).unwrap();
    let records: [(&str, Fields, u64); 4] = [
        ("sceneParams", SceneParams::fields(), SceneParams::SIZE),
        ("sceneLight", LightRecord::fields(), LightRecord::SIZE),
        ("sceneLighting", LightingSet::fields(), LightingSet::SIZE),
        ("directionalLight", DirectionalLightRecord::fields(), DirectionalLightRecord::SIZE),
    ];
    for (name, fields, size) in records {
        let (members, shader_size) = layouts.get(name).unwrap_or_else(|| panic!("{name} of {:?}", layouts.keys()));
        // What is only there to fill it up can be of other sizes, or left out at the end
        let is_named = |name: &str| !name.starts_with('_') && !plain(name).contains("pad");
        let ours: Vec<u64> = fields.iter().filter(|field| is_named(field.0)).map(|field| field.1).collect();
        // WGSL has no arrays of single numbers there, so an array here is several fields
        let is_later = |name: &str| name.starts_with("envSpecular") && name.ends_with(['1', '2', '3']);
        let theirs = members.iter().filter(|member| is_named(&member.0) && !is_later(&member.0));
        let theirs: Vec<u64> = theirs.map(|member| member.1).collect();
        assert_eq!((ours, size), (theirs, *shader_size), "{name}: {members:?}");
    }
}

/// The numbers and switches in what `{:#?}` writes, each with its path
fn flat(value: &impl Debug) -> BTreeMap<String, f64> {
    let mut path: Vec<String> = Vec::new();
    let mut result = BTreeMap::new();
    for line in format!("{value:#?}").lines().skip(1).map(str::trim) {
        if line.starts_with(['}', ')', ']']) {
            path.pop();
            continue;
        }
        let (name, value) = line.split_once(": ").unwrap_or(("", line));
        if value.ends_with(['{', '(', '[']) {
            path.push(name.to_owned());
            continue;
        }
        let value = value.trim_end_matches(',');
        let value = value.parse::<bool>().map(|on| f64::from(u8::from(on))).or_else(|_| value.parse());
        if let Ok(value) = value {
            result.insert(
                path.iter().map(String::as_str).chain([name]).map(csharp_path).collect::<Vec<_>>().join("."),
                value,
            );
        }
    }
    result
}

fn csharp_path(name: &str) -> String {
    match name {
        "is_enabled" => "enabled".to_owned(),
        "follows_camera" => "followcamera".to_owned(),
        "is_exponential" => "exponential".to_owned(),
        "kind" => "type".to_owned(),
        _ => plain(name),
    }
}

#[test]
fn defaults_are_the_same() {
    // Who reads the files keeps the first two, and the tables of colours come with their package
    let left_out = ["lightsetid", "hours", "posteffects.colorgrading.slot", "posteffects.colorgrading.nextslot"];
    let expected: BTreeMap<String, f64> = lines!("defaults")
        .iter()
        .map(|line| (line["Name"].as_str().unwrap().to_lowercase(), f64::from(number(&line["Value"]))))
        .filter(|(name, _)| !left_out.contains(&name.as_str()))
        .collect();
    let ours = flat(&MapLighting::default());
    let ours: BTreeMap<String, f64> = ours.into_iter().map(|(name, value)| (name, f64::from(value as f32))).collect();
    assert!(expected.len() > 200);
    assert_eq!(ours, expected);
}

#[test]
fn games() {
    let games = lines!("games");
    assert!(games.len() > 10);
    for expected in &games {
        let game = game(&expected["Game"]);
        let render = RenderProfile::of(game);
        assert_eq!(format!("{:?}", render.family), expected["Family"], "{game:?}");
        let switches = [
            render.is_flver0,
            render.has_optimized_flver_load,
            render.has_matbins,
            render.has_matbin_texture_paths,
            render.has_gloss_in_specular(),
            render.is_metallic,
            render.has_des_materials,
            render.has_material_lighting_type,
            render.has_speed_tree_vertices,
            render.has_vertex_alpha_opacity,
        ];
        assert_eq!(serde_json::json!(switches), expected["Render"], "{game:?}");

        let lighting = LightingProfile::of(game);
        let switches = [
            lighting.is_supported,
            lighting.has_draw_param_lighting,
            lighting.has_ssr,
            lighting.has_volumetric_fog,
            lighting.has_gs_light_shaft,
            lighting.has_taa,
            lighting.has_timezones,
            lighting.has_light_probes,
            lighting.has_dol_lightmaps,
            lighting.map_lights_only,
            lighting.lut_own_area_only,
            lighting.bloodborne_tone_map,
        ];
        assert_eq!(serde_json::json!(switches), expected["Lighting"], "{game:?}");
        assert_eq!(format!("{:?}", lighting.exposure), expected["Exposure"], "{game:?}");
        let scales = [lighting.lightmap_scale, lighting.fog_density_scale, lighting.bloom_scale];
        assert_eq!(scales.to_vec(), all(&expected["Scales"]).map(number).collect::<Vec<_>>(), "{game:?}");
        let mut texts = lighting.shared_files.to_vec();
        texts.extend([lighting.exposure_field(), lighting.auto_exposure_field()]);
        assert_eq!(serde_json::json!(texts), expected["Texts"], "{game:?}");
        assert_eq!(serde_json::json!(lighting.luts.path(7)), expected["Lut"], "{game:?}");
        let effects = lighting.default_effects();
        let switches = [effects.ssr.is_enabled, effects.volumetric_fog.is_enabled, effects.light_shaft.is_enabled];
        assert_eq!(serde_json::json!(switches), expected["Effects"], "{game:?}");
        assert_eq!(effects.anti_alias.kind, whole(&expected["AntiAlias"]) as i32, "{game:?}");
    }
}

#[test]
fn times_of_day() {
    let cases = lines!("timezones");
    assert_eq!(MapLighting::TIME_KEYS.to_vec(), all(&cases[0]["Keys"]).map(number).collect::<Vec<_>>());
    assert_eq!(serde_json::json!(MapLighting::TIMEZONE_NAMES), cases[0]["Names"]);
    for case in &cases[1..] {
        let expected = (whole(&case["From"]) as usize, whole(&case["To"]) as usize, number(&case["Ratio"]));
        assert_eq!(MapLighting::timezones_at(number(&case["Hour"])), expected, "{case}");
    }
}

fn lighting(value: &Value) -> Option<MapLighting> {
    if value.is_null() {
        return None;
    }
    let light = |number: usize| {
        let light = &value["Lights"][number];
        DirectionalLight {
            angle: vector2(&light["Angle"]),
            diffuse: vector4(&light["Diffuse"]),
            specular: vector4(&light["Specular"]),
            is_enabled: is(&light["Enabled"]),
            follows_camera: is(&light["FollowCamera"]),
        }
    };
    let mut result = MapLighting {
        models: lighting(&value["Models"]).map(Box::new),
        sun: light(0),
        light1: light(1),
        local_light1: light(2),
        local_light2: light(3),
        hemi_up: vector4(&value["HemiUp"]),
        hemi_down: vector4(&value["HemiDown"]),
        exposure: number(&value["Exposure"]),
        env_map_saturate: number(&value["EnvMapSaturate"]),
        env_map_scale: vector4(&value["EnvMapScale"]),
        background_color: vector4(&value["BackgroundColor"]),
        ..Default::default()
    };
    result.shadow.density = number(&value["Density"]);
    result.post_effects.anti_alias.jitter_count = value["JitterCount"].as_i64().unwrap() as i32;
    let wet = &value["Wet"];
    result.post_effects.wet = Wet {
        override_albedo: vector4(&wet["OverrideAlbedo"]),
        override_shininess: number(&wet["OverrideShininess"]),
        albedo_rate: number(&wet["AlbedoRate"]),
        shininess_rate: number(&wet["ShininessRate"]),
        wetness: number(&wet["Wetness"]),
    };
    let env = &value["Env"];
    result.env = EnvLighting {
        is_enabled: is(&env["Enabled"]),
        diffuse_texture: Some("a".to_owned()),
        diffuse_color: vector4(&env["DiffuseColor"]),
        specular_color: vector4(&env["SpecularColor"]),
        ..Default::default()
    };
    Some(result)
}

fn light(value: &Value) -> SceneLight {
    SceneLight {
        kind: [LightKind::Directional, LightKind::Point, LightKind::Spot][whole(&value["Kind"]) as usize],
        is_enabled: is(&value["Enabled"]),
        position: vector3(&value["Position"]),
        direction: vector3(&value["Direction"]),
        color: vector3(&value["Color"]),
        intensity: number(&value["Intensity"]),
        range: number(&value["Range"]),
        fade_across_range: is(&value["FadeAcrossRange"]),
        full_strength_range: number(&value["FullStrengthRange"]),
        linear_fade: is(&value["LinearFade"]),
        inner_cone_angle: number(&value["Cone"][0]),
        outer_cone_angle: number(&value["Cone"][1]),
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
        Viewport_Enable_Texturing Viewport_Enable_Selection_Dithering Viewport_Enable_Selection_Tint
        Viewport_Camera_Light Viewport_Shadows Viewport_GI_Enable Viewport_GI_Auto_Exposure
        Viewport_GI_Normalize_Reflections Viewport_Map_Lighting Viewport_Map_Lighting_Hemi_Inside_Volumes
        Viewport_Map_Lighting_Model_Lights Viewport_Map_Lighting_Background
        Viewport_Map_DrawParam_Env_Lighting Viewport_Post_Effects Viewport_Post_Taa Viewport_Post_Wet
        Viewport_Post_Wet_Rain_Mask Viewport_Camera_Clip_Enabled Viewport_Wireframe_Only
        Viewport_Material_Layer_Blending Viewport_Material_Unlit Viewport_Material_Wind
        Viewport_Material_Emissive Viewport_Selection_Tint_Color Viewport_Untextured_Selection_Tint_Color
        Viewport_Selection_Outline_Color Viewport_Scene_Sun_Color Viewport_Camera_Light_Color
        Viewport_Wireframe_Line_Color Viewport_Bg_Color Viewport_Scene_Light_Direction
        Viewport_Selection_Tint_Strength Viewport_Scene_Sun_Intensity Viewport_Scene_Direct_Light_Mult
        Viewport_Scene_Indirect_Light_Mult Viewport_Scene_Brightness Viewport_Camera_Light_Intensity
        Viewport_Camera_Light_Range Viewport_Shadow_Strength Viewport_Collision_Opacity
        Viewport_GI_Intensity Viewport_Map_Lighting_Exposure_Scale Viewport_Map_Lights_Only_Base_Scale
        Viewport_Flat_Model_Brightness Viewport_Flat_Model_Saturation Viewport_Selection_Dither_Opacity
        Viewport_Camera_Clip_Radius Viewport_Wireframe_Line_Opacity Viewport_Wireframe_Line_Width
        Viewport_Wind_Direction Viewport_Wind_Strength Viewport_Render_Mode Viewport_Texturing_Mode
        Viewport_Lighting_Debug_View
    }
    assert!(left.is_empty(), "{left:?}");
    settings
}

fn words(hex: &str) -> Vec<u32> {
    let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
    (0..hex.len()).step_by(8).map(|at| u32::from_le_bytes([0, 2, 4, 6].map(|i| byte(at + i)))).collect()
}

/// Sines and cosines differ in the last bits, and so does what is made of them
fn is_close(a: u32, b: u32) -> bool {
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    a == b || (x - y).abs() <= 1e-6 * x.abs().max(1.0)
}

fn compare(what: &str, fields: &Fields, ours: &[u8], expected: &[u32], is_left_out: impl Fn(&str) -> bool) {
    let ours: Vec<u32> = ours.as_chunks().0.iter().copied().map(u32::from_le_bytes).collect();
    assert_eq!(ours.len(), expected.len());
    for (name, start, size) in fields.iter().filter(|field| !is_left_out(field.0)) {
        let range = (*start / 4) as usize..((start + size) / 4) as usize;
        let differs = ours[range.clone()].iter().zip(&expected[range.clone()]).any(|(a, b)| !is_close(*a, *b));
        let show = |words: &[u32]| words.iter().map(|&bits| f32::from_bits(bits)).collect::<Vec<_>>();
        assert!(!differs, "{what} {name}\n{:?}\n{:?}", show(&ours[range.clone()]), show(&expected[range]));
    }
}

#[test]
fn shaders_are_told_the_same_of_a_frame() {
    // The passes that draw them fill these
    let is_of_a_pass = |name: &str| {
        let is_shadow = name.contains("shadow") && name != "shadow_strength";
        is_shadow || ["fog_", "rain_", "light_cluster", "_"].iter().any(|start| name.starts_with(start))
    };
    let cases = lines!("frames");
    let mut seen = [0; 6];
    for (number_, case) in cases.iter().enumerate() {
        let what = format!("line {}", number_ + 1);
        let mut expected = words(case["Params"].as_str().unwrap());
        expected.drain(36..40);
        let fields = SceneParams::fields();
        let at = |name: &str| (fields.iter().find(|field| field.0 == name).unwrap().1 / 4) as usize;

        let settings = settings(&case["Settings"]);
        let (projection, view) = (matrix(&case["Projection"]), matrix(&case["View"]));
        let map_lighting = lighting(&case["Lighting"]);
        let parts: Vec<MapLighting> = all(&case["Parts"]).filter_map(lighting).collect();
        let lights: Vec<SceneLight> = all(&case["Lights"]).map(light).collect();
        let range = |start: &Value, count: &Value| TableRange { start: whole(start), count: whole(count) };
        let volumes = &case["Volumes"];
        let map_lights = &case["MapLights"];
        let input = FrameInput {
            view: CameraView {
                mode: ViewMode::Perspective,
                rect: ViewportRect {
                    x: 0,
                    y: 0,
                    width: whole(&case["Size"][0]) as i32,
                    height: whole(&case["Size"][1]) as i32,
                },
                position: vector3(&case["Eye"]),
                forward: Vector3::UNIT_Z,
                view,
                drawn_view: view,
                projection,
                view_projection: view * projection,
                is_slicing: false,
            },
            focus_distance: 10.0,
            settings: &settings,
            game: game(&case["Game"]),
            is_map_editor: is(&case["IsMapEditor"]),
            lighting: map_lighting.as_ref(),
            part_lighting: &parts,
            lights: &lights,
            tables: LightTables {
                volumes: (!volumes.is_null()).then(|| LightVolumes {
                    entries: range(&volumes["Start"], &volumes["Count"]),
                    auto_exposure: number(&volumes["AutoExposure"]),
                }),
                lights: (!map_lights.is_null()).then(|| range(&map_lights[0], &map_lights[1])),
                lightmaps: whole(&case["Lightmaps"]),
            },
            // The clock of the C# runs
            material_time: f32::from_bits(expected[at("material_time")]),
            nav_volume_slice: NavVolumeSlice { height: number(&case["Slice"]), flags: whole(&case["SliceFlags"]) },
            env_map: whole(&case["EnvMap"]),
            cube_texture: &|_| None,
        };
        let mut frame = Frame::new(&input);
        assert_eq!(frame.features.post_effects, is(&case["PostEffects"]), "{what}");
        if let Some(number) = case["Jitter"].as_u64() {
            frame.jitter(number);
        }
        for (ours, theirs) in frame.background.iter().zip(all(&case["Background"])) {
            assert!(is_close(ours.to_bits(), number(theirs).to_bits()), "{what}: {:?}", frame.background);
        }
        let is_left_out = |name: &str| {
            // The C# has the exposure of volumes also where there are none
            is_of_a_pass(name)
                || (name.starts_with("irradiance_volume") && name != "irradiance_volume_count" && volumes.is_null())
                || (name == "map_light_start" && frame.params.map_light_count == 0)
        };
        compare(&what, &fields, &frame.params.to_bytes(), &expected, is_left_out);
        let sets: Vec<Vec<u32>> = all(&case["Sets"]).map(|set| words(set.as_str().unwrap())).collect();
        assert_eq!(frame.lighting_sets.len(), sets.len(), "{what}");
        for (number, (ours, theirs)) in frame.lighting_sets.iter().zip(&sets).enumerate() {
            compare(&format!("{what}, set {number}"), &LightingSet::fields(), &ours.to_bytes(), theirs, |_| false);
        }
        let is_lit = frame.lighting.is_some();
        let kinds = [
            is_lit,
            is_lit && sets.len() > 1,
            !case["Jitter"].is_null(),
            frame.features.map_lights_only,
            frame.is_orthographic,
            frame.needs_rain_map(),
        ];
        seen.iter_mut().zip(kinds).for_each(|(seen, kind)| *seen += usize::from(kind));
    }
    assert!(seen.iter().all(|&seen| seen > 0), "{seen:?} of {}", cases.len());
}
