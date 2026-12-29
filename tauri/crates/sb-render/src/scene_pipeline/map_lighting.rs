//! How a map is lit at one time of day, as its GPARAMs say, or the draw params of Demon's Souls. Who reads those files fills
//! it. Colours have their intensity in w, both in the units of the game.
//!
//! What a file doesn't say keeps the defaults here, which are those of Elden Ring's `mapbase`.

#![allow(clippy::approx_constant)] // The numbers are those of the files, not quite those of the circle

use sb_io::{Vector2, Vector3, Vector4};

use super::PostEffects;

/// A light without a place: the sun, or another one of a set
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DirectionalLight {
    /// In radians. x: the elevation, negative above the horizon, y: the yaw
    pub angle: Vector2,
    pub diffuse: Vector4,
    /// Of its highlights
    pub specular: Vector4,
    pub is_enabled: bool,
    /// It turns with the camera
    pub follows_camera: bool,
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self {
            angle: Vector2::new(-0.785398, 1.570796),
            diffuse: Vector4::ZERO,
            specular: Vector4::ZERO,
            is_enabled: true,
            follows_camera: false,
        }
    }
}

impl DirectionalLight {
    /// The direction it travels in
    pub fn direction(&self) -> Vector3 {
        angle_to_direction(self.angle)
    }
}

/// The direction that light with such an [angle](DirectionalLight::angle) travels in
pub fn angle_to_direction(angle: Vector2) -> Vector3 {
    let (elevation, yaw) = (angle.x, angle.y);
    Vector3::new(elevation.cos() * yaw.sin(), elevation.sin(), elevation.cos() * yaw.cos())
}

/// The cubes that light the maps of Demon's Souls in place of the sun
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EnvLighting {
    pub is_enabled: bool,
    /// The name of a texture
    pub diffuse_texture: Option<String>,
    /// From the broadest highlight to the sharpest
    pub specular_textures: [Option<String>; 4],
    /// Scales the diffuse cube
    pub diffuse_color: Vector4,
    /// Scales the specular cubes
    pub specular_color: Vector4,
}

/// A correction of the finished colours, in Demon's Souls
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToneCorrection {
    pub is_enabled: bool,
    pub brightness: Vector3,
    pub contrast: Vector3,
    pub saturation: f32,
    /// In degrees
    pub hue: f32,
}

impl Default for ToneCorrection {
    fn default() -> Self {
        Self { is_enabled: false, brightness: Vector3::ONE, contrast: Vector3::ONE, saturation: 1.0, hue: 0.0 }
    }
}

/// The shadows of the sun, whose map has up to 4 parts, each for a range of distances
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowSettings {
    /// Where the first part begins, in metres from the camera
    pub near: f32,
    /// Where each part gives way to the next
    pub cascade_splits: Vector3,
    /// Where shadows start to fade out, and over how many metres
    pub far_fade_start: f32,
    pub far_fade_distance: f32,
    /// The share of each part that blends into the next
    pub cascade_fade_range_scale: f32,
    pub depth_bias: i32,
    pub slope_scaled_depth_bias: f32,
    pub cascade_count: i32,
    /// The parts move by whole texels, so that the edges of shadows don't crawl while the camera moves
    pub align_texel: bool,
    /// The [angle](DirectionalLight::angle) that shadows are cast at, in Demon's Souls. `None` is that of the sun.
    pub light_angle: Option<Vector2>,
    /// How dark they are, from 0 to 1
    pub density: f32,
}

impl Default for ShadowSettings {
    fn default() -> Self {
        Self {
            near: 0.1,
            cascade_splits: Vector3::new(32.0, 160.0, 900.0),
            far_fade_start: 3000.0,
            far_fade_distance: 10.0,
            cascade_fade_range_scale: 0.05,
            depth_bias: 2,
            slope_scaled_depth_bias: 3.0,
            cascade_count: 4,
            align_texel: true,
            light_angle: None,
            density: 1.0,
        }
    }
}

impl ShadowSettings {
    /// Where the last part ends
    pub fn far_distance(&self) -> f32 {
        self.far_fade_start + self.far_fade_distance.max(0.0)
    }
}

/// See the [module](self)
#[derive(Debug, Clone, PartialEq)]
pub struct MapLighting {
    /// The set that characters are lit with. It has none itself.
    pub models: Option<Box<MapLighting>>,

    pub sun: DirectionalLight,
    pub light1: DirectionalLight,
    pub local_light1: DirectionalLight,
    pub local_light2: DirectionalLight,
    /// The light from above
    pub hemi_up: Vector4,
    pub hemi_down: Vector4,

    pub exposure: f32,
    pub auto_exposure: bool,
    pub middle_gray: f32,
    /// 7 is filmic and 8 is Reinhard with contrast and white balance, as in the files. The constants here are Smithbox's own.
    pub tone_map_mode: i32,
    pub reinhard_contrast: f32,
    pub reinhard_white_balance: f32,

    pub shadow: ShadowSettings,

    /// Of the reflections of the environment
    pub env_map_hue: f32,
    pub env_map_saturate: f32,
    pub env_map_shift: Vector4,
    pub env_map_scale: Vector4,

    pub background_color: Vector4,

    /// Added to the sharpness of the lightmaps of Dark Souls 3
    pub dominant_sharpness_offset: f32,
    /// Scales those lightmaps
    pub dominant_color: Vector3,
    /// Scales the light probes
    pub sh_color: Vector3,

    pub post_effects: PostEffects,
    /// Grading keys resolved against the project's shared LUT atlas.
    pub grading: Option<super::GradingSlots>,
    pub tone_correction: ToneCorrection,
    pub env: EnvLighting,
}

impl Default for MapLighting {
    fn default() -> Self {
        let sun = Vector4::new(1.0, 1.0, 1.0, 0.5);
        let hemisphere = Vector4::new(0.501961, 0.501961, 0.501961, 0.1);
        let local = DirectionalLight { is_enabled: false, ..Default::default() };
        Self {
            models: None,
            sun: DirectionalLight { diffuse: sun, specular: sun, ..Default::default() },
            light1: DirectionalLight::default(),
            local_light1: local,
            local_light2: local,
            hemi_up: hemisphere,
            hemi_down: hemisphere,
            exposure: 3.5,
            auto_exposure: false,
            middle_gray: -7.0,
            tone_map_mode: 8,
            reinhard_contrast: 1.35,
            reinhard_white_balance: 1.0,
            shadow: ShadowSettings::default(),
            env_map_hue: 0.0,
            env_map_saturate: 1.0,
            env_map_shift: Vector4::ONE,
            env_map_scale: Vector4::ONE,
            background_color: Vector4::splat(0.5),
            dominant_sharpness_offset: 0.0,
            dominant_color: Vector3::ONE,
            sh_color: Vector3::ONE,
            post_effects: PostEffects::default(),
            tone_correction: ToneCorrection::default(),
            grading: None,
            env: EnvLighting::default(),
        }
    }
}

impl MapLighting {
    /// A [mode](MapLighting::tone_map_mode): the filmic table of Dark Souls 3
    pub const YEBIS_FILMIC: i32 = 1002;
    /// A [mode](MapLighting::tone_map_mode): the curve of Bloodborne's shaders
    pub const BLOODBORNE: i32 = 1004;

    /// The hours of the game's seven times of day, which Elden Ring gives its lighting for. Its light volumes are baked for
    /// the same, in this order.
    pub const TIME_KEYS: [f32; 7] = [0.0, 4.0, 8.0, 12.0, 15.0, 21.0, 22.5];

    /// The localization keys of the names of [`MapLighting::TIME_KEYS`]
    pub const TIMEZONE_NAMES: [&str; 7] = [
        "MAP_Lighting_Timezone_Morning",
        "MAP_Lighting_Timezone_Noon_A",
        "MAP_Lighting_Timezone_Noon_B",
        "MAP_Lighting_Timezone_Evening",
        "MAP_Lighting_Timezone_Night",
        "MAP_Lighting_Timezone_Deep_Night_A",
        "MAP_Lighting_Timezone_Deep_Night_B",
    ];

    /// The [times of day](MapLighting::TIME_KEYS) before and after an hour, and how far it is from the first to the second
    pub fn timezones_at(hours: f32) -> (usize, usize, f32) {
        const DAY: f32 = 24.0;
        let wrap = |hours: f32| (hours % DAY + DAY) % DAY;
        let keys = Self::TIME_KEYS;
        let hours = wrap(hours);
        let from = keys.iter().rposition(|&key| key <= hours).unwrap_or(keys.len() - 1);
        let to = (from + 1) % keys.len();
        let span = wrap(keys[to] - keys[from]);
        (from, to, (wrap(hours - keys[from]) / span).clamp(0.0, 1.0))
    }
}
