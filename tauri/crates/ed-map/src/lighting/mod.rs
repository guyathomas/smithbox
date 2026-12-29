//! What lights the maps of the Map Editor in Game mode. Package `map-lighting` (`docs/packages/map-lighting.md`). This is only worked
//! out here. [`scene`](crate::scene) shows it.
//!
//! - [`draw_params`]: the light of a map of Demon's Souls, from its draw params.
//! - [`environment`]: the map whose light editors without maps borrow.
//! - [`gparams`]: the light of a map at a time of day, from its GPARAMs.
//! - [`lightmaps`]: the light on the map pieces of Dark Souls III and Bloodborne.
//! - [`probes`]: the light around a place in the same games.
//! - [`volumes`]: the light around a place in Elden Ring, Nightreign and Armored Core VI.

pub mod draw_params;
pub mod environment;
pub mod files;
pub mod gparams;
pub mod lightmaps;
pub mod probes;
#[cfg(test)]
pub(crate) mod tests;
pub mod volumes;

use std::collections::BTreeMap;
use std::sync::Arc;

use sb_contract::{Project, Result};
use sb_project::project_model::ProjectModel;
use sb_render::scene_pipeline::{LightingProfile, MapLighting};
use sb_scripts::gparam::Gparam;
use sb_settings::ViewportSettings;

use crate::lighting::files::{area, has_file, weather_overlays, AreaFiles};
use gparams::{resolve, wetness, Chain, MODEL_SET, SCENE_SET};

/// The light of a map at the time of day and in the weather of the settings
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MapLight {
    /// The GPARAM that is asked first, after the weather. For Demon's Souls the rows.
    pub file: String,
    /// The GPARAMs of the weather
    pub overlays: Vec<String>,
    /// With that of characters
    pub lighting: MapLighting,
    /// Where each field of the scene is from, see [`Resolved::sources`](gparams::Resolved::sources)
    pub sources: BTreeMap<&'static str, String>,
    /// Whose tables of colours the numbers in the GPARAM mean, such as `m10_00`
    pub lut_area: String,
}

impl MapLight {
    /// `file` gives a GPARAM by its name. `None` if the game has none, or for a name that isn't that of a map.
    pub fn of(
        project: &Project,
        map: &str,
        settings: &ViewportSettings,
        file: impl Fn(&str) -> Option<Arc<Gparam>>,
    ) -> Result<Option<Self>> {
        let model = project.parts.get::<ProjectModel>()?;
        let profile = LightingProfile::of(model.descriptor.project_type);
        let Some(area) = area(project, map).filter(|_| profile.is_supported) else { return Ok(None) };
        let Some(files) = AreaFiles::of(project, map)? else { return Ok(None) };
        let (chosen, overlays) = (files.chosen(settings), weather_overlays(model, settings));
        let mut chain = Chain::new();
        let shared = profile.shared_files.iter().map(|name| (*name).to_owned());
        for name in overlays.iter().cloned().chain([chosen.clone()]).chain(shared) {
            if chain.iter().any(|(there, _)| there.eq_ignore_ascii_case(&name)) {
                continue;
            }
            chain.extend(file(&name).map(|gparam| (name, gparam)));
        }
        let (game, hours) = (model.descriptor.project_type, settings.Viewport_Map_Lighting_Hours);
        let wetness = wetness(project, settings.Viewport_Map_Lighting_Weather);
        let [mut scene, mut models] = [SCENE_SET, MODEL_SET].map(|set| resolve(game, &chain, set, hours));
        scene.lighting.post_effects.wet.wetness = wetness;
        models.lighting.post_effects.wet.wetness = wetness;
        scene.lighting.models = Some(Box::new(models.lighting));
        let own_area = chosen.get(..6).filter(|start| start.starts_with(['m', 'M']));
        Ok(Some(Self {
            lut_area: own_area.map_or(area, str::to_owned),
            file: chosen,
            overlays,
            lighting: scene.lighting,
            sources: scene.sources,
        }))
    }
}

/// Which of the maps of a view lights it: the first by name with a GPARAM of its own. A file that the settings choose can light
/// maps without one too.
pub fn lighting_map<'a>(
    project: &Project,
    maps: impl IntoIterator<Item = &'a str>,
    settings: &ViewportSettings,
) -> Result<Option<&'a str>> {
    let model = project.parts.get::<ProjectModel>()?;
    let mut maps: Vec<&str> = maps.into_iter().collect();
    maps.sort_by_key(|map| map.to_ascii_lowercase());
    for map in &maps {
        if AreaFiles::of(project, map)?.is_some_and(|files| has_file(model, &files.default_file())) {
            return Ok(Some(map));
        }
    }
    let chosen = &settings.Viewport_Map_Lighting_File;
    Ok(maps.first().copied().filter(|_| !chosen.is_empty() && has_file(model, chosen)))
}
