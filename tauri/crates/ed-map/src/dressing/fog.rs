//! What the fog in a box is like: a row of "FogVolume ParamEditor" in a GPARAM. C#: the settings half of `FogVolumeBank`.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
use std::sync::Arc;

use sb_contract::{Project, ProjectType, Result};
use sb_fields::Value;
use sb_io::{Vector2, Vector3};
use sb_project::project_model::ProjectModel;
use sb_render::fog::FogBoxSettings;
use sb_scripts::gparam::{Gparam, Param};
use sb_settings::ViewportSettings;

use super::gparams::{self, value_at, weather_overlays, AreaFiles, FromReading, StoredGparams};
use crate::entities::Places;

const GROUP: &str = "FogVolume ParamEditor";

/// What a box of fog says itself
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FogOfBox {
    /// Its row in the GPARAMs
    pub id: i32,
    /// Textures. They are asset textures, such as `AET822_009_1m` in `aet822_009`.
    pub height_map: Option<String>,
    pub color_map: Option<String>,
}

/// `None` for what isn't a box of fog
pub fn fog_of(places: &Places, id: u32) -> Option<FogOfBox> {
    let name = |field: &str| match places.property(id, field)? {
        Value::String(name) if !name.is_empty() => Some(name),
        _ => None,
    };
    Some(FogOfBox {
        id: places.property(id, "FogID")?.as_integer()?.try_into().ok()?,
        height_map: name("HeightMapName"),
        color_map: name("ColorMapName"),
    })
}

/// The binder of the textures of a fog volume: `aet822_009` for `AET822_009_1m`
pub fn texture_binder(texture: &str) -> Option<String> {
    texture.get(..10).map(str::to_ascii_lowercase)
}

/// The GPARAMs that a map takes its fog from, in the order in which they are asked
pub struct MapFog {
    files: Vec<Arc<Gparam>>,
    hours: f32,
}

impl MapFog {
    /// The overlays of the weather first, then the file that lights the map, its own, and those that all maps share. The other
    /// files of its area come last.
    pub fn of(
        project: &Project,
        stored: &StoredGparams,
        map: &str,
        settings: &ViewportSettings,
    ) -> Result<Option<Self>> {
        let model = project.parts.get::<ProjectModel>()?;
        if !matches!(model.descriptor.project_type, ProjectType::ER | ProjectType::NR | ProjectType::AC6) {
            return Ok(None);
        }
        let Some(area) = AreaFiles::of(project, map)? else { return Ok(None) };
        let mut names = Vec::new();
        if settings.Viewport_Map_Lighting {
            names.extend(weather_overlays(model, settings));
            names.push(area.chosen(settings));
        }
        names.extend([area.default_file(), "mapbase".to_owned(), "default".to_owned()]);
        names.extend(area.all());
        let mut seen = std::collections::HashSet::new();
        names.retain(|name| seen.insert(name.to_ascii_lowercase()));
        let files = names.iter().filter_map(|name| stored.get(model, name));
        let files = files.filter(|gparam| gparams::group(gparam, GROUP).is_some()).collect();
        Ok(Some(Self { files, hours: settings.Viewport_Map_Lighting_Hours }))
    }

    /// The usual fog for an ID that no file has
    pub fn settings(&self, id: i32) -> FogBoxSettings {
        let has = |group: &&Param| group.fields.iter().any(|field| field.values.ids().contains(&id));
        let groups: Vec<&Param> =
            self.files.iter().filter_map(|gparam| gparams::group(gparam, GROUP)).filter(has).collect();
        read(&groups, id, self.hours)
    }
}

/// Each field is that of the first file that has it for the ID. A row that has it nowhere is like row 0 there, as the tools of
/// the game fill new rows with that.
fn read(groups: &[&Param], id: i32, hours: f32) -> FogBoxSettings {
    let usual = FogBoxSettings::default();
    let Some(first) = groups.first() else { return usual };
    let of = |group: &Param, id, name: &str, is_angle| {
        value_at(gparams::field(group, &format!("FogVolume {name}"))?, id, hours, is_angle)
    };
    struct Reader<F>(F);
    impl<F: Fn(&str, bool) -> Vec<gparams::Reading>> Reader<F> {
        fn get<T: FromReading>(&self, name: &str, usual: T) -> T {
            self.0(name, false).into_iter().find_map(T::take).unwrap_or(usual)
        }
    }
    let all = |name: &str, is_angle| {
        let of_id = groups.iter().filter_map(|group| of(group, id, name, is_angle));
        of_id.chain(of(first, 0, name, is_angle)).collect()
    };
    let reader = Reader(all);
    let has_angle = reader.get("Light Overwrite", false);
    let angle = || all("Light DirectionalLightAngle", true).into_iter().find_map(Vector2::take);
    let number = |name: &str, usual: f32| reader.get(name, usual);
    FogBoxSettings {
        near_fade: [
            number("DrawArea NearFadeMinDistance", usual.near_fade[0]),
            number("DrawArea NearFadeMaxDistance", usual.near_fade[1]),
        ],
        far_fade: [
            number("DrawArea FarFadeMinDistance", usual.far_fade[0]),
            number("DrawArea FarFadeMaxDistance", usual.far_fade[1]),
        ],
        edge_fade_distance: number("DrawArea EdgeFadeDistance", usual.edge_fade_distance),
        edge_fade_exponent: number("DrawArea EdgeFadeExponent", usual.edge_fade_exponent),
        height_fall_off: number("DrawArea HeightFallOff", usual.height_fall_off),
        height_map_fade_distance: number("DrawArea FadeDistanceForHeightMap", usual.height_map_fade_distance),
        max_injecting_depth: number("DrawArea MaxInjectingDepth", usual.max_injecting_depth),
        max_sample_count: reader.get("RayMarching MaxSampleCount", usual.max_sample_count),
        stepping_distance: number("RayMarching SteppingDistance", usual.stepping_distance),
        suspended_transmittance: number("RayMarching SuspendedTransmittance", usual.suspended_transmittance),
        // That of the defaults of the C#
        light_angle: has_angle.then(|| angle().unwrap_or(Vector2::new(-FRAC_PI_4, FRAC_PI_2))),
        light_color: reader.get("Light DirectionalLightColor", usual.light_color),
        opposite_color: reader.get("Light DirectionalLightOppositeColor", usual.opposite_color),
        ambient_color: reader.get("Light AmbientColor", usual.ambient_color),
        color_map_intensity: number("Light ColorMapTextureIntensity", usual.color_map_intensity),
        color_map_tiling: Vector2::new(
            number("Light ColorMapTextureUVTiling-x", usual.color_map_tiling.x),
            number("Light ColorMapTextureUVTiling-y", usual.color_map_tiling.y),
        ),
        density: number("Density Intensity", usual.density),
        noise_octaves: reader.get("Light OctaveNumPerlinNoise", usual.noise_octaves),
        noise_frequency: number("PerlinNoise Frequency", usual.noise_frequency),
        noise_lacunarity: number("PerlinNoise Lacunarity", usual.noise_lacunarity),
        noise_gain: number("PerlinNoise Gain", usual.noise_gain),
        noise_offset: number("PerlinNoise Offset", usual.noise_offset),
        scroll_speed: Vector3::new(
            number("Scroll Speed-x", usual.scroll_speed.x),
            number("Scroll Speed-y", usual.scroll_speed.y),
            number("Scroll Speed-z", usual.scroll_speed.z),
        ),
        scroll_detail_scale: number("Scroll DetailScale", usual.scroll_detail_scale),
    }
}
