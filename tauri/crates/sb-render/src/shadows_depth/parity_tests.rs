//! That the maps are drawn from where the C# draws them. The files are made by `parity-app/Generators/RendererShadowsDepth.cs`.
//! `tests/shadows_depth.rs` has what needs a graphics card.

use sb_io::{Matrix4x4, Vector3, Vector4};
use sb_viewport::BoundingBox;
use serde_json::Value;

use super::cascades::Cascades;
use super::snap::{Search, SnapGroup, SnapRequest};
use super::*;
use crate::gpu_core::{self, check_shader, layouts_of, ShaderKey};
use crate::scene_pipeline::{Record, SceneParams, ShadowRequest, ShadowSettings};

macro_rules! lines {
    ($name:literal) => {
        include_str!(concat!("../../tests/fixtures/shadows_depth/", $name, ".jsonl"))
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
    };
}

fn number(value: &Value) -> f32 {
    value.as_f64().unwrap_or_else(|| panic!("{value}")) as f32
}

fn numbers(value: &Value) -> Vec<f32> {
    value.as_array().unwrap().iter().map(number).collect()
}

fn vector(value: &Value) -> Vector3 {
    let [x, y, z] = [0, 1, 2].map(|i| number(&value[i]));
    Vector3::new(x, y, z)
}

fn matrix(value: &Value) -> Matrix4x4 {
    let all = numbers(value);
    Matrix4x4::from_rows([0, 1, 2, 3].map(|row| {
        let [x, y, z, w] = [0, 1, 2, 3].map(|column| all[row * 4 + column]);
        Vector4::new(x, y, z, w)
    }))
}

fn row(of: Vector4) -> [f32; 4] {
    [of.x, of.y, of.z, of.w]
}

/// Sums differ in their last places, by how large what was added is
#[track_caller]
fn assert_near(what: &str, ours: &[f32], theirs: &Value, tolerance: f32) {
    let theirs = numbers(theirs);
    assert_eq!(ours.len(), theirs.len(), "{what}");
    let is_near = |(a, b): (&f32, &f32)| (a - b).abs() <= tolerance * b.abs().max(1.0);
    assert!(ours.iter().zip(&theirs).all(is_near), "{what}: {ours:?} and not {theirs:?}");
}

#[test]
fn the_parts_of_the_shadow_are_those_of_the_csharp() {
    let mut counts = [0; 5];
    for (i, case) in lines!("shadows").enumerate() {
        let settings = ShadowSettings {
            near: number(&case["Near"]),
            cascade_splits: vector(&case["Splits"]),
            far_fade_start: number(&case["FarFadeStart"]),
            far_fade_distance: number(&case["FarFadeDistance"]),
            cascade_fade_range_scale: number(&case["FadeRange"]),
            depth_bias: case["DepthBias"].as_i64().unwrap() as i32,
            slope_scaled_depth_bias: number(&case["SlopeBias"]),
            cascade_count: case["CascadeCount"].as_i64().unwrap() as i32,
            align_texel: case["AlignTexel"].as_bool().unwrap(),
            ..Default::default()
        };
        let request = ShadowRequest {
            direction: vector(&case["Direction"]),
            settings,
            focus_distance: case["Focus"].as_f64().map(|focus| focus as f32),
        };
        let size = case["Resolution"].as_u64().unwrap() as u32;
        let (view, projection) = (matrix(&case["View"]), matrix(&case["Projection"]));
        let cascades = Cascades::new(&request, &view, &projection, size, number(&case["BiasScale"]));
        let expected = &case["Expected"];
        assert_eq!(cascades.is_none(), expected.is_null(), "{i}");
        let Some(cascades) = cascades else {
            counts[0] += 1;
            continue;
        };
        let mut params = SceneParams::new(projection, view, Vector4::ZERO);
        cascades.fill(&mut params, size);
        let count = expected["Count"].as_u64().unwrap() as usize;
        assert_eq!(params.shadow_cascade_count as usize, count, "{i}");
        counts[count] += 1;
        for (number, (ours, theirs)) in
            params.shadow_matrix.iter().zip(expected["Matrices"].as_array().unwrap()).enumerate()
        {
            // The camera is up to 900 metres from the middle of the world, and a part can be a few wide
            assert_near(&format!("{i}, part {number}"), &ours.rows().map(row).concat(), theirs, 2e-4);
        }
        assert_near(&format!("{i}, splits"), &row(params.shadow_splits), &expected["Splits"], 1e-6);
        assert_near(&format!("{i}, texels"), &row(params.shadow_texel_sizes), &expected["TexelSizes"], 1e-6);
        assert_near(&format!("{i}, depths"), &row(params.shadow_depth_scales), &expected["DepthScales"], 1e-6);
        let rest = [
            params.shadow_fade_start,
            params.shadow_fade_end,
            params.shadow_depth_bias,
            params.shadow_slope_bias,
            params.shadow_cascade_fade,
        ];
        assert_near(&format!("{i}, rest"), &rest, &expected["Rest"], 1e-6);
        assert_eq!(params.shadow_map_size, number(&expected["MapSize"]));
    }
    assert!(counts.iter().all(|&count| count >= 5), "{counts:?}");
}

#[test]
fn rain_falls_as_in_the_csharp() {
    for (i, case) in lines!("rain").enumerate() {
        let (view, center) = RainMap::view(vector(&case["Eye"]));
        assert_eq!(center, vector(&case["Center"]), "{i}");
        assert_near(&format!("{i}"), &view.lookup().rows().map(row).concat(), &case["Lookup"], 1e-6);
    }
}

#[test]
fn groups_are_looked_for_where_the_csharp_does() {
    let mut nothing = 0;
    for (i, case) in lines!("snap").enumerate() {
        let groups = case["Groups"].as_array().unwrap();
        let request = SnapRequest {
            direction: vector(&case["Direction"]),
            max_distance: number(&case["MaxDistance"]),
            groups: groups.iter().map(|group| BoundingBox::new(vector(&group[0]), vector(&group[1]))).collect(),
            excluded: Default::default(),
            meshes: true,
            collision: false,
        };
        let search = Search::new(&request);
        let expected = &case["Expected"];
        assert_eq!(search.is_none(), expected.is_null(), "{i}");
        let Some(search) = search else {
            nothing += 1;
            continue;
        };
        let ours = search.view.view * search.view.projection;
        // The groups are up to 1700 metres from the middle of the world, and their map can be a few centimetres wide
        let theirs = matrix(&expected["Matrix"]);
        for group in &request.groups {
            let [ours, theirs] = [&ours, &theirs].map(|matrix| group.center().transform(matrix));
            let is_near = request.groups.len() == 1 || ours.distance(theirs) < 2e-3;
            assert!(is_near, "{i}: {ours:?} and not {theirs:?}");
        }
        assert_near(
            &format!("{i}, depths"),
            &[search.near, search.range],
            &{ serde_json::json!([expected["Near"], expected["Range"]]) },
            1e-5,
        );
        for (ours, theirs) in search.groups.iter().zip(expected["Texels"].as_array().unwrap()) {
            let is_point = request.groups.len() == 1 && request.groups[0].min == request.groups[0].max;
            for (ours, theirs) in ours.texels.iter().zip(theirs.as_array().unwrap()) {
                let away = u64::from(*ours).abs_diff(theirs.as_u64().unwrap());
                // Of a corner that is just on the edge of a texel
                assert!(away <= if is_point { 16 } else { 1 }, "{i}: {ours} and not {theirs}");
            }
        }
        let limits: Vec<f32> = search.groups.iter().map(|group| group.limit.x).collect();
        assert_near(&format!("{i}, limits"), &limits, &expected["Limits"], 1e-4);

        // The depth of the middle of a group is where the group is
        let middle = search.planes(&[limits[0].to_bits()]);
        let ahead = request.direction.normalize();
        assert!((middle[0].unwrap() - ahead.dot(request.groups[0].center())).abs() < 1e-2);
        assert!(middle.len() == request.groups.len() && middle[1..].iter().all(Option::is_none));
    }
    assert!((2..40).contains(&nothing), "{nothing}");
}

#[test]
fn shaders_read_what_is_written() {
    let files = [gpu_core::SHADERS, SHADERS];
    check_shader(&files, &ShaderKey::new("PointDepth")).unwrap();
    check_shader(&files, &ShaderKey::new("SnapDepth")).unwrap();
    let layouts = layouts_of(&files, &ShaderKey::new("SnapDepth")).unwrap();
    let (members, size) = &layouts["snapGroup"];
    let theirs: Vec<u64> = members.iter().map(|member| member.1).collect();
    assert_eq!(SnapGroup::fields().iter().map(|field| field.1).collect::<Vec<_>>(), theirs);
    assert_eq!(SnapGroup::SIZE, *size);
}
