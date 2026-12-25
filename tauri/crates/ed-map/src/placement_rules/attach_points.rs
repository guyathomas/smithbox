use std::collections::HashMap;
use std::sync::Arc;

use ed_param::bank::ParamBanks;
use sb_contract::{AppError, ErrorCode, Project, Result, TaskContext};
use sb_maps::read::{entity_id_u32, entries, maps, MapInfo, MapReader};
use sb_params::Param;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::Serialize;
use ts_rs::TS;

use super::table::Table;
use super::tiles::map_name;
use super::PlacementRules;
use crate::session::{EntityKind, MapSession};

/// Where a row of `SmallBaseAndSpotAttachPoint` says that something goes: a small tile of the world of Nightreign, and a
/// region by its entity ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttachPoint {
    pub area: u8,
    pub x: u8,
    pub z: u8,
    /// Which Shifting Earth it is for.
    pub variant: u8,
    /// 0 when there is none.
    pub region: u32,
}

/// The region of an attach point.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct AttachRegion {
    pub map: String,
    pub name: String,
}

/// What a search for the region of an attach point found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AttachSearch {
    pub entity_id: u32,
    /// The small tile that the row names.
    pub tile: String,
    /// Null when no tile there has the region.
    pub region: Option<AttachRegion>,
}

/// The regions of maps that aren't open, by entity ID. Of several with the same the first.
pub(super) type RegionsById = Arc<HashMap<u32, String>>;

impl AttachPoint {
    /// From a row of the param. `None` when that doesn't have the fields.
    pub fn of(param: &Param, index: usize) -> Option<Self> {
        let [area, x, z] = Table::new(param, ["areaNo", "gridXNo", "gridZNo"])?.numbers(index).map(|value| value as u8);
        let number = |field| Table::new(param, [field]).map_or(0, |table| table.numbers(index)[0]);
        let (variant, region) = (number("mapVariantNo") as u8, number("attachPointEntityId") as u32);
        Some(Self { area, x, z, variant, region })
    }

    /// The tiles that can have the region, in the order they are searched: the small one that the row names, the large
    /// one around it, which has it most of the time, and the one between.
    pub fn tiles(&self) -> [String; 3] {
        let Self { area, x, z, variant, .. } = *self;
        let tile =
            |parts: u8, size: u8| map_name([area, x / parts, z / parts, variant.wrapping_mul(10).wrapping_add(size)]);
        [tile(1, 0), tile(4, 2), tile(2, 1)]
    }

    /// Those of them that the project has (`AttachCandidates`).
    pub fn known_tiles(&self, project: &Project) -> Result<Vec<MapInfo>> {
        let maps = maps(project.parts.get::<ProjectModel>()?);
        let find = |tile: &String| maps.iter().find(|map| map.name.eq_ignore_ascii_case(tile)).cloned();
        Ok(self.tiles().iter().filter_map(find).collect())
    }

    /// Searches the tiles for the region (`NrAttachPointLocator.Locate`): in those that are open as they are in the
    /// editor, in the others as they are saved. What a file has is kept until its map was open.
    pub fn locate(&self, cx: &TaskContext) -> Result<Option<AttachRegion>> {
        if self.region == 0 {
            return Ok(None);
        }
        for map in cx.read(|project| self.known_tiles(project))? {
            let name = match cx.read(|project| self.find_quickly(project, &map))? {
                Some(answer) => answer,
                None => match read_regions(cx, &map) {
                    Ok(regions) => regions.get(&self.region).cloned(),
                    Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
                    Err(error) => {
                        tracing::error!("The regions of {} weren't searched: {error}", map.name);
                        None
                    }
                },
            };
            if let Some(name) = name {
                return Ok(Some(AttachRegion { map: map.name, name }));
            }
        }
        Ok(None)
    }

    /// The region as far as it is known without reading a file. `None` when one has to be read, and an inner `None` when all
    /// tiles are known and none has it (`TryGetCached`).
    pub fn known_region(&self, project: &Project) -> Result<Option<Option<AttachRegion>>> {
        if self.region == 0 {
            return Ok(Some(None));
        }
        for map in self.known_tiles(project)? {
            match self.find_quickly(project, &map)? {
                None => return Ok(None),
                Some(Some(name)) => return Ok(Some(Some(AttachRegion { map: map.name, name }))),
                Some(None) => {}
            }
        }
        Ok(Some(None))
    }

    /// The name of the region if the map has it. `None` when its file has to be read to tell.
    fn find_quickly(&self, project: &Project, map: &MapInfo) -> Result<Option<Option<String>>> {
        let Some(open) = project.parts.get::<MapSession>()?.find(&map.name) else {
            let known = project.parts.get::<PlacementRules>()?.regions.get(&map.name);
            return Ok(known.map(|regions| regions.get(&self.region).cloned()));
        };
        let has_id = |id: &u32| open.fields(*id).is_some_and(|region| entity_id_u32(region) == self.region);
        let mut regions = open.of_kind(EntityKind::Region).map(|(id, _)| id);
        Ok(Some(regions.find(has_id).map(|id| open.name_of(id).into_owned())))
    }
}

fn read_regions(cx: &TaskContext, map: &MapInfo) -> Result<RegionsById> {
    let (model, settings) =
        cx.read(|project| Ok((project.parts.get::<ProjectModel>()?.clone(), project.shared.get::<Settings>())))?;
    let text = sb_core::app_host::text(cx.shared());
    let mut regions = HashMap::new();
    // The list of maps also has some without a file
    if model.files.fs().exists(&map.path) {
        let file = MapReader::new(&model, &settings, &text).read(map)?;
        for region in entries(file.regions()) {
            regions.entry(entity_id_u32(region)).or_insert_with(|| region.name().to_owned());
        }
    }
    let regions = Arc::new(regions);
    cx.edit(|project| {
        // While it is open its file can become another
        if project.parts.get::<MapSession>()?.find(&map.name).is_none() {
            project.parts.get_mut::<PlacementRules>()?.regions.insert(map.name.clone(), regions.clone());
        }
        Ok(())
    })?;
    Ok(regions)
}

/// Searches for the region of a row, by its unique id (`LocateAttach`).
pub(super) fn search(cx: &TaskContext, row: u32) -> Result<AttachSearch> {
    let point = cx.read(|project| {
        let gone = || AppError::not_found("The row isn't there any more");
        let (doc, index) = project.parts.get::<ParamBanks>()?.find(row).ok_or_else(gone)?;
        Ok(AttachPoint::of(doc.param(), index))
    })?;
    let point = point.ok_or_else(|| AppError::invalid("The row doesn't say where something is attached"))?;
    let [tile, ..] = point.tiles();
    Ok(AttachSearch { entity_id: point.region, tile, region: point.locate(cx)? })
}
