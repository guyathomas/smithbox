use std::sync::Arc;

use sb_io::{Vector2, Vector4};
use sb_scripts::gparam::{Field, FieldValue, FieldValues, Param};
use sb_scripts::Gparam;

use super::*;

fn entry(name: &str, group: &str, values: Vec<(&str, FieldValues)>) -> Entry {
    let fields = values
        .into_iter()
        .map(|(key, values)| Field { key: key.into(), values, name: String::new(), unk: 0, capacity: 0 })
        .collect();
    let param = Param { key: group.into(), name: String::new(), comments: vec![], fields };
    Entry { name: name.into(), file: Arc::new(Gparam { params: vec![param], ..Gparam::default() }) }
}

fn row<T>(id: i32, time_of_day: f32, value: T) -> FieldValue<T> {
    FieldValue { id, time_of_day, value }
}

#[test]
fn lighting_uses_weather_row_zero_before_the_area_and_wraps_sun_yaw() {
    use FieldValues::*;
    let up = "Directional Light Hemi Color Up";
    let angle = "Directional Light Angle0";
    let twilight = sb_io::Color { r: 0, g: 0, b: 0, a: 255 };
    let dawn = sb_io::Color { r: 255, g: 255, b: 255, a: 255 };
    let chain = [
        entry(
            "weather",
            "LightSet ParamEditor",
            vec![
                (up, Color(vec![row(0, 22.0, twilight), row(0, 2.0, dawn)])),
                (angle, Vec2(vec![row(0, 2.0, Vector2::new(2.0, -3.0)), row(0, 22.0, Vector2::new(-2.0, 3.0))])),
            ],
        ),
        entry(
            "area",
            "LightSet ParamEditor",
            vec![
                (up, Vec4(vec![row(100, 0.0, Vector4::ZERO)])),
                (
                    "Directional Light Hemi Color Down",
                    Vec4(vec![row(0, 0.0, Vector4::UNIT_X), row(100, 0.0, Vector4::UNIT_Y)]),
                ),
            ],
        ),
    ];
    let resolved = Resolved::read(ProjectType::ER, &chain, -24.0, 1.0);
    let models = resolved.light.models.as_ref().unwrap();
    assert_eq!(models.hemi_up, Vector4::new(0.5, 0.5, 0.5, 1.0));
    assert_eq!(resolved.light.hemi_down, Vector4::UNIT_X);
    assert_eq!(models.hemi_down, Vector4::UNIT_Y);
    assert_eq!(resolved.model_sources[up], "weather #0");
    assert_eq!(resolved.model_sources["Directional Light Hemi Color Down"], "area #100");
    assert_eq!(resolved.light.sun.angle.x, 0.0);
    assert!((resolved.light.sun.angle.y - std::f32::consts::PI).abs() < 1e-5);
    assert_eq!(resolved.light.post_effects.wet.wetness, 1.0);
}

#[test]
fn tone_models_and_colour_grading_resolve_from_keys() {
    use FieldValues::*;
    let chain = [
        entry(
            "mapbase",
            "Tone Map[Yebis]",
            vec![
                ("GS Presents - ToneMap-Exposure", Float(vec![row(0, 2.0, 2.0)])),
                ("Yebis-ToneMapExposure", Float(vec![row(0, 0.0, 4.0)])),
                ("Yebis-MinExposure", Int(vec![row(0, 0.0, 1)])),
                ("Yebis-MaxExposure", Int(vec![row(0, 0.0, 8)])),
                ("Yebis-AutoExposure", Byte(vec![row(0, 0.0, 1)])),
            ],
        ),
        entry(
            "m10_00_0000",
            "ColorGrading[Yebis]",
            vec![("Yebis-LutSourceId", Int(vec![row(0, 4.0, 1), row(0, 12.0, 5)]))],
        ),
    ];
    let get = |game| Resolved::read(game, &chain, 6.0, 0.0).light;
    let er = get(ProjectType::ER);
    assert_eq!(er.exposure, 2.0);
    let grade = er.post_effects.color_grading;
    assert_eq!((grade.lut_source_id, grade.next_lut_source_id, grade.blend), (1, 5, 0.25));
    assert_eq!(get(ProjectType::SDT).exposure, 4.0);
    let ds3 = get(ProjectType::DS3);
    assert!(ds3.auto_exposure);
    assert_eq!(ds3.tone_map_mode, MapLighting::YEBIS_FILMIC);
    assert_eq!(ds3.post_effects.auto_exposure.adaption_min, -2.0);
    assert_eq!(ds3.post_effects.auto_exposure.adaption_max, 1.0);
    assert_eq!(get(ProjectType::BB).tone_map_mode, MapLighting::BLOODBORNE);
}

#[test]
fn placed_fog_exhausts_matching_ids_before_trying_row_zero() {
    use FieldValues::*;
    let group = "FogVolume ParamEditor";
    let chain = [
        entry(
            "area",
            group,
            vec![
                ("FogVolume DrawArea EdgeFadeDistance", Float(vec![row(0, 0.0, 0.5), row(37, 0.0, 3.0)])),
                ("FogVolume DrawArea HeightFallOff", Float(vec![row(0, 0.0, 0.25)])),
                ("FogVolume RayMarching MaxSampleCount", Int(vec![row(0, 0.0, 4)])),
            ],
        ),
        entry("mapbase", group, vec![("FogVolume DrawArea HeightFallOff", Int(vec![row(37, 0.0, 5)]))]),
    ];
    let fog = fog::read(&chain, 37, 2.0);
    assert_eq!(fog.source.as_deref(), Some("area"));
    assert_eq!(fog.max_sample_count, 4);
    assert_eq!(fog.edge_fade_distance, 3.0);
    assert_eq!(fog.height_fall_off, 5.0);
    assert!(fog::read(&chain, 200, 2.0).source.is_none());
}
