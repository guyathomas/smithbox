use std::time::{Duration, Instant};

use sb_contract::{AppError, Project, Result};
use sb_io::Vector3;
use sb_settings::Localization;
use serde::Serialize;
use ts_rs::TS;

use super::table::Table;
use super::PlacementRules;
use crate::entities::{transform_values, Places, Transform};
use crate::session::{load_map, remove_dead, EntityKind, LoadOptions, MapLoads, MapSession, Node};

/// A base isn't put anywhere any more when its maps took longer than this.
const LONGEST_WAIT: Duration = Duration::from_secs(2 * 60);

/// A small base of Nightreign that is shown where a pattern puts it. Nothing of that is saved.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PlacedBase {
    pub base: String,
    /// The map with the region that it is at.
    pub map: String,
    pub region: String,
    /// How much higher than the region it is, as `MapDefaultInfoParam` says.
    pub offset_y: f32,
}

/// A base that waits until its maps are loaded.
#[derive(Debug, Clone)]
pub(super) struct WaitingBase {
    base: String,
    map: String,
    region: String,
    requested: Instant,
}

/// Moves a whole map. As for the tiles of the world, it is no step to undo and nothing to save.
pub(crate) fn move_map(project: &mut Project, map: &str, to: &Transform) -> Result<()> {
    let session = project.parts.get_mut::<MapSession>()?;
    let Some(id) = session.find(map).map(|map| map.id()) else { return Ok(()) };
    let mut node = Node::default();
    for (path, value) in transform_values(&node, to, false) {
        path.set(&mut node, value)?;
    }
    session.place(id, node)
}

/// The bases that are shown in a place, in the order they were put there.
pub fn placed_bases(project: &Project) -> Result<&[PlacedBase]> {
    Ok(&project.parts.get::<PlacementRules>()?.placed)
}

/// Shows an open small base at a region of another open map (`NrSmallBasePlacement.Place`), turned as the region is.
pub fn place_base(project: &mut Project, base: &str, map: &str, region: &str) -> Result<()> {
    let words = project.shared.get::<Localization>();
    let session = project.parts.get::<MapSession>()?;
    let find = |name: &str| {
        session.find(name).ok_or_else(|| AppError::not_found(words.format("MAP_SmallBase_Not_Loaded", &[&name])))
    };
    find(base)?;
    let open = find(map)?;
    let missing = || AppError::not_found(words.format("MAP_SmallBase_No_Region", &[&region, &map]));
    let id = open
        .of_kind(EntityKind::Region)
        .map(|(id, _)| id)
        .find(|id| open.name_of(*id) == region)
        .ok_or_else(missing)?;
    let parts = Places::of(project, open).world_matrix(id)?.decompose();
    let bad = || AppError::invalid(words.format("MAP_SmallBase_Bad_Transform", &[&region]));
    let rotation = parts.rotation.ok_or_else(bad)?;
    let offset_y = offset_of(project, base);
    let position = parts.translation + Vector3::new(0.0, offset_y, 0.0);

    move_map(project, base, &Transform { position, rotation, scale: Vector3::ONE })?;
    let placed = &mut project.parts.get_mut::<PlacementRules>()?.placed;
    let new = PlacedBase { base: base.to_owned(), map: map.to_owned(), region: region.to_owned(), offset_y };
    match placed.iter_mut().find(|placed| placed.base == base) {
        Some(old) => *old = new,
        None => placed.push(new),
    }
    tracing::info!("{}", words.format("MAP_SmallBase_Placed", &[&base, &region, &map]));
    Ok(())
}

/// Puts a base back to its own origin.
pub fn reset_base(project: &mut Project, base: &str) -> Result<()> {
    project.parts.get_mut::<PlacementRules>()?.placed.retain(|placed| placed.base != base);
    move_map(project, base, &Transform::default())
}

/// How much higher the game puts a map (`mapPosOffsetY` of `MapDefaultInfoParam`). 0 when it doesn't say.
fn offset_of(project: &Project, map: &str) -> f32 {
    let row = map.strip_prefix('m').filter(|_| map.len() == 12).and_then(|map| map.replace('_', "").parse().ok());
    let offset = || {
        let table = Table::of(project, "MapDefaultInfoParam", ["mapPosOffsetY"])?;
        Some(table.floats(table.find(row?)?)[0])
    };
    offset().unwrap_or_default()
}

/// Loads both maps if they aren't open, and then puts the base at the region (`placebase`). A newer request for the
/// same base replaces the older one.
pub fn show_base(project: &mut Project, view: u32, base: &str, map: &str, region: &str) -> Result<()> {
    remove_dead(project)?;
    project.parts.get_mut::<PlacementRules>()?.waiting.retain(|waiting| waiting.base != base);
    for name in [map, base] {
        if project.parts.get::<MapSession>()?.find(name).is_none() {
            load_map(project, view, name, LoadOptions::default())?;
        }
    }
    if !project.parts.get::<MapLoads>()?.is_busy() {
        return place_base(project, base, map, region);
    }
    let [base, map, region] = [base, map, region].map(str::to_owned);
    let waiting = WaitingBase { base, map, region, requested: Instant::now() };
    project.parts.get_mut::<PlacementRules>()?.waiting.push(waiting);
    Ok(())
}

/// Nothing is loading any more: puts the bases where they were to go.
pub(crate) fn place_waiting(project: &mut Project) {
    let Ok(rules) = project.parts.get_mut::<PlacementRules>() else { return };
    for WaitingBase { base, map, region, requested } in std::mem::take(&mut rules.waiting) {
        if requested.elapsed() > LONGEST_WAIT {
            let words = project.shared.get::<Localization>();
            tracing::error!("{}", words.format("MAP_SmallBase_Gave_Up", &[&base, &map]));
        } else if let Err(error) = place_base(project, &base, &map, &region) {
            tracing::error!("{error}");
        }
    }
}
