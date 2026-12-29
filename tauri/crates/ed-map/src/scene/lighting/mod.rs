//! Map lighting banks. Lookup is independent of the viewport and can be used by the
//! GPARAM editor to preview a document before it has been saved.
mod effects;
mod files;
mod fog;
mod parameters;
mod reader;
mod resolve;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use sb_contract::ProjectType;
use sb_render::scene_pipeline::MapLighting;
use sb_settings::ViewportSettings;

pub use files::Bank;
pub(crate) use files::{load, overlays};
pub use parameters::Parameters;
use reader::{Entry, Reader};

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub enabled: bool,
    pub file: String,
    pub hours: f32,
    pub weather: i32,
    pub outdoor: bool,
}

impl From<&ViewportSettings> for Options {
    fn from(s: &ViewportSettings) -> Self {
        Self {
            enabled: s.Viewport_Map_Lighting,
            file: s.Viewport_Map_Lighting_File.clone(),
            hours: s.Viewport_Map_Lighting_Hours,
            weather: s.Viewport_Map_Lighting_Weather,
            outdoor: s.Viewport_Map_Lighting_Weather_Outdoor,
        }
    }
}

/// Configuration at one time of day, and which file and row supplied each scene field.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    pub light: MapLighting,
    pub file: String,
    pub sources: BTreeMap<String, String>,
    pub model_sources: BTreeMap<String, String>,
    pub files: Vec<String>,
}

impl Resolved {
    fn read(game: ProjectType, entries: &[Entry], hours: f32, wetness: f32) -> Self {
        let mut scene = Reader::new(entries, hours);
        let mut models = Reader::new(entries, hours);
        let mut light = resolve::read(&mut scene, game, 0, wetness);
        light.models = Some(Box::new(resolve::read(&mut models, game, 100, wetness)));
        Self {
            light,
            file: String::new(),
            sources: scene.sources,
            model_sources: models.sources,
            files: entries.iter().map(|entry| entry.name.clone()).collect(),
        }
    }

    /// The fields consumed by this game's shader settings, even if missing in this particular area.
    pub fn rendered_fields(game: ProjectType) -> BTreeSet<(String, String)> {
        let mut reader = Reader::new(&[], 0.0);
        resolve::read(&mut reader, game, 0, 0.0);
        reader.fields
    }
}
