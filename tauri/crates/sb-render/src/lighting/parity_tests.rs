//! That the entries of the tables are those of the C#, and that shaders read them at the right places. The files are made by
//! `parity-app/Generators/RendererLighting.cs`. `tests/lighting.rs` has what needs a graphics card.

use std::collections::HashMap;

use sb_io::Vector3;
use serde_json::Value;

use super::clusters::ClusterParams;
use super::*;
use crate::gpu_core::{self, check_shader, layouts_of, ShaderFile, ShaderKey};
use crate::scene_core;
use crate::scene_pipeline::{self, LightKind, Record, SceneLight};

macro_rules! lines {
    ($name:literal) => {
        include_str!(concat!("../../tests/fixtures/lighting/", $name, ".jsonl"))
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
    };
}

fn vector(value: &Value) -> Vector3 {
    let [x, y, z] = [0, 1, 2].map(|i| number(&value[i]));
    Vector3::new(x, y, z)
}

fn number(value: &Value) -> f32 {
    value.as_f64().unwrap_or_else(|| panic!("{value}")) as f32
}

fn is(value: &Value) -> bool {
    value.as_bool().unwrap()
}

#[test]
fn lights_are_as_in_the_csharp() {
    let mut cones = 0;
    for (i, case) in lines!("lights").enumerate() {
        let light = MapLight {
            light: SceneLight {
                kind: [LightKind::Directional, LightKind::Point, LightKind::Spot]
                    [case["Kind"].as_u64().unwrap() as usize],
                is_enabled: true,
                position: vector(&case["Position"]),
                direction: vector(&case["Direction"]),
                color: vector(&case["Color"]),
                intensity: number(&case["Intensity"]),
                range: number(&case["Range"]),
                fade_across_range: is(&case["FadeAcrossRange"]),
                full_strength_range: number(&case["FullStrengthRange"]),
                linear_fade: is(&case["LinearFade"]),
                inner_cone_angle: number(&case["InnerConeAngleDegrees"]),
                outer_cone_angle: number(&case["OuterConeAngleDegrees"]),
            },
            horizontal_axis: vector(&case["Axis"]),
            horizontal_cone_angle: Some(number(&case["Horizontal"])),
            specular_color: (!case["Specular"].is_null()).then(|| vector(&case["Specular"])),
            specular_intensity: case["SpecularIntensity"].as_f64().map(|number| number as f32),
        };
        let record = light.record();
        cones += usize::from(record.shape.w > 0.0);
        let hex = case["Bytes"].as_str().unwrap();
        let theirs: Vec<u8> =
            (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
        let ours = record.to_bytes();
        assert_eq!(ours.len(), theirs.len());
        for (at, (a, b)) in ours.chunks(4).zip(theirs.chunks(4)).enumerate() {
            let [a, b] = [a, b].map(|bytes| f32::from_le_bytes(bytes.try_into().unwrap()));
            // Sines and the like differ in the last places
            assert!((a - b).abs() <= 1e-5 * a.abs().max(b.abs()).max(0.1), "light {i}, number {at}: {a} and not {b}");
        }
    }
    assert!(cones > 20, "{cones}");
}

fn plain(name: &str) -> String {
    name.replace('_', "").to_lowercase()
}

#[test]
fn entries_are_laid_out_as_in_the_csharp_and_the_shaders() {
    const PROBE: ShaderFile = (
        "Probe.wgsl",
        "#include \"SceneLights.wgsl\"
        @fragment fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
            let light = MapLightEntry(MapLightInList(MapLightsAt(at.xyz), 0u));
            let volume = LightVolumeEntry(LightVolumeInList(LightVolumesAt(at.xyz), 0u));
            return MapSpotCone(light, at.xyz) * volume.params + LightmapEntry(1u).hdrScale;
        }",
    );
    let files = [gpu_core::SHADERS, scene_core::SHADERS, scene_pipeline::SHADERS, SHADERS, &[PROBE]];
    for shader in ["Probe", "LightClusterBuild"] {
        check_shader(&files, &ShaderKey::new(shader)).unwrap();
    }
    let mut shaders = layouts_of(&files, &ShaderKey::new("Probe")).unwrap();
    shaders.extend(layouts_of(&files, &ShaderKey::new("LightClusterBuild")).unwrap());

    let records = [
        ("mapLight", MapLightRecord::fields(), MapLightRecord::SIZE),
        ("lightVolume", LightVolumeRecord::fields(), LightVolumeRecord::SIZE),
        ("lightmapData", LightmapRecord::fields(), LightmapRecord::SIZE),
        ("clusterParams", ClusterParams::fields(), ClusterParams::SIZE),
    ];
    for (name, fields, _) in &records {
        let (members, _) = &shaders[*name];
        let theirs: Vec<u64> = members.iter().map(|member| member.1).collect();
        let named = fields.iter().filter(|field| !field.0.starts_with('_'));
        assert_eq!(named.map(|field| field.1).collect::<Vec<_>>(), theirs, "{name}: {members:?}");
    }
    let layouts: Vec<Value> = lines!("layouts").collect();
    assert_eq!(layouts.len(), 3);
    for ((name, fields, size), layout) in records.iter().zip(&layouts) {
        let starts: HashMap<String, u64> = layout
            .as_array()
            .unwrap()
            .iter()
            .map(|field| (plain(field["Name"].as_str().unwrap()), field["Start"].as_u64().unwrap()))
            .collect();
        assert_eq!(starts[""], *size, "{name}");
        for (field, start, _) in fields.iter().filter(|field| !field.0.starts_with('_')) {
            // There each number has a field of its own
            let theirs = match *field {
                "bake0" => "bake0x".to_owned(),
                "bake1" => "bake1x".to_owned(),
                _ => plain(field),
            };
            assert_eq!(starts.get(&theirs), Some(start), "{name}: {field}");
        }
    }
}
