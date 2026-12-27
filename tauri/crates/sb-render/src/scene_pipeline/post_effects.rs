//! The effects over the whole picture at one time of day, as the GPARAMs of a map give them. The passes of later packages read
//! them. The defaults are those of Elden Ring's `mapbase`, or of `m10_00_0000` for what that leaves out.

#![allow(clippy::approx_constant)] // The numbers are those of the files, not quite those of the circle

use sb_io::{Vector2, Vector3, Vector4};

macro_rules! effects {
    ($(
        $(#[$attribute:meta])*
        $name:ident {
            $($(#[$field_attribute:meta])* $field:ident: $type:ty = $default:expr,)*
        }
    )*) => {$(
        $(#[$attribute])*
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct $name {
            $($(#[$field_attribute])* pub $field: $type,)*
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $default,)* }
            }
        }
    )*};
}

/// See the [module](self)
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PostEffects {
    pub auto_exposure: AutoExposure,
    pub bloom: Bloom,
    pub glow: Glow,
    pub light_shaft: LightShaft,
    pub volumetric_fog: VolumetricFog,
    pub ssao: Ssao,
    pub ssr: Ssr,
    pub anti_alias: AntiAlias,
    pub color_grading: ColorGrading,
    pub wet: Wet,
    pub distance_fog: DistanceFog,
}

effects! {
    /// The fog of Demon's Souls and Bloodborne: none before `begin`, and `max_density` from `end` on, in metres along the
    /// view
    DistanceFog {
        is_enabled: bool = false,
        begin: f32 = 0.0,
        end: f32 = 100.0,
        max_density: f32 = 1.0,
        color: Vector4 = Vector4::new(0.5, 0.5, 0.5, 1.0),
        /// As in Bloodborne: `max_density * (1 - 2^(-density * (distance - begin)))`, without an end
        is_exponential: bool = false,
        density: f32 = 0.0,
    }

    /// `adaption_min` and `adaption_max` are taken to be stops around the exposure
    AutoExposure {
        light_adapt_speed: f32 = 0.25,
        dark_adapt_speed: f32 = 0.25,
        center_weight: f32 = 7.0,
        adaption_max: f32 = 0.4,
        adaption_min: f32 = -0.5,
    }

    /// Called glare in the files
    Bloom {
        is_enabled: bool = true,
        num_levels: i32 = 5,
        luminance: f32 = 1.0,
        threshold: f32 = 1.0,
        alpha: f32 = 0.25,
        gaussian_radius_scale: f32 = 1.0,
        saturate_control: f32 = 0.0,
        smooth: f32 = 1.0,
    }

    /// As the bloom, but of the light that surfaces give off themselves
    Glow {
        is_enabled: bool = true,
        num_levels: i32 = 7,
        blur_smoothness: f32 = 1.2,
        final_color_scale: f32 = 5.0,
        blur_sample_scale: f32 = 1.0,
        blur_rgb_scale: f32 = 1.5,
        blur_alpha_scale: f32 = 1.0,
    }

    LightShaft {
        is_enabled: bool = true,
        /// As [`DirectionalLight::angle`](super::DirectionalLight::angle)
        angle: Vector2 = Vector2::new(-1.570796, 0.0),
        /// They come from the light that the two numbers name, in place of `angle`
        enable_ref_light: bool = false,
        light_bank_id: i32 = 0,
        light_id: i32 = 0,
        high_quality_sky_mask: bool = false,
        sky_mask_mode: i32 = 0,
        mask_depth_threshold: f32 = 1000.0,
        sky_mask_size_angle: f32 = 1.0471976,
        sky_mask_center_power: f32 = 2.0,
        sky_multiply_color: Vector4 = Vector4::ONE,
        sky_add_color: Vector4 = Vector4::ZERO,
        sky_color_saturate: f32 = 0.0,
        sky_color_threshold: f32 = 0.0,
        exposure_influence_add_color: f32 = 0.0,
        parallel_begin_angle: f32 = 0.0,
        parallel_end_angle: f32 = 0.0,
        fade_out_begin_angle: f32 = 0.0,
        fade_out_end_angle: f32 = 0.0,
        blur_range: f32 = 1.5,
        blur_range_parallel: f32 = 0.2,
        blur_falloff: f32 = 1.0,
        blur_count: i32 = 2,
    }

    /// Fog in a volume of `volume_width` cells across and `volume_depth` slices between the two depths
    VolumetricFog {
        is_enabled: bool = true,
        /// Taken to divide the density. What the game does with it isn't known.
        game_scale: f32 = 1.0,
        volume_width: i32 = 96,
        volume_depth: i32 = 24,
        near_depth: f32 = 0.1,
        far_depth: f32 = 300.0,
        fog_end_depth: f32 = 300.0,
        enable_analytical_fog: bool = false,
        fixed_density: f32 = 1e-05,
        scattering_g: f32 = 0.2,
        local_light_scale: f32 = 1.0,
        local_light_dist_scale: f32 = 0.5,
        height_fog_distribution: f32 = 0.06,
        height_fog_offset: f32 = 0.0,
        height_fog_density_scale: f32 = 0.004,
        absorption_scale: Vector3 = Vector3::ZERO,
        sky_color: Vector4 = Vector4::new(0.490196, 0.54902, 0.509804, 0.05),
        sky_height_atten: f32 = 0.0,
        sky_start_distance: f32 = 3.0,
        dir_light_bank_id: i32 = 160000000,
        dir_light_id: i32 = 0,
        direct_color: Vector4 = Vector4::new(0.901961, 0.980392, 0.843137, 0.2),
        opposite_color: Vector4 = Vector4::new(1.0, 1.0, 1.0, 0.05),
        dir_height_atten: f32 = 0.0,
        dir_start_distance: f32 = 3.0,
        shadow_sample_count: i32 = 8,
        sample_count: i32 = 8,
    }

    /// Ambient occlusion
    Ssao {
        use_normal: bool = true,
        use_reprojection: bool = true,
        sample_offset: f32 = 5.0,
        scale: f32 = 1.5,
        offset: f32 = -0.25,
        kernel_base_distance: f32 = 100.0,
        kernel_min: f32 = 2.0,
        kernel_max: f32 = 5.0,
        depth_fade_start: f32 = 3800.0,
        depth_fade_range: f32 = 100.0,
        precision_depth: f32 = 4000.0,
        depth_reject_rate: f32 = 0.02,
        geom_bent_offset: f32 = 0.0,
        /// How much it darkens the sun, Light1, LocalLight1 and LocalLight2
        light_weights: Vector4 = Vector4::UNIT_X,
    }

    /// Reflections of what is on the screen
    Ssr {
        is_enabled: bool = true,
        traverse_mode: i32 = 0,
        shininess_reject_threshold: f32 = 0.35,
        depth_reject_threshold: f32 = 10000.0,
        fade_to_viewer_start: f32 = 0.1,
        fresnel_reject_threshold: f32 = 0.15,
        step_scale_min: f32 = 6.0,
        step_scale_max: f32 = 10.0,
        mip_scale: f32 = 1.0,
        mip_offset: f32 = 0.0,
        depth_fade_range: f32 = 10.0,
        crack_detect_factor: f32 = 1.02,
        blur_sigma: f32 = 0.0,
        blur_sigma_mip: f32 = 4.0,
    }

    AntiAlias {
        is_enabled: bool = true,
        /// 5 is temporal, and 4 is drawn as FXAA
        kind: i32 = 5,
        fxaa_alpha: f32 = 1.0,
        fxaa_reduce_min: f32 = 0.0078125,
        fxaa_reduce_mul: f32 = 0.125,
        fxaa_span_max: f32 = 8.0,
        feedback_weight: f32 = 0.95,
        /// After how many frames the camera is moved by the same part of a pixel again
        jitter_count: i32 = 8,
        sharpen_intensity: f32 = 0.25,
        sharpen_range_min: f32 = -2.0,
        sharpen_range_max: f32 = 2.0,
        /// The depths between the four bands of `cancel_by_depth`
        border_depth: Vector3 = Vector3::new(60.0, 250.0, 800.0),
        /// How much of `feedback_weight` each band takes away, the nearest first
        cancel_by_depth: Vector4 = Vector4::new(0.0, 0.2, 0.4, 0.8),
    }

    /// Two tables of colours and how far it is from the first to the second. -1 is none. The tables themselves are
    /// [`ColorLuts`](super::ColorLuts).
    ColorGrading {
        is_enabled: bool = false,
        lut_source_id: i32 = -1,
        next_lut_source_id: i32 = -1,
        blend: f32 = 0.0,
        fade_time: f32 = 1.0,
    }

    /// Surfaces in the rain, which lean towards an albedo and a shininess by a rate. Only the weathers of Elden Ring set the
    /// rates.
    Wet {
        override_albedo: Vector4 = Vector4::UNIT_W,
        override_shininess: f32 = 1.0,
        albedo_rate: f32 = 0.0,
        shininess_rate: f32 = 0.0,
        /// How wet they are, which the params of the weather say, not the GPARAM
        wetness: f32 = 0.0,
    }
}
