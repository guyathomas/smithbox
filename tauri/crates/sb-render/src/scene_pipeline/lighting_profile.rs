use sb_contract::ProjectType;

use super::PostEffects;

/// How a game's files give the exposure
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExposureModel {
    /// `GS Presents - ToneMap-Exposure` is a factor
    GsLinear,
    /// It is in stops, so that 2^x is the factor
    GsStops,
    /// `Yebis-ToneMapExposure` is a factor, and the bounds of the auto exposure are too
    Yebis,
}

/// What differs between the games in how their maps are lit: the files, the exposure, and which effects there are
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightingProfile {
    /// Its maps are lit by their GPARAMs
    pub is_supported: bool,
    /// It has no GPARAM, but draw params (Demon's Souls)
    pub has_draw_param_lighting: bool,
    /// Where a field is looked for if the map's own GPARAM doesn't have it
    pub shared_files: &'static [&'static str],
    pub exposure: ExposureModel,
    pub has_ssr: bool,
    pub has_volumetric_fog: bool,
    /// Its light shafts have the fields that are read here. Those of Dark Souls 3 and Bloodborne are older.
    pub has_gs_light_shaft: bool,
    /// Temporal anti-aliasing
    pub has_taa: bool,
    /// Its GPARAMs have a value for each of [`MapLighting::TIME_KEYS`](super::MapLighting::TIME_KEYS)
    pub has_timezones: bool,
    /// Light probes light its models in place of the hemisphere
    pub has_light_probes: bool,
    /// Its map pieces have lightmaps
    pub has_dol_lightmaps: bool,
    /// The Map Editor shows its maps with their own lights alone, over the light of Editor mode, because the rest doesn't
    /// look as in the game yet
    pub map_lights_only: bool,
    /// Factors for what the game's code sets, and which isn't known. Those of Sekiro were matched by eye.
    pub lightmap_scale: f32,
    pub fog_density_scale: f32,
    pub bloom_scale: f32,
    /// Where the tables of colours of an area are
    pub luts: LutFiles,
    /// A map only uses the tables of its own area
    pub lut_own_area_only: bool,
    /// `Yebis-ToneType` 2 is the curve of Bloodborne's shaders, not the filmic table
    pub bloodborne_tone_map: bool,
}

/// Where a game has the tables that grade the colours of a map
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LutFiles {
    /// There are none that can be read
    None,
    InCommon,
    InArea,
}

impl LutFiles {
    pub fn path(self, area: u32) -> Option<String> {
        match self {
            Self::None => None,
            Self::InCommon => Some(format!("/map/m{area:02}/common/m{area:02}_cgrading.tpf.dcx")),
            Self::InArea => Some(format!("/map/m{area:02}/m{area:02}_cgrading.tpf.dcx")),
        }
    }
}

impl LightingProfile {
    /// `Undefined` is for no project
    pub fn of(game: ProjectType) -> Self {
        use ProjectType::*;
        let unknown = Self {
            is_supported: false,
            has_draw_param_lighting: false,
            shared_files: &["mapbase", "default"],
            exposure: ExposureModel::GsLinear,
            has_ssr: true,
            has_volumetric_fog: true,
            has_gs_light_shaft: true,
            has_taa: true,
            has_timezones: false,
            has_light_probes: false,
            has_dol_lightmaps: false,
            map_lights_only: false,
            lightmap_scale: 1.0,
            fog_density_scale: 1.0,
            bloom_scale: 1.0,
            luts: LutFiles::None,
            lut_own_area_only: false,
            bloodborne_tone_map: false,
        };
        let older =
            Self { has_ssr: false, has_volumetric_fog: false, has_gs_light_shaft: false, has_taa: false, ..unknown };
        let yebis = Self {
            is_supported: true,
            exposure: ExposureModel::Yebis,
            has_light_probes: true,
            has_dol_lightmaps: true,
            luts: LutFiles::InArea,
            ..older
        };
        match game {
            AC6 | ER | NR => Self { is_supported: true, has_timezones: true, luts: LutFiles::InCommon, ..unknown },
            SDT => Self {
                is_supported: true,
                exposure: ExposureModel::GsStops,
                luts: LutFiles::InArea,
                fog_density_scale: 0.1,
                bloom_scale: 0.5,
                ..unknown
            },
            DS3 => Self { map_lights_only: true, ..yebis },
            BB => Self { shared_files: &["default"], lut_own_area_only: true, bloodborne_tone_map: true, ..yebis },
            DES => Self { has_draw_param_lighting: true, ..older },
            DS1 | DS1R | DS2 | DS2S => older,
            _ => unknown,
        }
    }

    /// The field the exposure is read from
    pub fn exposure_field(&self) -> &'static str {
        match self.exposure {
            ExposureModel::Yebis => "Yebis-ToneMapExposure",
            _ => "GS Presents - ToneMap-Exposure",
        }
    }

    /// The field that switches the auto exposure on
    pub fn auto_exposure_field(&self) -> &'static str {
        match self.exposure {
            ExposureModel::Yebis => "Yebis-AutoExposure",
            _ => "GS Presents - ToneMap-Enable AutoExposure",
        }
    }

    /// The effects without a GPARAM, and what the fields of one replace. Those the game doesn't have are off.
    pub fn default_effects(&self) -> PostEffects {
        let mut effects = PostEffects::default();
        effects.ssr.is_enabled = self.has_ssr;
        effects.volumetric_fog.is_enabled = self.has_volumetric_fog;
        effects.light_shaft.is_enabled = self.has_gs_light_shaft;
        if !self.has_taa {
            effects.anti_alias.kind = 4;
        }
        effects
    }
}
