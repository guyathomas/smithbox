//! The C# light cameras, rain map and snapping projections from `RendererShadowsDepth.cs`.
//! `tests/shadows_depth.rs` has what needs a graphics card.

use sb_io::{Vector3, Vector4};
use sb_viewport::BoundingBox;
use serde_json::Value;

use super::projection::{Camera, Cascades};
use super::snap::{SnapDepthRequest, SnapGroup};
use crate::gpu_core::{self, check_shader, layouts_of, ShaderKey};
use crate::parity_pictures::{is, matrix, number, whole};
use crate::scene_pipeline::{Record, SceneParams, ShadowRequest, ShadowSettings, SHADERS};

macro_rules! lines {
    ($name:literal) => {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/shadows_depth/", $name, ".jsonl"))
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
    };
}

fn numbers(value: &Value) -> Vec<f32> {
    value.as_array().unwrap().iter().map(number).collect()
}

fn vector(value: &Value) -> Vector3 {
    let [x, y, z] = [0, 1, 2].map(|i| number(&value[i]));
    Vector3::new(x, y, z)
}

fn row(of: Vector4) -> [f32; 4] {
    [of.x, of.y, of.z, of.w]
}

/// Fractional tolerance for magnitudes above one, absolute tolerance below one.
#[track_caller]
fn assert_near(what: &str, ours: &[f32], theirs: &Value, tolerance: f32) {
    let theirs = numbers(theirs);
    assert_eq!(ours.len(), theirs.len(), "{what}");
    let is_near = |(a, b): (&f32, &f32)| (a - b).abs() <= tolerance * b.abs().max(1.0);
    assert!(ours.iter().zip(&theirs).all(is_near), "{what}: {ours:?} expected {theirs:?}");
}

#[test]
fn shadow_cascades_match_csharp() {
    let mut counts = [0; 5];
    for (i, case) in lines!("shadows").enumerate() {
        let settings = ShadowSettings {
            near: number(&case["Near"]),
            cascade_splits: vector(&case["Splits"]),
            far_fade_start: number(&case["FarFadeStart"]),
            far_fade_distance: number(&case["FarFadeDistance"]),
            cascade_fade_range_scale: number(&case["FadeRange"]),
            depth_bias: whole(&case["DepthBias"]),
            slope_scaled_depth_bias: number(&case["SlopeBias"]),
            cascade_count: whole(&case["CascadeCount"]),
            align_texel: is(&case["AlignTexel"]),
            ..Default::default()
        };
        let request = ShadowRequest {
            direction: vector(&case["Direction"]),
            settings,
            focus_distance: case["Focus"].as_f64().map(|focus| focus as f32),
        };
        let size = whole(&case["Resolution"]);
        let (view, projection) = (matrix(&case["View"]), matrix(&case["Projection"]));
        let cascades = Cascades::new(&view, &projection, request, size, 16384);
        let expected = &case["Expected"];
        assert_eq!(cascades.is_none(), expected.is_null(), "{i}");
        let Some(cascades) = cascades else {
            counts[0] += 1;
            continue;
        };
        let mut params = SceneParams::new(projection, view, Vector4::ZERO);
        cascades.write(request, number(&case["BiasScale"]), &mut params);
        let count = expected["Count"].as_u64().unwrap() as usize;
        assert_eq!(params.shadow_cascade_count as usize, count, "{i}");
        counts[count] += 1;
        assert_eq!(expected["Matrices"].as_array().unwrap().len(), count, "{i}");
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
    assert_eq!(counts.iter().sum::<usize>(), 120);
    assert!(counts.iter().all(|&count| count >= 5), "{counts:?}");
}

#[test]
fn rain_camera_matches_csharp() {
    let cases: Vec<_> = lines!("rain").collect();
    assert_eq!(cases.len(), 20);
    for (i, case) in cases.iter().enumerate() {
        let view = Camera::rain(vector(&case["Eye"]));
        assert_eq!(view.center, vector(&case["Center"]), "{i}");
        assert_near(&format!("{i}"), &view.lookup().rows().map(row).concat(), &case["Lookup"], 1e-6);
    }
}

#[test]
fn snap_groups_match_csharp() {
    let mut nothing = 0;
    let cases: Vec<_> = lines!("snap").collect();
    assert_eq!(cases.len(), 80);
    for (i, case) in cases.iter().enumerate() {
        let groups = case["Groups"].as_array().unwrap();
        let request = SnapDepthRequest {
            direction: vector(&case["Direction"]),
            max_distance: number(&case["MaxDistance"]),
            groups: groups.iter().map(|group| BoundingBox::new(vector(&group[0]), vector(&group[1]))).collect(),
            ..Default::default()
        };
        let search = match request.projection() {
            Ok(search) => search,
            // The public request API reports a zero direction as an invalid argument.
            Err(_) if request.direction == Vector3::ZERO => None,
            Err(error) => panic!("{i}: {error}"),
        };
        let expected = &case["Expected"];
        assert_eq!(search.is_none(), expected.is_null(), "{i}");
        let Some(search) = search else {
            nothing += 1;
            continue;
        };
        let ours = search.view * search.projection;
        // The groups are up to 1700 metres from the middle of the world, and their map can be a few centimetres wide
        let theirs = matrix(&expected["Matrix"]);
        for group in &request.groups {
            let [ours, theirs] = [&ours, &theirs].map(|matrix| group.center().transform(matrix));
            let is_near = request.groups.len() == 1 || ours.distance(theirs) < 2e-3;
            assert!(is_near, "{i}: {ours:?} expected {theirs:?}");
        }
        assert_near(
            &format!("{i}, depths"),
            &[search.near, search.range],
            &{ serde_json::json!([expected["Near"], expected["Range"]]) },
            1e-5,
        );
        let texels = expected["Texels"].as_array().unwrap();
        assert_eq!(texels.len(), request.groups.len().min(super::MAX_SNAP_GROUPS), "{i}");
        assert_eq!(search.rectangles.len(), texels.len() * SnapGroup::SIZE as usize, "{i}");
        let mut limits = Vec::new();
        for (bytes, theirs) in search.rectangles.as_chunks::<{ SnapGroup::SIZE as usize }>().0.iter().zip(texels) {
            let coords = bytes[..16].as_chunks::<4>().0.iter().copied().map(u32::from_le_bytes);
            limits.push(f32::from_le_bytes(bytes[16..20].try_into().unwrap()));
            assert_eq!(theirs.as_array().unwrap().len(), 4);
            let is_point = request.groups.len() == 1 && request.groups[0].min == request.groups[0].max;
            for (ours, theirs) in coords.zip(theirs.as_array().unwrap()) {
                let away = u64::from(ours).abs_diff(theirs.as_u64().unwrap());
                // A corner can lie on a texel boundary. A zero-sized group uses the minimum 2 cm projection.
                assert!(away <= if is_point { 16 } else { 1 }, "{i}: {ours} expected {theirs}");
            }
        }
        assert_near(&format!("{i}, limits"), &limits, &expected["Limits"], 1e-4);

        // The depth of the middle of a group is where the group is
        let middle = request.planes(&search, &limits[0].to_le_bytes());
        let ahead = request.direction.normalize();
        assert!((middle[0].unwrap() - ahead.dot(request.groups[0].center())).abs() < 1e-2);
        assert!(middle.len() == request.groups.len() && middle[1..].iter().all(Option::is_none));
    }
    assert!((2..40).contains(&nothing), "{nothing}");
}

#[test]
fn shaders_read_what_is_written() {
    let files = [gpu_core::SHADERS, SHADERS];
    check_shader(&files, &ShaderKey::new("IconOcclusion")).unwrap();
    check_shader(&files, &ShaderKey::new("SnapDepth")).unwrap();
    let layouts = layouts_of(&files, &ShaderKey::new("SnapDepth")).unwrap();
    let (members, size) = &layouts["Group"];
    let ours: Vec<_> = SnapGroup::fields().into_iter().map(|(name, at, _)| (name.to_owned(), at)).collect();
    assert_eq!(&ours, members);
    assert_eq!(SnapGroup::SIZE, *size);
}
