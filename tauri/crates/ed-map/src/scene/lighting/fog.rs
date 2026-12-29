//! FVB rows are sparse. Search the requested ID across all matching files before
//! falling back to row zero in the first one. Ordinary lighting uses different precedence.
use sb_render::debug_primitives::FogVolumeSettings;
use sb_scripts::gparam::Param;

use super::reader::{exact, has_row, Convert, Entry};

const GROUP: &str = "FogVolume ParamEditor";

struct Rows<'a> {
    groups: Vec<&'a Param>,
    id: i32,
    hours: f32,
}

impl Rows<'_> {
    fn get<T: Convert>(&self, key: &str, default: T) -> T {
        let key = format!("FogVolume {key}");
        let angle = key == "FogVolume Light DirectionalLightAngle";
        self.groups
            .iter()
            .find_map(|group| exact(group, &key, self.id, self.hours, angle))
            .or_else(|| exact(self.groups.first()?, &key, 0, self.hours, angle))
            .unwrap_or(default)
    }
}

pub(super) fn read(entries: &[Entry], id: i32, hours: f32) -> FogVolumeSettings {
    let mut value = FogVolumeSettings::default();
    let mut groups = Vec::new();
    for entry in entries {
        if let Some(group) = entry.file.params.iter().find(|p| p.key == GROUP && has_row(p, id)) {
            if groups.is_empty() {
                value.source = Some(entry.name.clone());
            }
            groups.push(group);
        }
    }
    if groups.is_empty() {
        return value;
    }
    let rows = Rows { groups, id, hours };
    macro_rules! read {
        ($($field:ident$(.$component:ident)?:$key:literal),* $(,)?) => {
            $(value.$field$(.$component)?=rows.get($key,value.$field$(.$component)?);)*
        };
    }
    read! {
        near_fade_min_distance: "DrawArea NearFadeMinDistance",
        near_fade_max_distance: "DrawArea NearFadeMaxDistance",
        far_fade_min_distance: "DrawArea FarFadeMinDistance",
        far_fade_max_distance: "DrawArea FarFadeMaxDistance",
        edge_fade_distance: "DrawArea EdgeFadeDistance",
        edge_fade_exponent: "DrawArea EdgeFadeExponent",
        height_fall_off: "DrawArea HeightFallOff",
        fade_distance_for_height_map: "DrawArea FadeDistanceForHeightMap",
        max_injecting_depth: "DrawArea MaxInjectingDepth",
        max_sample_count: "RayMarching MaxSampleCount",
        stepping_distance: "RayMarching SteppingDistance",
        suspended_transmittance: "RayMarching SuspendedTransmittance",
        light_processing_interval: "RayMarching LightProcessingInterval",
        light_processing_interval_threshold: "RayMarching LightProcessingIntervalThreshold",
        shadowing_intensity: "Light ShadowingIntensity",
        directional_light_angle: "Light DirectionalLightAngle",
        directional_light_color: "Light DirectionalLightColor",
        directional_light_opposite_color: "Light DirectionalLightOppositeColor",
        ambient_color: "Light AmbientColor",
        light_overwrite: "Light Overwrite",
        attenuation_intensity: "Light AttenuationIntensity",
        attenuation_offset: "Light AttenuationOffset",
        octave_num_perlin_noise: "Light OctaveNumPerlinNoise",
        color_map_texture_intensity: "Light ColorMapTextureIntensity",
        color_map_texture_uv_tiling.x: "Light ColorMapTextureUVTiling-x",
        color_map_texture_uv_tiling.y: "Light ColorMapTextureUVTiling-y",
        density_intensity: "Density Intensity",
        perlin_noise_frequency: "PerlinNoise Frequency",
        perlin_noise_lacunarity: "PerlinNoise Lacunarity",
        perlin_noise_gain: "PerlinNoise Gain",
        perlin_noise_offset: "PerlinNoise Offset",
        scroll_speed.x: "Scroll Speed-x",
        scroll_speed.y: "Scroll Speed-y",
        scroll_speed.z: "Scroll Speed-z",
        scroll_detail_scale: "Scroll DetailScale",
    }
    value
}
