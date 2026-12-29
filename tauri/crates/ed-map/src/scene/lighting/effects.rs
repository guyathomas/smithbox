//! GPARAM parameter keys have to match the game files, including punctuation and misspellings.
use super::reader::Reader;
use sb_render::scene_pipeline::PostEffects;

pub(super) fn read(reader: &mut Reader, light_set: i32, effects: &mut PostEffects) {
    macro_rules! fields {
        ($part:ident,$group:literal,$id:expr,{$($field:ident$(.$component:ident)?:$name:literal),* $(,)?}) => {
            $($part.$field$(.$component)? = reader.get($group,$name,$id,$part.$field$(.$component)?);)*
        }
    }

    let exposure = &mut effects.auto_exposure;
    fields!(exposure, "Tone Map[Yebis]", 0, {
        light_adapt_speed: "GS Presents - ToneMap-AutoExposure LightAdapt Speed",
        dark_adapt_speed: "GS Presents - ToneMap-AutoExposure DarkAdapt Speed",
        center_weight: "GS Presents - ToneMap-AutoExposure Center Weight",
        adaption_max: "GS Presents - ToneMap-AutoExposure Adaption Max",
        adaption_min: "GS Presents - ToneMap-AutoExposure Adaption Min",
    });

    let bloom = &mut effects.bloom;
    fields!(bloom, "Bloom[Yebis]", 0, {
        is_enabled: "Gs Presents【Bloom】 Enable",
        num_levels: "Gs Presents-GlareNumLevels",
        luminance: "Gs Presents-Glare Luminance",
        threshold: "Gs Presents-Glare Threshold",
        alpha: "Gs Presents-GlareBloom Alpha",
        gaussian_radius_scale: "Gs Presents-GlareBloom GaussianRadiusScale",
        saturate_control: "Gs Presents-GlareBloom Sturate Ctrl",
        smooth: "Gs Presents-GlareBloom Smooth",
    });

    let glow = &mut effects.glow;
    fields!(glow, "Glow Filter-Editor", 0, {
        is_enabled: "Glow Filter-Glow Enable",
        num_levels: "Glow Filter - Glow NumLevels",
        blur_smoothness: "Glow Filter - Blur Smoothness",
        final_color_scale: "New Glow Filter-Glow - FinalColorScale",
        blur_sample_scale: "Glow Filter-Glow - BlurSampleScale",
        blur_rgb_scale: "Glow Filter-Glow - Blur RgbScale",
        blur_alpha_scale: "Glow Filter-Glow - Blur AlphaScale",
    });

    let shaft = &mut effects.light_shaft;
    fields!(shaft, "LightShaft[Yebis]", 0, {
        is_enabled: "GS Presents - LightShaft Enable",
    });
    shaft.angle = reader.angle("LightShaft[Yebis]", "GS Presents - LightShaft Angle", 0, shaft.angle);
    fields!(shaft, "LightShaft[Yebis]", 0, {
        enable_ref_light: "GS Presents - LightShaft EnableRefLight",
        light_bank_id: "GS Presents - LightShaft LightBankId",
        light_id: "GS Presents - LightShaft LightId",
        high_quality_sky_mask: "GS Presents - LightShaft HighQualitySkyMask",
        sky_mask_mode: "GS Presents - LightShaft SkyMaskMode",
        mask_depth_threshold: "GS Presents - LightShaft MaskDepthThreshold",
        sky_mask_size_angle: "GS Presents - LightShaft SkyMaskSizeAngle",
        sky_mask_center_power: "GS Presents - LightShaft SkyMaskCenterPower",
        sky_multiply_color: "GS Presents - Sky Multiply Color",
        sky_add_color: "GS Presents - Sky Add Color",
        sky_color_saturate: "GS Presents - LightShaft SkyColorSaturate",
        sky_color_threshold: "GS Presents - LightShaft SkyColorThreshold",
        exposure_influence_add_color: "GS Presents - ExposureInfluenceRate AddColor",
        parallel_begin_angle: "GS Presents - Parallel mode begin ang",
        parallel_end_angle: "GS Presents - Parallel mode end ang",
        fade_out_begin_angle: "GS Presents - Fade out begin ang",
        fade_out_end_angle: "GS Presents - Fade out end ang",
        blur_range: "GS Presents - ShaftBlurRange",
        blur_range_parallel: "GS Presents - LightShaft ShaftBlurRange for Parallel",
        blur_falloff: "GS Presents - LightShaft ShaftBlurFallOff",
        blur_count: "GS Presents - LightShaft ShaftBlurCount",
    });

    let fog = &mut effects.volumetric_fog;
    fields!(fog, "VolumetricFog ParamEditor", 0, {
        is_enabled: "VolumetricFog Enable",
        game_scale: "VolumetricFog GameScale",
        volume_width: "VolumetricFog VolumeWidth",
        volume_depth: "VolumetricFog VolumeDepth",
        near_depth: "VolumetricFog NearDepth",
        far_depth: "VolumetricFog FarDepth",
        fog_end_depth: "VolumetricFog FogEndDepth",
        enable_analytical_fog: "VolumetricFog EnableAnalyticalFog",
        fixed_density: "VolumetricFog Global FixedDensity",
        scattering_g: "VolumetricFog Global ScatteringG",
        local_light_scale: "VolumetricFog Global LocalLightScale",
        local_light_dist_scale: "VolumetricFog Global LocalLightDistScale",
        height_fog_distribution: "VolumetricFog Global HeightFogDistribution",
        height_fog_offset: "VolumetricFog Global HeightFogOffset",
        height_fog_density_scale: "VolumetricFog Global HeightFogDensity Scale",
        absorption_scale: "VolumetricFog Global AbsorptionScale",
        sky_color: "VolumetricFog SkyLight SkyColor",
        sky_height_atten: "VolumetricFog SkyLight HeightAtten",
        sky_start_distance: "VolumetricFog SkyLight StartDist",
        dir_light_bank_id: "VolumetricFog DirLight LightBankId",
        dir_light_id: "VolumetricFog DirLight LightId",
        direct_color: "VolumetricFog DirLight DirectColor",
        opposite_color: "VolumetricFog DirLight OppositeColor",
        dir_height_atten: "VolumetricFog DirLight HeightAtten",
        dir_start_distance: "VolumetricFog DirLight StartDist",
        shadow_sample_count: "VolumetricFog DirLight ShadowSampleCount",
        sample_count: "VolumetricFog Config SampleCount",
    });

    let ssao = &mut effects.ssao;
    fields!(ssao, "SSAO Editor", 0, {
        use_normal: "SSAO - Edit-UseNormal",
        use_reprojection: "SSAO - Edit-UseReProj",
        sample_offset: "SSAO - Edit-Ver2 Sample Offset",
        scale: "SSAO - Edit-Ver2 AO Scale",
        offset: "SSAO - Edit-Ver2 AO Offset",
        kernel_base_distance: "SSAO - Edit-Ver2 Kernel Scale Base Dist",
        kernel_min: "SSAO - Edit-Ver2 Kernel Scale Min",
        kernel_max: "SSAO - Edit-Ver2 Kernel Scale Max",
        depth_fade_start: "SSAO - Edit-Ver2 DepthFadeStart",
        depth_fade_range: "SSAO - Edit-Ver2 DepthFadeRange",
        precision_depth: "SSAO - Edit-Ver2 PrecisionDepth",
        depth_reject_rate: "SSAO - Edit-Ver2 Depth Reject Rate",
        geom_bent_offset: "SSAO - Edit-Ver2 Geom Bent Offset",
    });
    fields!(ssao, "LightSet ParamEditor", light_set, {
        light_weights.x: "Directional Light SsaoWeight0",
        light_weights.y: "Directional Light SsaoWeight1",
        light_weights.z: "Directional Light SsaoWeight2",
        light_weights.w: "Directional Light SsaoWeight3",
    });

    let ssr = &mut effects.ssr;
    fields!(ssr, "SSR ParamEditor", 0, {
        is_enabled: "SSR Enable",
        traverse_mode: "SSR TraverseMode",
        shininess_reject_threshold: "SSR Shininess Reject Threshold",
        depth_reject_threshold: "SSR Depth Reject Threshold",
        fade_to_viewer_start: "SSR Fade To Viewer Start",
        fresnel_reject_threshold: "SSR Fresnel Reject Threshold",
        step_scale_min: "SSR Ray Trace Step Scale Min",
        step_scale_max: "SSR Ray Trace Step Scale Max",
        mip_scale: "SSR Display Mip Scale",
        mip_offset: "SSR Display Mip Offset",
        depth_fade_range: "SSR Depth Fade Range",
        crack_detect_factor: "SSR Geom Crack Detect Factor",
        blur_sigma: "SSR Tex Blur Sigma",
        blur_sigma_mip: "SSR Tex Blur Sigma for Mip",
    });

    let aa = &mut effects.anti_alias;
    fields!(aa, "Anti-Alias-Editor", 0, {
        is_enabled: "Yebis-Anti-Alias Enable",
        kind: "AntiAlias - AntiAliasType",
        fxaa_alpha: "AntiAlias - fFxaaAlpha",
        fxaa_reduce_min: "AntiAlias - FxaaReduceMin",
        fxaa_reduce_mul: "AntiAlias - FxaaReduceMul",
        fxaa_span_max: "AntiAlias - FxaaSpanMax",
        feedback_weight: "AntiAlias - FeedbackWeight",
        jitter_count: "AntiAlias - JitterCount",
        sharpen_intensity: "AntiAlias - SharpenIntensity",
        sharpen_range_min: "AntiAlias - SharpenRangeMin",
        sharpen_range_max: "AntiAlias - SharpenRangeMax",
        border_depth.x: "AntiAlias - FBWeightBorderDepth(0)",
        border_depth.y: "AntiAlias - FBWeightBorderDepth(1)",
        border_depth.z: "AntiAlias - FBWeightBorderDepth(2)",
        cancel_by_depth.x: "AntiAlias - FBWeightCancelByDepth(0)",
        cancel_by_depth.y: "AntiAlias - FBWeightCancelByDepth(1)",
        cancel_by_depth.z: "AntiAlias - FBWeightCancelByDepth(2)",
        cancel_by_depth.w: "AntiAlias - FBWeightCancelByDepth(3)",
    });

    let grading = &mut effects.color_grading;
    fields!(grading, "ColorGrading[Yebis]", 0, {
        is_enabled: "Yebis-ColorGrading-Enable",
    });
    (grading.lut_source_id, grading.next_lut_source_id, grading.blend) =
        reader.pair("ColorGrading[Yebis]", "Yebis-LutSourceId", 0, grading.lut_source_id);
    fields!(grading, "ColorGrading[Yebis]", 0, {
        fade_time: "ColorGrading FadeTime",
    });

    let wet = &mut effects.wet;
    fields!(wet, "Wet ParamEditor", 0, {
        override_albedo: "Wet-OverrideAlbedo",
        override_shininess: "Wet-OverrideShininess",
        albedo_rate: "Wet-AlbedoRate",
        shininess_rate: "Wet-ShininessRate",
    });
}
