//! The map lighting of a single light set. For the scene the set is 0, for models it is 100.
//! The latter can replace the direct and hemisphere lights on characters.
use sb_contract::ProjectType;
use sb_io::{Vector3, Vector4};
use sb_render::scene_pipeline::{ExposureModel, LightingProfile, MapLighting};

use super::{effects, reader::Reader};

const LIGHT: &str = "LightSet ParamEditor";
const TONE: &str = "Tone Map[Yebis]";
const ENV: &str = "EnvironmentConfig ParamEditor";
const SHADOW: &str = "ShadowParam ParamEditor";
const DOMINANT: &str = "DominantLightMap:Editor";
const FOG: &str = "FogParamEditor";

fn exposure(reader: &mut Reader, profile: LightingProfile, lit: &mut MapLighting) {
    let key = profile.exposure_field();
    lit.auto_exposure = reader.get(TONE, profile.auto_exposure_field(), 0, lit.auto_exposure);
    match profile.exposure {
        ExposureModel::GsStops => lit.exposure = reader.get(TONE, key, 0, 0.0f32).exp2(),
        ExposureModel::GsLinear => lit.exposure = reader.get(TONE, key, 0, lit.exposure),
        ExposureModel::Yebis => {
            lit.exposure = reader.get(TONE, key, 0, lit.exposure);
            let grey = reader.get(TONE, "Yebis-MiddleGray", 0, 0.0f32);
            if grey > 0.0 {
                lit.middle_gray = grey.log2();
            }
            lit.tone_map_mode = if reader.get(TONE, "Yebis-ToneType", 0, 2) != 2 {
                0
            } else if profile.bloodborne_tone_map {
                MapLighting::BLOODBORNE
            } else {
                MapLighting::YEBIS_FILMIC
            };
            return;
        }
    }
    lit.middle_gray = reader.get(TONE, "GS Presents - ToneMap-AutoExposure Middle Gray", 0, lit.middle_gray);
    lit.tone_map_mode = reader.get(TONE, "GS Presents - ToneMap-ToneMapMode", 0, lit.tone_map_mode);
}

fn bloodborne(reader: &mut Reader, lit: &mut MapLighting) {
    let linear = |v: Vector4| (v.xyz() * v.xyz()).extend(v.w * 0.09);
    for l in [&mut lit.sun, &mut lit.light1, &mut lit.local_light1, &mut lit.local_light2] {
        l.diffuse = linear(l.diffuse);
        l.specular = linear(l.specular);
    }
    let mut scale = reader.get("Env Map:Editor", "Env Map: ColorScale", 0, -1.0f32);
    if scale < 0.0 {
        scale = reader.get("Env Map:Editor", "EnvMap:ColorScale", 0, -1.0f32);
    }
    if scale >= 0.0 {
        lit.env_map_scale = Vector3::splat(scale).extend(1.0);
    }
    let color = reader.get(FOG, "Fog-Color", 0, Vector4::ZERO);
    let alpha = reader.get(FOG, "Fog-fogAlpha", 0, 0.0f32);
    let distance = reader.get(FOG, "Fog-Dist", 0, 0.0f32);
    let contrast = reader.get(FOG, "Fog-fogContrast", 0, 0.0f32);
    let fog = &mut lit.post_effects.distance_fog;
    fog.is_enabled = alpha > 0.0 && distance > 0.0;
    fog.is_exponential = true;
    fog.begin = reader.get(FOG, "Fog-DistOffset", 0, 0.0f32);
    fog.density = if distance > 0.0 { 1.0 / distance } else { 0.0 };
    fog.max_density = alpha * color.w;
    fog.color = (color.xyz() * color.xyz() * (1.0 - contrast).max(0.0)).extend(1.0);
}

pub(super) fn read(reader: &mut Reader, game: ProjectType, set: i32, wetness: f32) -> MapLighting {
    let profile = LightingProfile::of(game);
    let mut lit = MapLighting { post_effects: profile.default_effects(), ..Default::default() };
    if !profile.is_supported {
        return lit;
    }
    for (target, name, index) in [
        (&mut lit.sun, "Directional Light", 0),
        (&mut lit.light1, "Directional Light", 1),
        (&mut lit.local_light1, "Directional Light LocalLight", 1),
        (&mut lit.local_light2, "Directional Light LocalLight", 2),
    ] {
        target.angle = reader.angle(LIGHT, &format!("{name} Angle{index}"), set, target.angle);
        target.diffuse = reader.get(LIGHT, &format!("{name} DiffColor{index}"), set, target.diffuse);
        target.specular = reader.get(LIGHT, &format!("{name} SpecColor{index}"), set, target.specular);
    }
    lit.light1.follows_camera =
        reader.get(LIGHT, "Directional LightLight1 FollowedCamera", set, lit.light1.follows_camera);
    lit.local_light1.is_enabled = reader.get(LIGHT, "Directional Enable LocalLight1", set, lit.local_light1.is_enabled);
    lit.local_light2.is_enabled = reader.get(LIGHT, "Directional Enable LocalLight2", set, lit.local_light2.is_enabled);
    lit.hemi_up = reader.get(LIGHT, "Directional Light Hemi Color Up", set, lit.hemi_up);
    lit.hemi_down = reader.get(LIGHT, "Directional Light Hemi Color Down", set, lit.hemi_down);
    exposure(reader, profile, &mut lit);
    lit.reinhard_contrast = reader.get(TONE, "GS Presents - ToneMap-ReinhardContrast", 0, lit.reinhard_contrast);
    lit.reinhard_white_balance =
        reader.get(TONE, "GS Presents - ToneMap-ReinhardWhiteBalance", 0, lit.reinhard_white_balance);
    let s = &mut lit.shadow;
    s.near = reader.get(SHADOW, "ShadowParam - Shadow: Near", 0, s.near);
    s.cascade_splits.x = reader.get(SHADOW, "ShadowParam - Shadow: Cascade Dist 0->1", 0, s.cascade_splits.x);
    s.cascade_splits.y = reader.get(SHADOW, "ShadowParam - Shadow: Cascade Dist 1->2", 0, s.cascade_splits.y);
    s.cascade_splits.z = reader.get(SHADOW, "ShadowParam - Shadow: Cascade Dist 2->3", 0, s.cascade_splits.z);
    s.far_fade_start = reader.get(SHADOW, "ShadowParam - Shadow: Far Fade Start", 0, s.far_fade_start);
    s.far_fade_distance = reader.get(SHADOW, "ShadowParam - Shadow: Far Fade Dist", 0, s.far_fade_distance);
    s.cascade_fade_range_scale =
        reader.get(SHADOW, "ShadowParam - Shadow: Cascade Fade Range Scale", 0, s.cascade_fade_range_scale);
    s.depth_bias = reader.get(SHADOW, "ShadowParam - Depth Bias", 0, s.depth_bias);
    s.slope_scaled_depth_bias =
        reader.get(SHADOW, "ShadowParam - Slope Scaled Depth Bias", 0, s.slope_scaled_depth_bias);
    s.cascade_count = reader.get(SHADOW, "ShadowParam Cascade Count", 0, s.cascade_count);
    s.align_texel = reader.get(SHADOW, "ShadowParam - AlignTexel", 0, s.align_texel);
    lit.env_map_hue = reader.get(ENV, "EnvironmentConfig EnvMapColorConvert Hue", 0, lit.env_map_hue);
    lit.env_map_saturate = reader.get(ENV, "EnvironmentConfig EnvMapColorConvert Saturate", 0, lit.env_map_saturate);
    lit.env_map_shift = reader.get(ENV, "EnvironmentConfig EnvMapColorConvert Shift", 0, lit.env_map_shift);
    lit.env_map_scale = reader.get(ENV, "EnvironmentConfig EnvMapColorConvert Scale", 0, lit.env_map_scale);
    if game == ProjectType::BB {
        bloodborne(reader, &mut lit);
    }
    lit.background_color = reader.get("Setting Info[Yebis]", "GS - BG Color-Data", 0, lit.background_color);
    lit.dominant_sharpness_offset =
        reader.get(DOMINANT, "Dominant Param  Dominant Sharpness Offset", 0, lit.dominant_sharpness_offset);
    let mut rgb = |name: &str, scale: &str| {
        let mut get = |key: &str| reader.get(DOMINANT, &format!("Dominant Param  {name} {key} Scale"), 0, 1.0f32);
        Vector3::new(get("R"), get("G"), get("B")) * get(scale)
    };
    lit.dominant_color = rgb("Dominant Sharpness", "RGB");
    lit.sh_color = rgb("SH", "Color");
    effects::read(reader, set, &mut lit.post_effects);
    if profile.exposure == ExposureModel::Yebis && lit.exposure > 0.0 {
        let min = reader.get(TONE, "Yebis-MinExposure", 0, 0.0f32);
        let max = reader.get(TONE, "Yebis-MaxExposure", 0, 0.0f32);
        let adaptation = &mut lit.post_effects.auto_exposure;
        if min > 0.0 {
            adaptation.adaption_min = (min / lit.exposure).log2();
        }
        if max > 0.0 {
            adaptation.adaption_max = (max / lit.exposure).log2();
        }
    }
    lit.post_effects.wet.wetness = wetness;
    lit
}
