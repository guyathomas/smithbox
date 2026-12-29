//! A single FVB entry. A centred unit box is intersected with the ray to the eye in the
//! fragment shader. Size, orientation and position all come from the proxy's world matrix.
use sb_io::{Matrix4x4, Vector2, Vector3, Vector4};

use crate::resources::Handle;
use crate::scene_pipeline::record;
use crate::textures::{TextureKind, TextureResource};

/// One row of "FogVolume ParamEditor". The defaults are row 0 of Elden Ring's mapbase,
/// used by Smithbox when no GPARAM supplies the row.
#[derive(Debug, Clone, PartialEq)]
pub struct FogVolumeSettings {
    pub near_fade_min_distance: f32,
    pub near_fade_max_distance: f32,
    pub far_fade_min_distance: f32,
    pub far_fade_max_distance: f32,
    pub edge_fade_distance: f32,
    pub edge_fade_exponent: f32,
    pub height_fall_off: f32,
    pub fade_distance_for_height_map: f32,
    pub max_injecting_depth: f32,
    pub max_sample_count: u32,
    pub stepping_distance: f32,
    pub suspended_transmittance: f32,
    pub light_processing_interval: u32,
    pub light_processing_interval_threshold: f32,
    pub shadowing_intensity: f32,
    pub directional_light_angle: Vector2,
    pub directional_light_color: Vector4,
    pub directional_light_opposite_color: Vector4,
    pub ambient_color: Vector4,
    pub light_overwrite: bool,
    pub attenuation_intensity: f32,
    pub attenuation_offset: f32,
    pub octave_num_perlin_noise: u32,
    pub color_map_texture_intensity: f32,
    pub color_map_texture_uv_tiling: Vector2,
    pub density_intensity: f32,
    pub perlin_noise_frequency: f32,
    pub perlin_noise_lacunarity: f32,
    pub perlin_noise_gain: f32,
    pub perlin_noise_offset: f32,
    pub scroll_speed: Vector3,
    pub scroll_detail_scale: f32,
    /// First GPARAM with this row, or none if the defaults are in use.
    pub source: Option<String>,
}

impl Default for FogVolumeSettings {
    #[allow(clippy::approx_constant)] // Exact GPARAM values
    fn default() -> Self {
        Self {
            near_fade_min_distance: 0.0,
            near_fade_max_distance: 0.0,
            far_fade_min_distance: 0.0,
            far_fade_max_distance: 0.0,
            edge_fade_distance: 0.25,
            edge_fade_exponent: 2.5,
            height_fall_off: 0.0,
            fade_distance_for_height_map: 0.0,
            max_injecting_depth: 0.0,
            max_sample_count: 16,
            stepping_distance: 0.1,
            suspended_transmittance: 0.001,
            light_processing_interval: 4,
            light_processing_interval_threshold: 0.5,
            shadowing_intensity: 1.0,
            directional_light_angle: Vector2::new(-0.785398, 1.570796),
            directional_light_color: Vector4::ONE,
            directional_light_opposite_color: Vector4::ONE,
            ambient_color: Vector4::UNIT_W,
            light_overwrite: false,
            attenuation_intensity: 0.25,
            attenuation_offset: 0.125,
            octave_num_perlin_noise: 3,
            color_map_texture_intensity: 1.0,
            color_map_texture_uv_tiling: Vector2::ONE,
            density_intensity: 0.01,
            perlin_noise_frequency: 0.1,
            perlin_noise_lacunarity: 4.0,
            perlin_noise_gain: 0.5,
            perlin_noise_offset: 0.0,
            scroll_speed: Vector3::ZERO,
            scroll_detail_scale: 1.0,
            source: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct FogVolume {
    pub settings: FogVolumeSettings,
    pub height_map: Option<Handle<TextureResource>>,
    pub color_map: Option<Handle<TextureResource>>,
}

record! {
    pub struct FogVolumeMaterial {
        pub inverse_world: Matrix4x4,
        pub size_density: Vector4,
        pub fade: Vector4,
        pub shape: Vector4,
        pub noise: Vector4,
        pub scroll: Vector4,
        pub directional_color: Vector4,
        pub opposite_color: Vector4,
        pub ambient_color: Vector4,
        pub light: Vector4,
        pub color_map: Vector4,
        pub textures: [u32;4],
        pub misc: Vector4,
    }
}

impl FogVolume {
    pub fn material(&self, world: Matrix4x4) -> FogVolumeMaterial {
        let s = &self.settings;
        let angle = s.directional_light_angle;
        let uv = s.color_map_texture_uv_tiling;
        let texture = |handle: &Option<Handle<TextureResource>>| {
            handle
                .as_ref()
                .and_then(Handle::get)
                .filter(|t| t.slot.kind() == TextureKind::D2)
                .map_or(0, |t| u32::from(t.slot.index()))
        };
        FogVolumeMaterial {
            inverse_world: world.invert().unwrap_or(Matrix4x4::IDENTITY),
            size_density: world.decompose().scale.extend(s.density_intensity),
            fade: Vector4::new(
                s.near_fade_min_distance,
                s.near_fade_max_distance,
                s.far_fade_min_distance,
                s.far_fade_max_distance,
            ),
            shape: Vector4::new(
                s.edge_fade_distance,
                s.edge_fade_exponent,
                s.height_fall_off,
                s.fade_distance_for_height_map,
            ),
            noise: Vector4::new(
                s.perlin_noise_frequency,
                s.perlin_noise_lacunarity,
                s.perlin_noise_gain,
                s.perlin_noise_offset,
            ),
            scroll: s.scroll_speed.extend(s.scroll_detail_scale),
            directional_color: s.directional_light_color,
            opposite_color: s.directional_light_opposite_color,
            ambient_color: s.ambient_color,
            light: Vector4::new(angle.x, angle.y, u8::from(s.light_overwrite) as f32, s.color_map_texture_intensity),
            color_map: Vector4::new(uv.x, uv.y, s.attenuation_intensity, s.attenuation_offset),
            textures: [
                texture(&self.height_map),
                texture(&self.color_map),
                s.octave_num_perlin_noise,
                s.max_sample_count,
            ],
            misc: Vector4::new(s.max_injecting_depth, s.stepping_distance, s.suspended_transmittance, 0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu_core::{self, check_shader, layouts_of, ShaderKey};
    use crate::scene_pipeline::Record;
    use crate::{scene_core, scene_pipeline, textures};

    #[test]
    fn volume_rows_and_the_shader_have_the_same_layout() {
        let files = [gpu_core::SHADERS, scene_core::SHADERS, scene_pipeline::SHADERS, textures::SHADERS];
        let shader = ShaderKey::new("FogVolume");
        check_shader(&files, &shader).unwrap();
        let layouts = layouts_of(&files, &shader).unwrap();
        let (members, _) = &layouts["FogMaterial"];
        assert_eq!(FogVolumeMaterial::SIZE, 256);
        assert_eq!(
            FogVolumeMaterial::fields().iter().map(|v| v.1).collect::<Vec<_>>(),
            members.iter().map(|v| v.1).collect::<Vec<_>>()
        );
        let scale = Vector3::new(10.0, 4.0, 2.0);
        let offset = Vector3::new(2.0, 9.0, 13.0);
        let world = Matrix4x4::from_scale(scale) * Matrix4x4::from_translation(offset);
        let m = FogVolume::default().material(world);
        assert_eq!(m.inverse_world, world.invert().unwrap());
        assert_eq!(m.size_density, scale.extend(0.01));
        assert_eq!(m.textures, [0, 0, 3, 16]);
    }
}
