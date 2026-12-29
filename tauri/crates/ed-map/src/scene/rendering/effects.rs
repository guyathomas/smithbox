//! Values presented alongside the GPARAM field that supplied them. Keep the
//! wording in the UI, including the disabled and missing-table cases.
use sb_render::scene_pipeline::LightingProfile;
use serde::Serialize;
use ts_rs::TS;

use super::status::v4;
use crate::scene::lighting::Resolved;

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub(super) struct EffectSetting {
    key: String,
    source: Option<String>,
    values: Vec<String>,
    reference: Option<(i32, i32)>,
    missing: Vec<i32>,
}

pub(super) fn of(profile: &LightingProfile, resolved: &Resolved) -> Vec<EffectSetting> {
    let light = &resolved.light;
    let post = light.post_effects;
    let mut settings = Vec::new();
    let f = |value: f32| format!("{value:.3}");
    let mut add = |key: &str, source: &str, enabled: bool, values: Vec<String>| {
        settings.push(EffectSetting {
            key: key.to_owned(),
            source: resolved.sources.get(source).cloned(),
            values: if enabled { values } else { Vec::new() },
            reference: None,
            missing: Vec::new(),
        });
    };
    let exp = post.auto_exposure;
    add(
        "Auto_Exposure",
        profile.auto_exposure_field(),
        light.auto_exposure,
        vec![
            f(light.middle_gray),
            f(exp.adaption_min),
            f(exp.adaption_max),
            f(exp.light_adapt_speed),
            f(exp.dark_adapt_speed),
        ],
    );
    let bloom = post.bloom;
    add(
        "Bloom",
        "Gs Presents【Bloom】 Enable",
        bloom.is_enabled,
        vec![bloom.num_levels.to_string(), f(bloom.threshold), f(bloom.luminance), f(bloom.alpha)],
    );
    let glow = post.glow;
    add(
        "Glow",
        "Glow Filter-Glow Enable",
        glow.is_enabled,
        vec![glow.num_levels.to_string(), f(glow.final_color_scale), f(glow.blur_rgb_scale), f(glow.blur_alpha_scale)],
    );
    let shaft = post.light_shaft;
    add(
        "Light_Shaft",
        "GS Presents - LightShaft Enable",
        shaft.is_enabled,
        vec![
            format!("{:.1}° {:.1}°", shaft.angle.x.to_degrees(), shaft.angle.y.to_degrees()),
            f(shaft.sky_mask_size_angle),
            f(shaft.blur_range),
            shaft.blur_count.to_string(),
        ],
    );
    let fog = post.volumetric_fog;
    add(
        "Volumetric_Fog",
        "VolumetricFog Enable",
        fog.is_enabled,
        vec![fog.volume_width.to_string(), fog.volume_depth.to_string(), f(fog.near_depth), f(fog.far_depth)],
    );
    add(
        "Height_Fog",
        "VolumetricFog Global HeightFogDensity Scale",
        true,
        vec![
            fog.fixed_density.to_string(),
            fog.height_fog_density_scale.to_string(),
            fog.height_fog_distribution.to_string(),
            f(fog.height_fog_offset),
            f(fog.scattering_g),
            f(fog.game_scale),
        ],
    );
    add("Fog_Sky", "VolumetricFog SkyLight SkyColor", true, vec![v4(fog.sky_color)]);
    add("Fog_Sun", "VolumetricFog DirLight DirectColor", true, vec![v4(fog.direct_color), v4(fog.opposite_color)]);
    let ao = post.ssao;
    add(
        "Ssao",
        "SSAO - Edit-Ver2 AO Scale",
        true,
        vec![f(ao.scale), f(ao.offset), f(ao.kernel_min), f(ao.kernel_max), f(ao.depth_fade_start)],
    );
    add("Ssao_Weights", "Directional Light SsaoWeight0", true, vec![v4(ao.light_weights)]);
    let ssr = post.ssr;
    add(
        "Ssr",
        "SSR Enable",
        ssr.is_enabled,
        vec![f(ssr.shininess_reject_threshold), f(ssr.fresnel_reject_threshold), f(ssr.fade_to_viewer_start)],
    );
    let aa = post.anti_alias;
    add(
        "Anti_Alias",
        "AntiAlias - AntiAliasType",
        aa.is_enabled,
        vec![aa.kind.to_string(), f(aa.fxaa_span_max), aa.jitter_count.to_string(), f(aa.feedback_weight)],
    );
    let wet = post.wet;
    add(
        "Wet",
        "Wet-AlbedoRate",
        wet.albedo_rate > 0. || wet.shininess_rate > 0.,
        vec![
            f(wet.albedo_rate),
            v4(wet.override_albedo),
            f(wet.shininess_rate),
            f(wet.override_shininess),
            f(wet.wetness),
        ],
    );
    if shaft.enable_ref_light {
        if let Some(row) = settings.iter_mut().find(|e| e.key == "Light_Shaft") {
            row.reference = Some((shaft.light_bank_id, shaft.light_id));
        }
    }
    let lut = post.color_grading;
    let mut grade = EffectSetting {
        key: "Color_Grading".to_owned(),
        source: resolved.sources.get("Yebis-LutSourceId").cloned(),
        values: Vec::new(),
        reference: None,
        missing: vec![],
    };
    if lut.is_enabled && lut.lut_source_id >= 0 {
        let blend = lut.lut_source_id != lut.next_lut_source_id;
        for (idx, id) in
            [lut.lut_source_id, lut.next_lut_source_id].into_iter().take(if blend { 2 } else { 1 }).enumerate()
        {
            if let Some(name) = light.grading.as_ref().and_then(|g| g.luts.owner(g.slots[idx], id)) {
                grade.values.push(format!("{id} ({name}_CGrading{id:04})"));
            } else {
                grade.missing.push(id);
                grade.values.push(id.to_string());
            }
        }
        if blend {
            grade.values.push(f(lut.blend));
        }
    }
    settings.push(grade);
    settings
}
