//! How the GPARAMs of a map light it at a time of day. C#: `GparamLightingBank.Resolve`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_param::bank::ParamBanks;
use sb_contract::{Project, ProjectType};
use sb_io::{Vector2, Vector3, Vector4};
use sb_render::scene_pipeline::{DirectionalLight, ExposureModel, LightingProfile, MapLighting};
use sb_scripts::gparam::{Field, Gparam};

use crate::lighting::files::{self as gparams, keys_around, value_at, FromReading};

const LIGHT_SET: &str = "LightSet ParamEditor";
const TONE_MAP: &str = "Tone Map[Yebis]";
const DOMINANT: &str = "DominantLightMap:Editor";
const LIGHT_SHAFT: &str = "LightShaft[Yebis]";
const COLOR_GRADING: &str = "ColorGrading[Yebis]";
/// Of Bloodborne
const ENV_MAP: &str = "Env Map:Editor";
/// Of Bloodborne
const FOG: &str = "FogParamEditor";

/// The ID of the `LightSet` group for the scene
pub const SCENE_SET: i32 = 0;
/// That for characters
pub const MODEL_SET: i32 = 100;

/// Files with their names, in the order in which a field is looked for
pub type Chain = Vec<(String, Arc<Gparam>)>;

/// What is read, besides the light
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Resolved {
    pub lighting: MapLighting,
    /// Where each field that is in a file comes from, by its key: `m10_00_0000 #0`, with the ID
    pub sources: BTreeMap<&'static str, String>,
    /// All fields that are looked for in this game, as group and field
    pub asked: BTreeSet<(&'static str, &'static str)>,
}

/// `set` is the ID in the `LightSet` group. A file that doesn't have it is asked for 0, which is that of all other groups.
pub fn resolve(game: ProjectType, chain: &Chain, set: i32, hours: f32) -> Resolved {
    let profile = LightingProfile::of(game);
    let mut resolved = Resolved::default();
    resolved.lighting.post_effects = profile.default_effects();
    let Resolved { lighting, sources, asked } = &mut resolved;
    let reader = &mut Reader { chain, hours, sources, asked };
    read_lights(reader, set, lighting);
    read_fields(reader, set, lighting);
    read_exposure(reader, &profile, lighting);
    if game == ProjectType::BB {
        convert_bloodborne(reader, lighting);
    }
    let [sharpness, r, g, b] = [
        "Dominant Param  Dominant Sharpness RGB Scale",
        "Dominant Param  Dominant Sharpness R Scale",
        "Dominant Param  Dominant Sharpness G Scale",
        "Dominant Param  Dominant Sharpness B Scale",
    ]
    .map(|field| reader.get(DOMINANT, field, 1.0_f32));
    lighting.dominant_color = Vector3::new(r, g, b) * sharpness;
    let [sh, r, g, b] = [
        "Dominant Param  SH Color Scale",
        "Dominant Param  SH R Scale",
        "Dominant Param  SH G Scale",
        "Dominant Param  SH B Scale",
    ]
    .map(|field| reader.get(DOMINANT, field, 1.0_f32));
    lighting.sh_color = Vector3::new(r, g, b) * sh;
    resolved
}

/// Whether the weather wets surfaces, which its params say: 1 or 0
pub fn wetness(project: &Project, weather: i32) -> f32 {
    let wets = || {
        let params = project.parts.get::<ParamBanks>().ok()?.primary.get("WeatherParam")?;
        let param = params.param();
        let (id, time) = (param.column("GparamId")?, param.column("WetTime")?);
        let number = |row, column| param.value(row, column).ok()?.to_f64().ok();
        let is_wet =
            |row| number(row, id) == Some(f64::from(weather)) && number(row, time).is_some_and(|time| time > 0.0);
        Some((0..param.rows().len()).any(is_wet))
    };
    f32::from(u8::from(weather > 0 && wets().unwrap_or(false)))
}

struct Reader<'a> {
    chain: &'a Chain,
    hours: f32,
    sources: &'a mut BTreeMap<&'static str, String>,
    asked: &'a mut BTreeSet<(&'static str, &'static str)>,
}

impl Reader<'_> {
    /// The value of the first file that has one of this type, by what `read` makes of a field for an ID
    fn find<T>(
        &mut self,
        group: &'static str,
        key: &'static str,
        id: i32,
        read: impl Fn(&Field, i32) -> Option<T>,
    ) -> Option<T> {
        self.asked.insert((group, key));
        let mut of_files = self.chain.iter().filter_map(|(name, gparam)| {
            let field = gparams::field(gparams::group(gparam, group)?, key)?;
            let id = if field.values.ids().contains(&id) { id } else { 0 };
            Some((read(field, id)?, format!("{name} #{id}")))
        });
        let (value, source) = of_files.next()?;
        self.sources.insert(key, source);
        Some(value)
    }

    /// Leaves it as it is if no file has it
    fn read<T: FromReading>(&mut self, group: &'static str, key: &'static str, id: i32, into: &mut T) {
        let hours = self.hours;
        if let Some(value) = self.find(group, key, id, |field, id| T::take(value_at(field, id, hours, false)?)) {
            *into = value;
        }
    }

    fn read_angle(&mut self, group: &'static str, key: &'static str, id: i32, into: &mut Vector2) {
        let hours = self.hours;
        if let Some(angle) = self.find(group, key, id, |field, id| Vector2::take(value_at(field, id, hours, true)?)) {
            *into = angle;
        }
    }

    fn get<T: FromReading>(&mut self, group: &'static str, key: &'static str, mut usual: T) -> T {
        self.read(group, key, 0, &mut usual);
        usual
    }
}

/// Reads each field into its place. What no file has stays.
macro_rules! fields {
    ($reader:ident, $group:expr, $id:expr, { $($key:literal => $place:expr,)* }) => {
        $($reader.read($group, $key, $id, &mut $place);)*
    };
}

fn read_lights(reader: &mut Reader, set: i32, lighting: &mut MapLighting) {
    let keys = [
        ["Directional Light Angle0", "Directional Light DiffColor0", "Directional Light SpecColor0"],
        ["Directional Light Angle1", "Directional Light DiffColor1", "Directional Light SpecColor1"],
        [
            "Directional Light LocalLight Angle1",
            "Directional Light LocalLight DiffColor1",
            "Directional Light LocalLight SpecColor1",
        ],
        [
            "Directional Light LocalLight Angle2",
            "Directional Light LocalLight DiffColor2",
            "Directional Light LocalLight SpecColor2",
        ],
    ];
    for ([angle, diffuse, specular], light) in keys.into_iter().zip(lights(lighting)) {
        reader.read_angle(LIGHT_SET, angle, set, &mut light.angle);
        reader.read(LIGHT_SET, diffuse, set, &mut light.diffuse);
        reader.read(LIGHT_SET, specular, set, &mut light.specular);
    }
    // The sun and Light1 have no switch
    fields!(reader, LIGHT_SET, set, {
        "Directional LightLight1 FollowedCamera" => lighting.light1.follows_camera,
        "Directional Enable LocalLight1" => lighting.local_light1.is_enabled,
        "Directional Enable LocalLight2" => lighting.local_light2.is_enabled,
    });
}

fn lights(lighting: &mut MapLighting) -> [&mut DirectionalLight; 4] {
    [&mut lighting.sun, &mut lighting.light1, &mut lighting.local_light1, &mut lighting.local_light2]
}

/// The exposure as a factor, the middle gray in stops and the curve, whichever fields the game has them in
fn read_exposure(reader: &mut Reader, profile: &LightingProfile, lighting: &mut MapLighting) {
    let (exposure, auto_exposure) = (profile.exposure_field(), profile.auto_exposure_field());
    reader.read(TONE_MAP, auto_exposure, 0, &mut lighting.auto_exposure);
    if profile.exposure != ExposureModel::Yebis {
        match profile.exposure {
            ExposureModel::GsStops => lighting.exposure = reader.get(TONE_MAP, exposure, 0.0_f32).exp2(),
            _ => reader.read(TONE_MAP, exposure, 0, &mut lighting.exposure),
        }
        fields!(reader, TONE_MAP, 0, {
            "GS Presents - ToneMap-AutoExposure Middle Gray" => lighting.middle_gray,
            "GS Presents - ToneMap-ToneMapMode" => lighting.tone_map_mode,
        });
        return;
    }
    reader.read(TONE_MAP, exposure, 0, &mut lighting.exposure);
    let middle_gray = reader.get(TONE_MAP, "Yebis-MiddleGray", 0.0_f32);
    if middle_gray > 0.0 {
        lighting.middle_gray = middle_gray.log2();
    }
    lighting.tone_map_mode = match reader.get(TONE_MAP, "Yebis-ToneType", 2) {
        2 if profile.bloodborne_tone_map => MapLighting::BLOODBORNE,
        2 => MapLighting::YEBIS_FILMIC,
        _ => 0,
    };
    // The bounds are factors too, and are kept as stops around the exposure
    let min = reader.get(TONE_MAP, "Yebis-MinExposure", 0.0_f32);
    let max = reader.get(TONE_MAP, "Yebis-MaxExposure", 0.0_f32);
    let bounds = &mut lighting.post_effects.auto_exposure;
    if lighting.exposure > 0.0 {
        if min > 0.0 {
            bounds.adaption_min = (min / lighting.exposure).log2();
        }
        if max > 0.0 {
            bounds.adaption_max = (max / lighting.exposure).log2();
        }
    }
}

/// What the shaders of Bloodborne get for the values of its files, as was measured in the game
fn convert_bloodborne(reader: &mut Reader, lighting: &mut MapLighting) {
    let squared = |color: Vector4| Vector3::new(color.x * color.x, color.y * color.y, color.z * color.z);
    for light in lights(lighting) {
        for color in [&mut light.diffuse, &mut light.specular] {
            *color = squared(*color).extend(color.w * 0.09);
        }
    }
    // The files have it under one of two names
    let mut scales = ["Env Map: ColorScale", "EnvMap:ColorScale"].into_iter();
    if let Some(scale) =
        scales.find_map(|field| Some(reader.get(ENV_MAP, field, -1.0_f32)).filter(|scale| *scale >= 0.0))
    {
        lighting.env_map_scale = Vector3::splat(scale).extend(1.0);
    }
    // Without the fog of heights. The contrast is for a dark scene.
    let color = reader.get(FOG, "Fog-Color", Vector4::ZERO);
    let alpha = reader.get(FOG, "Fog-fogAlpha", 0.0_f32);
    let distance = reader.get(FOG, "Fog-Dist", 0.0_f32);
    let contrast = reader.get(FOG, "Fog-fogContrast", 0.0_f32);
    let fog = &mut lighting.post_effects.distance_fog;
    fog.is_enabled = alpha > 0.0 && distance > 0.0;
    fog.is_exponential = true;
    fog.begin = reader.get(FOG, "Fog-DistOffset", 0.0);
    fog.density = if distance > 0.0 { 1.0 / distance } else { 0.0 };
    fog.max_density = alpha * color.w;
    fog.color = (squared(color) * (1.0 - contrast).max(0.0)).extend(1.0);
}

fn read_fields(reader: &mut Reader, set: i32, lighting: &mut MapLighting) {
    fields!(reader, LIGHT_SET, set, {
        "Directional Light Hemi Color Up" => lighting.hemi_up,
        "Directional Light Hemi Color Down" => lighting.hemi_down,
        "Directional Light SsaoWeight0" => lighting.post_effects.ssao.light_weights.x,
        "Directional Light SsaoWeight1" => lighting.post_effects.ssao.light_weights.y,
        "Directional Light SsaoWeight2" => lighting.post_effects.ssao.light_weights.z,
        "Directional Light SsaoWeight3" => lighting.post_effects.ssao.light_weights.w,
    });
    fields!(reader, TONE_MAP, 0, {
        "GS Presents - ToneMap-ReinhardContrast" => lighting.reinhard_contrast,
        "GS Presents - ToneMap-ReinhardWhiteBalance" => lighting.reinhard_white_balance,
        "GS Presents - ToneMap-AutoExposure LightAdapt Speed" => lighting.post_effects.auto_exposure.light_adapt_speed,
        "GS Presents - ToneMap-AutoExposure DarkAdapt Speed" => lighting.post_effects.auto_exposure.dark_adapt_speed,
        "GS Presents - ToneMap-AutoExposure Center Weight" => lighting.post_effects.auto_exposure.center_weight,
        "GS Presents - ToneMap-AutoExposure Adaption Max" => lighting.post_effects.auto_exposure.adaption_max,
        "GS Presents - ToneMap-AutoExposure Adaption Min" => lighting.post_effects.auto_exposure.adaption_min,
    });
    fields!(reader, "ShadowParam ParamEditor", 0, {
        "ShadowParam - Shadow: Near" => lighting.shadow.near,
        "ShadowParam - Shadow: Cascade Dist 0->1" => lighting.shadow.cascade_splits.x,
        "ShadowParam - Shadow: Cascade Dist 1->2" => lighting.shadow.cascade_splits.y,
        "ShadowParam - Shadow: Cascade Dist 2->3" => lighting.shadow.cascade_splits.z,
        "ShadowParam - Shadow: Far Fade Start" => lighting.shadow.far_fade_start,
        "ShadowParam - Shadow: Far Fade Dist" => lighting.shadow.far_fade_distance,
        "ShadowParam - Shadow: Cascade Fade Range Scale" => lighting.shadow.cascade_fade_range_scale,
        "ShadowParam - Depth Bias" => lighting.shadow.depth_bias,
        "ShadowParam - Slope Scaled Depth Bias" => lighting.shadow.slope_scaled_depth_bias,
        "ShadowParam Cascade Count" => lighting.shadow.cascade_count,
        "ShadowParam - AlignTexel" => lighting.shadow.align_texel,
    });
    fields!(reader, "EnvironmentConfig ParamEditor", 0, {
        "EnvironmentConfig EnvMapColorConvert Hue" => lighting.env_map_hue,
        "EnvironmentConfig EnvMapColorConvert Saturate" => lighting.env_map_saturate,
        "EnvironmentConfig EnvMapColorConvert Shift" => lighting.env_map_shift,
        "EnvironmentConfig EnvMapColorConvert Scale" => lighting.env_map_scale,
    });
    fields!(reader, "Setting Info[Yebis]", 0, {
        "GS - BG Color-Data" => lighting.background_color,
    });
    fields!(reader, DOMINANT, 0, {
        "Dominant Param  Dominant Sharpness Offset" => lighting.dominant_sharpness_offset,
    });
    fields!(reader, "Bloom[Yebis]", 0, {
        "Gs Presents【Bloom】 Enable" => lighting.post_effects.bloom.is_enabled,
        "Gs Presents-GlareNumLevels" => lighting.post_effects.bloom.num_levels,
        "Gs Presents-Glare Luminance" => lighting.post_effects.bloom.luminance,
        "Gs Presents-Glare Threshold" => lighting.post_effects.bloom.threshold,
        "Gs Presents-GlareBloom Alpha" => lighting.post_effects.bloom.alpha,
        "Gs Presents-GlareBloom GaussianRadiusScale" => lighting.post_effects.bloom.gaussian_radius_scale,
        "Gs Presents-GlareBloom Sturate Ctrl" => lighting.post_effects.bloom.saturate_control,
        "Gs Presents-GlareBloom Smooth" => lighting.post_effects.bloom.smooth,
    });
    fields!(reader, "Glow Filter-Editor", 0, {
        "Glow Filter-Glow Enable" => lighting.post_effects.glow.is_enabled,
        "Glow Filter - Glow NumLevels" => lighting.post_effects.glow.num_levels,
        "Glow Filter - Blur Smoothness" => lighting.post_effects.glow.blur_smoothness,
        "New Glow Filter-Glow - FinalColorScale" => lighting.post_effects.glow.final_color_scale,
        "Glow Filter-Glow - BlurSampleScale" => lighting.post_effects.glow.blur_sample_scale,
        "Glow Filter-Glow - Blur RgbScale" => lighting.post_effects.glow.blur_rgb_scale,
        "Glow Filter-Glow - Blur AlphaScale" => lighting.post_effects.glow.blur_alpha_scale,
    });
    fields!(reader, LIGHT_SHAFT, 0, {
        "GS Presents - LightShaft Enable" => lighting.post_effects.light_shaft.is_enabled,
        "GS Presents - LightShaft EnableRefLight" => lighting.post_effects.light_shaft.enable_ref_light,
        "GS Presents - LightShaft LightBankId" => lighting.post_effects.light_shaft.light_bank_id,
        "GS Presents - LightShaft LightId" => lighting.post_effects.light_shaft.light_id,
        "GS Presents - LightShaft HighQualitySkyMask" => lighting.post_effects.light_shaft.high_quality_sky_mask,
        "GS Presents - LightShaft SkyMaskMode" => lighting.post_effects.light_shaft.sky_mask_mode,
        "GS Presents - LightShaft MaskDepthThreshold" => lighting.post_effects.light_shaft.mask_depth_threshold,
        "GS Presents - LightShaft SkyMaskSizeAngle" => lighting.post_effects.light_shaft.sky_mask_size_angle,
        "GS Presents - LightShaft SkyMaskCenterPower" => lighting.post_effects.light_shaft.sky_mask_center_power,
        "GS Presents - Sky Multiply Color" => lighting.post_effects.light_shaft.sky_multiply_color,
        "GS Presents - Sky Add Color" => lighting.post_effects.light_shaft.sky_add_color,
        "GS Presents - LightShaft SkyColorSaturate" => lighting.post_effects.light_shaft.sky_color_saturate,
        "GS Presents - LightShaft SkyColorThreshold" => lighting.post_effects.light_shaft.sky_color_threshold,
        "GS Presents - ExposureInfluenceRate AddColor" => lighting.post_effects.light_shaft.exposure_influence_add_color,
        "GS Presents - Parallel mode begin ang" => lighting.post_effects.light_shaft.parallel_begin_angle,
        "GS Presents - Parallel mode end ang" => lighting.post_effects.light_shaft.parallel_end_angle,
        "GS Presents - Fade out begin ang" => lighting.post_effects.light_shaft.fade_out_begin_angle,
        "GS Presents - Fade out end ang" => lighting.post_effects.light_shaft.fade_out_end_angle,
        "GS Presents - ShaftBlurRange" => lighting.post_effects.light_shaft.blur_range,
        "GS Presents - LightShaft ShaftBlurRange for Parallel" => lighting.post_effects.light_shaft.blur_range_parallel,
        "GS Presents - LightShaft ShaftBlurFallOff" => lighting.post_effects.light_shaft.blur_falloff,
        "GS Presents - LightShaft ShaftBlurCount" => lighting.post_effects.light_shaft.blur_count,
    });
    reader.read_angle(LIGHT_SHAFT, "GS Presents - LightShaft Angle", 0, &mut lighting.post_effects.light_shaft.angle);
    fields!(reader, "VolumetricFog ParamEditor", 0, {
        "VolumetricFog Enable" => lighting.post_effects.volumetric_fog.is_enabled,
        "VolumetricFog GameScale" => lighting.post_effects.volumetric_fog.game_scale,
        "VolumetricFog VolumeWidth" => lighting.post_effects.volumetric_fog.volume_width,
        "VolumetricFog VolumeDepth" => lighting.post_effects.volumetric_fog.volume_depth,
        "VolumetricFog NearDepth" => lighting.post_effects.volumetric_fog.near_depth,
        "VolumetricFog FarDepth" => lighting.post_effects.volumetric_fog.far_depth,
        "VolumetricFog FogEndDepth" => lighting.post_effects.volumetric_fog.fog_end_depth,
        "VolumetricFog EnableAnalyticalFog" => lighting.post_effects.volumetric_fog.enable_analytical_fog,
        "VolumetricFog Global FixedDensity" => lighting.post_effects.volumetric_fog.fixed_density,
        "VolumetricFog Global ScatteringG" => lighting.post_effects.volumetric_fog.scattering_g,
        "VolumetricFog Global LocalLightScale" => lighting.post_effects.volumetric_fog.local_light_scale,
        "VolumetricFog Global LocalLightDistScale" => lighting.post_effects.volumetric_fog.local_light_dist_scale,
        "VolumetricFog Global HeightFogDistribution" => lighting.post_effects.volumetric_fog.height_fog_distribution,
        "VolumetricFog Global HeightFogOffset" => lighting.post_effects.volumetric_fog.height_fog_offset,
        "VolumetricFog Global HeightFogDensity Scale" => lighting.post_effects.volumetric_fog.height_fog_density_scale,
        "VolumetricFog Global AbsorptionScale" => lighting.post_effects.volumetric_fog.absorption_scale,
        "VolumetricFog SkyLight SkyColor" => lighting.post_effects.volumetric_fog.sky_color,
        "VolumetricFog SkyLight HeightAtten" => lighting.post_effects.volumetric_fog.sky_height_atten,
        "VolumetricFog SkyLight StartDist" => lighting.post_effects.volumetric_fog.sky_start_distance,
        "VolumetricFog DirLight LightBankId" => lighting.post_effects.volumetric_fog.dir_light_bank_id,
        "VolumetricFog DirLight LightId" => lighting.post_effects.volumetric_fog.dir_light_id,
        "VolumetricFog DirLight DirectColor" => lighting.post_effects.volumetric_fog.direct_color,
        "VolumetricFog DirLight OppositeColor" => lighting.post_effects.volumetric_fog.opposite_color,
        "VolumetricFog DirLight HeightAtten" => lighting.post_effects.volumetric_fog.dir_height_atten,
        "VolumetricFog DirLight StartDist" => lighting.post_effects.volumetric_fog.dir_start_distance,
        "VolumetricFog DirLight ShadowSampleCount" => lighting.post_effects.volumetric_fog.shadow_sample_count,
        "VolumetricFog Config SampleCount" => lighting.post_effects.volumetric_fog.sample_count,
    });
    fields!(reader, "SSAO Editor", 0, {
        "SSAO - Edit-UseNormal" => lighting.post_effects.ssao.use_normal,
        "SSAO - Edit-UseReProj" => lighting.post_effects.ssao.use_reprojection,
        "SSAO - Edit-Ver2 Sample Offset" => lighting.post_effects.ssao.sample_offset,
        "SSAO - Edit-Ver2 AO Scale" => lighting.post_effects.ssao.scale,
        "SSAO - Edit-Ver2 AO Offset" => lighting.post_effects.ssao.offset,
        "SSAO - Edit-Ver2 Kernel Scale Base Dist" => lighting.post_effects.ssao.kernel_base_distance,
        "SSAO - Edit-Ver2 Kernel Scale Min" => lighting.post_effects.ssao.kernel_min,
        "SSAO - Edit-Ver2 Kernel Scale Max" => lighting.post_effects.ssao.kernel_max,
        "SSAO - Edit-Ver2 DepthFadeStart" => lighting.post_effects.ssao.depth_fade_start,
        "SSAO - Edit-Ver2 DepthFadeRange" => lighting.post_effects.ssao.depth_fade_range,
        "SSAO - Edit-Ver2 PrecisionDepth" => lighting.post_effects.ssao.precision_depth,
        "SSAO - Edit-Ver2 Depth Reject Rate" => lighting.post_effects.ssao.depth_reject_rate,
        "SSAO - Edit-Ver2 Geom Bent Offset" => lighting.post_effects.ssao.geom_bent_offset,
    });
    fields!(reader, "SSR ParamEditor", 0, {
        "SSR Enable" => lighting.post_effects.ssr.is_enabled,
        "SSR TraverseMode" => lighting.post_effects.ssr.traverse_mode,
        "SSR Shininess Reject Threshold" => lighting.post_effects.ssr.shininess_reject_threshold,
        "SSR Depth Reject Threshold" => lighting.post_effects.ssr.depth_reject_threshold,
        "SSR Fade To Viewer Start" => lighting.post_effects.ssr.fade_to_viewer_start,
        "SSR Fresnel Reject Threshold" => lighting.post_effects.ssr.fresnel_reject_threshold,
        "SSR Ray Trace Step Scale Min" => lighting.post_effects.ssr.step_scale_min,
        "SSR Ray Trace Step Scale Max" => lighting.post_effects.ssr.step_scale_max,
        "SSR Display Mip Scale" => lighting.post_effects.ssr.mip_scale,
        "SSR Display Mip Offset" => lighting.post_effects.ssr.mip_offset,
        "SSR Depth Fade Range" => lighting.post_effects.ssr.depth_fade_range,
        "SSR Geom Crack Detect Factor" => lighting.post_effects.ssr.crack_detect_factor,
        "SSR Tex Blur Sigma" => lighting.post_effects.ssr.blur_sigma,
        "SSR Tex Blur Sigma for Mip" => lighting.post_effects.ssr.blur_sigma_mip,
    });
    fields!(reader, "Anti-Alias-Editor", 0, {
        "Yebis-Anti-Alias Enable" => lighting.post_effects.anti_alias.is_enabled,
        "AntiAlias - AntiAliasType" => lighting.post_effects.anti_alias.kind,
        "AntiAlias - fFxaaAlpha" => lighting.post_effects.anti_alias.fxaa_alpha,
        "AntiAlias - FxaaReduceMin" => lighting.post_effects.anti_alias.fxaa_reduce_min,
        "AntiAlias - FxaaReduceMul" => lighting.post_effects.anti_alias.fxaa_reduce_mul,
        "AntiAlias - FxaaSpanMax" => lighting.post_effects.anti_alias.fxaa_span_max,
        "AntiAlias - FeedbackWeight" => lighting.post_effects.anti_alias.feedback_weight,
        "AntiAlias - JitterCount" => lighting.post_effects.anti_alias.jitter_count,
        "AntiAlias - SharpenIntensity" => lighting.post_effects.anti_alias.sharpen_intensity,
        "AntiAlias - SharpenRangeMin" => lighting.post_effects.anti_alias.sharpen_range_min,
        "AntiAlias - SharpenRangeMax" => lighting.post_effects.anti_alias.sharpen_range_max,
        "AntiAlias - FBWeightBorderDepth(0)" => lighting.post_effects.anti_alias.border_depth.x,
        "AntiAlias - FBWeightBorderDepth(1)" => lighting.post_effects.anti_alias.border_depth.y,
        "AntiAlias - FBWeightBorderDepth(2)" => lighting.post_effects.anti_alias.border_depth.z,
        "AntiAlias - FBWeightCancelByDepth(0)" => lighting.post_effects.anti_alias.cancel_by_depth.x,
        "AntiAlias - FBWeightCancelByDepth(1)" => lighting.post_effects.anti_alias.cancel_by_depth.y,
        "AntiAlias - FBWeightCancelByDepth(2)" => lighting.post_effects.anti_alias.cancel_by_depth.z,
        "AntiAlias - FBWeightCancelByDepth(3)" => lighting.post_effects.anti_alias.cancel_by_depth.w,
    });
    fields!(reader, COLOR_GRADING, 0, {
        "Yebis-ColorGrading-Enable" => lighting.post_effects.color_grading.is_enabled,
        "ColorGrading FadeTime" => lighting.post_effects.color_grading.fade_time,
    });
    fields!(reader, "Wet ParamEditor", 0, {
        "Wet-OverrideAlbedo" => lighting.post_effects.wet.override_albedo,
        "Wet-OverrideShininess" => lighting.post_effects.wet.override_shininess,
        "Wet-AlbedoRate" => lighting.post_effects.wet.albedo_rate,
        "Wet-ShininessRate" => lighting.post_effects.wet.shininess_rate,
    });
    // The tables of two times of day are blended, not their numbers
    let (hours, grading) = (reader.hours, &mut lighting.post_effects.color_grading);
    let tables = reader.find(COLOR_GRADING, "Yebis-LutSourceId", 0, |field, id| keys_around(field, id, hours));
    if let Some((from, to, blend)) = tables {
        (grading.lut_source_id, grading.next_lut_source_id, grading.blend) = (from, to, blend);
    }
}

/// The fields, as group and key, that change how a map of the game is lit
pub fn rendered_fields(game: ProjectType) -> BTreeSet<(&'static str, &'static str)> {
    match LightingProfile::of(game).is_supported {
        true => resolve(game, &Chain::new(), SCENE_SET, 0.0).asked,
        false => BTreeSet::new(),
    }
}
