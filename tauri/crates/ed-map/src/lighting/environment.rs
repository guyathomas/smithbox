//! The map whose light the editors without maps borrow, and which of its volumes is around their models. C#: the choices of
//! `ViewportEnvironment`.

use std::collections::BTreeMap;

use sb_contract::{Project, ProjectType, Result};
use sb_io::{Matrix4x4, Vector3};
use sb_project::project_model::{FileKind, ProjectModel};
use sb_render::scene_pipeline::LightingProfile;
use sb_settings::ViewportSettings;

use super::volumes::{has_volumes, BakedVolumes, Bakes, VolumeBox, QUALITY};
use crate::dressing::gparams::{has_file, AreaFiles};

/// Whether the light of a map can be borrowed in this game. More games have light in their maps, but no volumes.
pub fn can_borrow(game: ProjectType) -> bool {
    has_volumes(game) && LightingProfile::of(game).is_supported
}

/// Stormveil Castle in Elden Ring
pub fn default_map(game: ProjectType) -> Option<&'static str> {
    can_borrow(game).then_some("m10_00_00_00")
}

/// By name
pub fn maps_with_volumes(project: &ProjectModel) -> Vec<String> {
    let files = project.locator.list(FileKind::IrradianceVolumes).iter();
    let maps = files.filter_map(|file| {
        let end = file.name.len().checked_sub(QUALITY.len() + 1)?;
        let is_right = file.name.get(end..)?.eq_ignore_ascii_case(&format!("_{QUALITY}"));
        is_right.then(|| (file.name[..end].to_ascii_lowercase(), file.name[..end].to_owned()))
    });
    maps.collect::<BTreeMap<_, _>>().into_values().collect()
}

/// The one that the settings choose if it has light, else the default one, else the first with volumes
pub fn borrowed_map(project: &Project, settings: &ViewportSettings) -> Result<Option<String>> {
    let model = project.parts.get::<ProjectModel>()?;
    let game = model.descriptor.project_type;
    if !can_borrow(game) {
        return Ok(None);
    }
    let maps = maps_with_volumes(model);
    for map in [settings.Viewport_Environment_Map.as_str(), default_map(game).unwrap_or_default()] {
        let has_volumes = maps.iter().any(|known| known.eq_ignore_ascii_case(map));
        let has_gparam = || -> Result<bool> {
            let files = AreaFiles::of(project, map)?;
            Ok(files.is_some_and(|files| has_file(model, &files.default_file())))
        };
        if !map.is_empty() && (has_volumes || has_gparam()?) {
            return Ok(Some(map.to_owned()));
        }
    }
    Ok(maps.into_iter().next())
}

/// The settings that light a borrowed map: it has a choice of its own for the file
pub fn borrowed_settings(settings: &ViewportSettings) -> ViewportSettings {
    ViewportSettings {
        Viewport_Map_Lighting_File: settings.Viewport_Environment_Lighting_File.clone(),
        ..settings.clone()
    }
}

/// A volume with what is baked for it
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolumeSummary {
    pub id: i32,
    pub bakes: usize,
    /// The mean of the light of its bakes
    pub light: f32,
}

pub fn summaries(volumes: &BakedVolumes) -> Vec<VolumeSummary> {
    let mut by_id = BTreeMap::<i32, Vec<f32>>::new();
    for ((id, _), info) in &volumes.infos {
        by_id.entry(*id).or_default().push(info.sh_luminance.w);
    }
    let summary = |(id, lights): (i32, Vec<f32>)| {
        let sum: f64 = lights.iter().map(|light| f64::from(*light)).sum();
        VolumeSummary { id, bakes: lights.len(), light: (sum / lights.len() as f64) as f32 }
    };
    by_id.into_iter().map(summary).collect()
}

/// Neither the darkest nor the brightest, of those with the most bakes
pub fn median_volume(volumes: &[VolumeSummary]) -> Option<i32> {
    let lit = || volumes.iter().filter(|volume| volume.light > 0.0);
    let Some(most) = lit().map(|volume| volume.bakes).max() else { return Some(volumes.first()?.id) };
    let mut lit: Vec<_> = lit().filter(|volume| volume.bakes == most).collect();
    lit.sort_by(|a, b| a.light.total_cmp(&b.light));
    Some(lit[lit.len() / 2].id)
}

/// The volume around the models of a viewport and when it is lit for
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BorrowedVolume {
    pub place: VolumeBox,
    pub bakes: Bakes,
}

impl BorrowedVolume {
    /// `None` for a map without volumes
    pub fn of(game: ProjectType, volumes: &BakedVolumes, settings: &ViewportSettings) -> Option<Self> {
        let chosen = Some(settings.Viewport_Environment_Volume).filter(|id| *id >= 0 && volumes.has(*id));
        let volume = chosen.or_else(|| median_volume(&summaries(volumes)))?;
        let has = |bake: u32| volumes.infos.contains_key(&(volume, bake));
        let wanted = Bakes::of(game, settings);
        let bakes = if has(wanted.from) {
            Bakes { to: wanted.to.filter(|(to, _)| has(*to)), ..wanted }
        } else {
            let (_, first) = volumes.infos.keys().find(|(id, _)| *id == volume)?;
            Bakes { from: *first, to: None }
        };
        // It starts a little below the origin, so that what stands there is inside
        let size = settings.Viewport_Environment_Volume_Size.max(1.0);
        let down = Matrix4x4::from_translation(Vector3::new(0.0, -size * 0.1, 0.0));
        let world = Matrix4x4::from_scale(Vector3::splat(size)) * down;
        let place = VolumeBox { volume, world, fade: size * 0.1, priority: 0, diffuse: 1.0, specular: 1.0 };
        Some(Self { place, bakes })
    }
}
