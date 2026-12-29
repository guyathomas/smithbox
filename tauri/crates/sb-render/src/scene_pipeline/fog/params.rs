//! GPARAM settings for both kinds of full-screen fog. The same rows describing the volume are
//! published in the view for the translucent materials that can follow it.
use sb_io::{Vector3, Vector4};
use wgpu::Extent3d;

use super::super::{Frame, LightingProfile};

fn light(color: Vector4, exposure: f32, attenuation: f32) -> Vector4 {
    (color.xyz() * (color.w * exposure)).max(Vector3::ZERO).extend(attenuation)
}

fn row(v: Vector4) -> [f32; 4] {
    [v.x, v.y, v.z, v.w]
}

pub fn distance(frame: &Frame) -> Option<[[f32; 4]; 2]> {
    let settings = frame.input.settings;
    let lighting = frame.lighting?;
    let fog = lighting.post_effects.distance_fog;
    if !settings.Viewport_Post_Distance_Fog || !fog.is_enabled || fog.max_density <= 0.0 {
        return None;
    }
    let exposure = lighting.exposure * settings.Viewport_Map_Lighting_Exposure_Scale;
    let end = if fog.is_exponential { fog.density } else { fog.end.max(fog.begin + 0.01) };
    Some([
        [fog.begin, end, fog.max_density.clamp(0.0, 1.0), u8::from(fog.is_exponential) as f32],
        row(light(fog.color, exposure, 0.0)),
    ])
}

pub struct Volume {
    pub size: Extent3d,
    values: [Vector4; 14],
}

impl Volume {
    pub fn of(frame: &Frame) -> Option<Self> {
        let settings = frame.input.settings;
        let lighting = frame.lighting?;
        let fog = lighting.post_effects.volumetric_fog;
        if !settings.Viewport_Post_Volumetric_Fog || !fog.is_enabled {
            return None;
        }
        let projection = frame.params.projection;
        let inverse = (frame.params.view * projection).invert()?.rows();
        let aspect = if projection.m11.abs() > 1e-6 { (projection.m22 / projection.m11).abs() } else { 1.0 };
        let width = fog.volume_width.clamp(8, 256) as u32;
        let height = ((width as f32 / aspect.max(1e-3)).round_ties_even() as u32).clamp(4, 256);
        let depth = fog.volume_depth.clamp(4, 128) as u32;
        let samples = fog.sample_count.clamp(1, 16);
        let near = fog.near_depth.max(0.01);
        let far = fog.far_depth.max(near * 1.01);
        let end = far.max(fog.fog_end_depth);
        let absorption = fog.absorption_scale;
        let density = LightingProfile::of(frame.input.game).fog_density_scale
            * settings.Viewport_Post_Fog_Density_Scale.max(0.0)
            / fog.game_scale.max(1e-3);
        let exposure = lighting.exposure * settings.Viewport_Map_Lighting_Exposure_Scale;
        let flag = |enabled| u8::from(enabled) as f32;
        let values = [
            inverse[0],
            inverse[1],
            inverse[2],
            inverse[3],
            Vector4::new(width as f32, height as f32, depth as f32, samples as f32),
            Vector4::new(near, far, (far / near).ln(), end),
            Vector4::new(
                fog.fixed_density.max(0.0) * density,
                fog.height_fog_density_scale.max(0.0) * density,
                fog.height_fog_distribution,
                fog.height_fog_offset,
            ),
            Vector4::new(((absorption.x + absorption.y + absorption.z) / 3.0).max(0.0), 0.0, 0.0, 0.0),
            light(fog.sky_color, exposure, fog.sky_height_atten),
            light(fog.direct_color, exposure, fog.dir_height_atten),
            light(fog.opposite_color, exposure, fog.scattering_g.clamp(-0.95, 0.95)),
            Vector4::new(
                fog.sky_start_distance,
                fog.dir_start_distance,
                fog.local_light_scale,
                fog.local_light_dist_scale,
            ),
            frame.sun.direction.extend(flag(settings.Viewport_Post_Fog_Shadows)),
            Vector4::new(flag(settings.Viewport_Post_Fog_Local_Lights), flag(fog.enable_analytical_fog), 0.0, 0.0),
        ];
        Some(Self { size: Extent3d { width, height, depth_or_array_layers: depth }, values })
    }

    pub fn rows(&self) -> [[f32; 4]; 14] {
        self.values.map(row)
    }

    pub fn publish(&self, frame: &mut Frame) {
        let params = &mut frame.params;
        let [_, _, _, _, size, range, density, extinction, sky, direct, opposite, _, sun, flags] = self.values;
        params.fog_volume_texture = 1;
        params.fog_near = range.x;
        params.fog_log_ratio = range.z;
        params.fog_slices = size.z;
        params.fog_range = Vector4::new(
            range.y,
            if flags.y > 0.5 { range.w } else { 0.0 },
            frame.size[0] as f32,
            frame.size[1] as f32,
        );
        params.fog_density = density;
        params.fog_extinction = extinction;
        params.fog_sky = sky;
        params.fog_direct = direct;
        params.fog_opposite = opposite;
        params.fog_sun = sun;
    }
}
