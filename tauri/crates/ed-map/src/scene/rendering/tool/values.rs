//! What the files of a map say of its light, as tables to read (`LightingTable` and `PostEffectsTable`)

use std::collections::BTreeMap;

use sb_contract::ProjectType;
use sb_io::{Vector2, Vector3, Vector4};
use sb_params::format_f32_short;
use sb_render::scene_pipeline::{ColorGradingLuts, DirectionalLight, LightingProfile, MapLighting};
use sb_settings::{Localization, ViewportSettings};
use serde::Serialize;
use ts_rs::TS;

use crate::lighting::MapLight;

/// All texts are for the user, in their language
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LightValues {
    pub map: String,
    /// The GPARAM or the rows of the draw params that it is from
    pub file: String,
    pub lights: Vec<LightValue>,
    /// Empty for Demon's Souls, which says more in `notes`
    pub effects: Vec<EffectValue>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LightValue {
    pub name: String,
    pub scene: String,
    /// What characters are lit with
    pub models: String,
    /// Where it is said. `null`: nowhere, so this is the default.
    pub source: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EffectValue {
    pub name: String,
    pub value: String,
    /// Where it is said. `null`: nowhere, so this is the default.
    pub source: Option<String>,
}

type Sources = BTreeMap<&'static str, String>;

/// `luts` are the tables of colours that are there
pub fn values(
    texts: &Localization,
    game: ProjectType,
    map: &str,
    light: &MapLight,
    luts: Option<&ColorGradingLuts>,
    settings: &ViewportSettings,
) -> LightValues {
    let profile = LightingProfile::of(game);
    let is_drawn = profile.has_draw_param_lighting;
    LightValues {
        map: map.to_owned(),
        file: light.file.clone(),
        lights: lights(texts, &profile, light),
        effects: if is_drawn { Vec::new() } else { effects(texts, &profile, light, luts) },
        notes: if is_drawn { notes(texts, &light.lighting, settings) } else { Vec::new() },
    }
}

pub(super) fn three(value: f32) -> String {
    format_f32_short(value, 3)
}

fn two(value: f32) -> String {
    format_f32_short(value, 2)
}

fn one(value: f32) -> String {
    format_f32_short(value, 1)
}

pub(super) fn color(Vector4 { x, y, z, w }: Vector4) -> String {
    format!("({}, {}, {}) x {}", three(x), three(y), three(z), three(w))
}

pub(super) fn angle(Vector2 { x, y }: Vector2) -> String {
    format!("({}, {})", three(x), three(y))
}

/// `G3` of .NET
pub(super) fn general(value: f32) -> String {
    if value == 0.0 || !value.is_finite() {
        return sb_params::format_f32(value);
    }
    let text = format!("{value:.2e}");
    let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or_default();
    let short = |digits: &str| match digits.contains('.') {
        true => digits.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => digits.to_owned(),
    };
    if (-4..3).contains(&exponent) {
        short(&format!("{value:.*}", (2 - exponent) as usize))
    } else {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}E{sign}{:02}", short(digits), exponent.abs())
    }
}

fn lights(texts: &Localization, profile: &LightingProfile, light: &MapLight) -> Vec<LightValue> {
    let (scene, sources) = (&light.lighting, &light.sources);
    let models = scene.models.as_deref().unwrap_or(scene);
    let off = || texts.get("VIEWPORT_Menubar_Map_Lighting_Off").to_owned();
    let row = |key: &str, field: &str, of: &dyn Fn(&MapLighting) -> String| LightValue {
        name: texts.get(&format!("VIEWPORT_Menubar_Map_Lighting_Row_{key}")).to_owned(),
        scene: of(scene),
        models: of(models),
        source: sources.get(field).cloned(),
    };
    let lamp = |light: &DirectionalLight| match light.is_enabled && light.diffuse.w > 0.0 {
        true => {
            let follows = if light.follows_camera { " cam" } else { "" };
            format!("{} {}{follows}", color(light.diffuse), angle(light.angle))
        }
        false => off(),
    };
    // What follows is the same for both: those groups have no set for models
    let same = |key: &str, field: &str, text: String| row(key, field, &|_| text.clone());
    vec![
        row("Sun", "Directional Light DiffColor0", &|light| color(light.sun.diffuse)),
        row("Sun_Specular", "Directional Light SpecColor0", &|light| color(light.sun.specular)),
        row("Sun_Angle", "Directional Light Angle0", &|light| angle(light.sun.angle)),
        row("Light1", "Directional Light DiffColor1", &|light| lamp(&light.light1)),
        row("LocalLight1", "Directional Light LocalLight DiffColor1", &|light| lamp(&light.local_light1)),
        row("LocalLight2", "Directional Light LocalLight DiffColor2", &|light| lamp(&light.local_light2)),
        row("Hemi_Up", "Directional Light Hemi Color Up", &|light| color(light.hemi_up)),
        row("Hemi_Down", "Directional Light Hemi Color Down", &|light| color(light.hemi_down)),
        same("Exposure", profile.exposure_field(), three(scene.exposure)),
        same(
            "Auto_Exposure",
            profile.auto_exposure_field(),
            if scene.auto_exposure { three(scene.middle_gray) } else { off() },
        ),
        same(
            "EnvMap",
            "EnvironmentConfig EnvMapColorConvert Saturate",
            format!("{}, {}", three(scene.env_map_saturate), color(scene.env_map_scale)),
        ),
        same("Background", "GS - BG Color-Data", color(scene.background_color)),
    ]
}

fn effects(
    texts: &Localization,
    profile: &LightingProfile,
    light: &MapLight,
    luts: Option<&ColorGradingLuts>,
) -> Vec<EffectValue> {
    let (lighting, sources): (_, &Sources) = (&light.lighting, &light.sources);
    let effects = &lighting.post_effects;
    let mut rows = Vec::new();
    // `None` is off
    let mut row = |key: &str, field: &str, value: Option<String>| {
        rows.push(EffectValue {
            name: texts.get(&format!("VIEWPORT_Rendering_Post_Row_{key}")).to_owned(),
            value: value.unwrap_or_else(|| texts.get("VIEWPORT_Menubar_Map_Lighting_Off").to_owned()),
            source: sources.get(field).cloned(),
        });
    };
    macro_rules! text {
        ($key:literal, $($value:expr),+) => {
            texts.format(concat!("VIEWPORT_Rendering_Post_", $key), &[$(&$value),+])
        };
    }

    let exposure = effects.auto_exposure;
    let value = text!(
        "Auto_Exposure_Value",
        three(lighting.middle_gray),
        three(exposure.adaption_min),
        three(exposure.adaption_max),
        three(exposure.light_adapt_speed),
        three(exposure.dark_adapt_speed)
    );
    row("Auto_Exposure", profile.auto_exposure_field(), lighting.auto_exposure.then_some(value));
    let bloom = effects.bloom;
    let value =
        text!("Bloom_Value", bloom.num_levels, three(bloom.threshold), three(bloom.luminance), three(bloom.alpha));
    row("Bloom", "Gs Presents【Bloom】 Enable", bloom.is_enabled.then_some(value));
    let glow = effects.glow;
    let value = text!(
        "Glow_Value",
        glow.num_levels,
        three(glow.final_color_scale),
        three(glow.blur_rgb_scale),
        three(glow.blur_alpha_scale)
    );
    row("Glow", "Glow Filter-Glow Enable", glow.is_enabled.then_some(value));
    let shaft = effects.light_shaft;
    let from = match shaft.enable_ref_light {
        true => text!("Light_Shaft_From_Light", shaft.light_bank_id, shaft.light_id),
        false => angle(shaft.angle),
    };
    let value =
        text!("Light_Shaft_Value", from, three(shaft.sky_mask_size_angle), three(shaft.blur_range), shaft.blur_count);
    row("Light_Shaft", "GS Presents - LightShaft Enable", shaft.is_enabled.then_some(value));
    let fog = effects.volumetric_fog;
    let value =
        text!("Volumetric_Fog_Value", fog.volume_width, fog.volume_depth, three(fog.near_depth), three(fog.far_depth));
    row("Volumetric_Fog", "VolumetricFog Enable", fog.is_enabled.then_some(value));
    let value = text!(
        "Height_Fog_Value",
        general(fog.fixed_density),
        general(fog.height_fog_density_scale),
        general(fog.height_fog_distribution),
        three(fog.height_fog_offset),
        three(fog.scattering_g),
        three(fog.game_scale)
    );
    row("Height_Fog", "VolumetricFog Global HeightFogDensity Scale", Some(value));
    row("Fog_Sky", "VolumetricFog SkyLight SkyColor", Some(color(fog.sky_color)));
    let value = text!("Fog_Sun_Value", color(fog.direct_color), color(fog.opposite_color));
    row("Fog_Sun", "VolumetricFog DirLight DirectColor", Some(value));
    let ssao = effects.ssao;
    let value = text!(
        "Ssao_Value",
        three(ssao.scale),
        three(ssao.offset),
        three(ssao.kernel_min),
        three(ssao.kernel_max),
        three(ssao.depth_fade_start)
    );
    row("Ssao", "SSAO - Edit-Ver2 AO Scale", Some(value));
    let Vector4 { x, y, z, w } = ssao.light_weights;
    let value = format!("({}, {}, {}, {})", three(x), three(y), three(z), three(w));
    row("Ssao_Weights", "Directional Light SsaoWeight0", Some(value));
    let ssr = effects.ssr;
    let value = text!(
        "Ssr_Value",
        three(ssr.shininess_reject_threshold),
        three(ssr.fresnel_reject_threshold),
        three(ssr.fade_to_viewer_start)
    );
    row("Ssr", "SSR Enable", ssr.is_enabled.then_some(value));
    let smoothing = effects.anti_alias;
    let value = text!(
        "Anti_Alias_Value",
        smoothing.kind,
        three(smoothing.fxaa_span_max),
        smoothing.jitter_count,
        three(smoothing.feedback_weight)
    );
    row("Anti_Alias", "AntiAlias - AntiAliasType", smoothing.is_enabled.then_some(value));

    // Each number with the table that it was found as
    let grading = effects.color_grading;
    let table = |id: i32| {
        let place = luts.and_then(|luts| Some((luts, luts.find(&light.lut_area, id, profile.lut_own_area_only)?)));
        match place.and_then(|(luts, place)| luts.owner(place, id)) {
            Some(owner) => format!("{id} ({owner}_CGrading{id:04})"),
            None => text!("Color_Grading_Missing", id),
        }
    };
    let value = (grading.is_enabled && grading.lut_source_id >= 0).then(|| {
        let first = table(grading.lut_source_id);
        match grading.next_lut_source_id == grading.lut_source_id {
            true => text!("Color_Grading_Value", first),
            false => text!("Color_Grading_Blend", first, table(grading.next_lut_source_id), two(grading.blend)),
        }
    });
    row("Color_Grading", "Yebis-LutSourceId", value);
    let wet = effects.wet;
    let value = text!(
        "Wet_Value",
        three(wet.albedo_rate),
        color(wet.override_albedo),
        three(wet.shininess_rate),
        three(wet.override_shininess),
        two(wet.wetness)
    );
    row("Wet", "Wet-AlbedoRate", (wet.albedo_rate > 0.0 || wet.shininess_rate > 0.0).then_some(value));
    rows
}

/// What the table of Demon's Souls has no rows for
fn notes(texts: &Localization, scene: &MapLighting, settings: &ViewportSettings) -> Vec<String> {
    let parts = |Vector3 { x, y, z }: Vector3| format!("{}, {}, {}", two(x), two(y), two(z));
    macro_rules! text {
        ($key:literal, $($value:expr),+) => {
            texts.format(concat!("VIEWPORT_Rendering_DrawParam_", $key), &[$(&$value),+])
        };
    }
    let shadow = scene.shadow;
    let correction = scene.tone_correction;
    let fog = scene.post_effects.distance_fog;
    let env = &scene.env;
    vec![
        match shadow.light_angle.filter(|_| shadow.cascade_count > 0) {
            Some(light) => text!(
                "Shadow_Values",
                angle(light),
                two(shadow.density),
                one(shadow.near),
                one(shadow.far_fade_start),
                one(shadow.far_distance())
            ),
            None => texts.get("VIEWPORT_Rendering_DrawParam_Shadow_Off").to_owned(),
        },
        text!(
            "ToneCorrect_Values",
            parts(correction.brightness),
            parts(correction.contrast),
            two(correction.saturation),
            one(correction.hue)
        ),
        match fog.is_enabled {
            true => text!("Fog_Values", one(fog.begin), one(fog.end), two(fog.max_density), color(fog.color)),
            false => texts.get("VIEWPORT_Rendering_DrawParam_Fog_Off").to_owned(),
        },
        match env.is_enabled && settings.Viewport_Map_DrawParam_Env_Lighting {
            true => {
                let name = |name: &Option<String>| name.clone().unwrap_or_default();
                let specular = env.specular_textures.iter().map(name).collect::<Vec<_>>().join(", ");
                text!(
                    "Env_Textures",
                    name(&env.diffuse_texture),
                    color(env.diffuse_color),
                    specular,
                    color(env.specular_color)
                )
            }
            false => texts.get("VIEWPORT_Rendering_DrawParam_Env_Off").to_owned(),
        },
    ]
}
