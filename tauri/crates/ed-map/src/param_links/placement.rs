//! Where a row of Nightreign puts something in the maps (`MapPlacementPanel`).

use ed_param::bank::ParamDoc;
use sb_contract::{DocId, Project, Result};
use sb_maps::read::find_map;
use sb_params::Param;
use sb_project::project_model::ProjectModel;
use serde::Serialize;
use ts_rs::TS;

use super::{active_row, row_label};
use crate::placement_rules::variations::small_base_map;
use crate::placement_rules::{doc, AttachPoint, AttachRegion, SessionParts, Table, ATTACH_POINTS, SMALL_BASES};

/// What a row says of a place. A param has only some of the parts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RowPlacement {
    /// The params that were read.
    pub docs: Vec<DocId>,
    /// The row of the attach point that a site names. 0 for another param.
    pub attach_id: i32,
    /// The row puts a small base there.
    pub is_site: bool,
    /// Null when a site names a row that isn't there.
    pub attach: Option<AttachRow>,
    pub base: Option<PlacedBaseRow>,
    /// The keys that a map object has to have: of the place, of the condition, and the step.
    pub scenario: Option<[i32; 3]>,
}

/// A row of `SmallBaseAndSpotAttachPoint`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AttachRow {
    /// Its unique id.
    pub row: u32,
    /// The ID with the name.
    pub label: String,
    /// The small tile that it names.
    pub tile: String,
    pub entity_id: u32,
    /// The maps of the project that can have the region, in the order in which they are searched.
    pub tiles: Vec<String>,
    /// The region if it is known.
    pub region: Option<AttachRegion>,
    /// All of the maps were searched, and none has the region.
    pub is_missing: bool,
}

/// The small base of a site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PlacedBaseRow {
    pub map: String,
    /// What its row is called. Can be empty.
    pub name: String,
    pub variation: i32,
    /// The project has the map.
    pub is_there: bool,
    /// How many of its objects only this variation has, once the maps were scanned.
    pub parts: Option<u32>,
}

impl AttachRow {
    /// `None` when the param doesn't have the fields.
    pub(super) fn new(project: &Project, doc: &ParamDoc, index: usize) -> Result<Option<Self>> {
        let Some(point) = AttachPoint::of(doc.param(), index) else { return Ok(None) };
        let tiles = point.known_tiles(project)?.into_iter().map(|map| map.name).collect::<Vec<_>>();
        // Without the Map Editor nobody can search
        let known = point.known_region(project).unwrap_or_default();
        let [tile, ..] = point.tiles();
        Ok(Some(Self {
            row: doc.row_uid(index),
            label: row_label(doc.param(), index),
            tile,
            entity_id: point.region,
            is_missing: matches!(known, Some(None)) && !tiles.is_empty(),
            tiles,
            region: known.flatten(),
        }))
    }
}

impl PlacedBaseRow {
    /// `None` when the row names no base.
    pub(super) fn new(project: &Project, base: i32, variation: i32) -> Result<Option<Self>> {
        let Some(map) = small_base_map(base) else { return Ok(None) };
        let parts = SessionParts::of(project).ok().flatten();
        Ok(Some(Self {
            name: name_of(project, SMALL_BASES, base).unwrap_or_default(),
            variation,
            is_there: find_map(project.parts.get::<ProjectModel>()?, &map).is_some(),
            parts: parts.and_then(|parts| parts.count_in_variation(&map, variation)).map(|count| count as u32),
            map,
        }))
    }
}

/// The name of the first row with an ID.
fn name_of(project: &Project, param: &str, id: i32) -> Option<String> {
    let param = doc(project, param)?.param();
    param.rows()[param.index_of_id(id)?].name.clone().filter(|name| !name.trim().is_empty())
}

fn numbers<const N: usize>(param: &Param, index: usize, fields: [&str; N]) -> Option<[i32; N]> {
    Some(Table::new(param, fields)?.numbers(index))
}

/// Of the row that is active in a view. `None` for a param that puts nothing anywhere.
pub(super) fn placement_of(project: &Project, view: u32) -> Result<Option<RowPlacement>> {
    let Some((row_doc, index)) = active_row(project, view)? else { return Ok(None) };
    let param = row_doc.param();
    let mut found = RowPlacement { docs: vec![row_doc.id], ..RowPlacement::default() };
    let site = numbers(param, index, ["attachId", "smallBaseMapId", "variationId"]);
    if let Some([attach, base, variation]) = site {
        found.is_site = true;
        found.attach_id = attach;
        found.docs.extend([ATTACH_POINTS, SMALL_BASES].iter().filter_map(|name| Some(doc(project, name)?.id)));
        if let Some(points) = doc(project, ATTACH_POINTS) {
            let index = points.param().index_of_id(attach);
            found.attach = index.map(|index| AttachRow::new(project, points, index)).transpose()?.flatten();
        }
        found.base = PlacedBaseRow::new(project, base, variation)?;
    }
    if numbers(param, index, ["attachPointEntityId", "areaNo", "gridXNo", "gridZNo"]).is_some() {
        found.attach = AttachRow::new(project, row_doc, index)?;
    }
    found.scenario = numbers(param, index, ["placeScenarioId", "conditionScenarioId", "conditionScenarioStage"]);
    let is_any = found.is_site || found.attach.is_some() || found.scenario.is_some();
    Ok(is_any.then_some(found))
}
