//! The treasure of a map that gives an item lot.

use std::collections::HashMap;
use std::sync::Arc;

use ed_param::bank::ParamBanks;
use sb_containers::ReadOptions;
use sb_contract::{AppError, InFile, Part, Project, ProjectType, Result, TaskContext};
use sb_fields::Object;
use sb_maps::read::{entries, find_map, read_options, MapFile};
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::Serialize;
use ts_rs::TS;

use super::places::{item_lot, ItemLot};
use crate::session::{EntityKind, MapSession};

/// The asset that holds a treasure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Treasure {
    pub map: String,
    pub part: String,
}

/// The parts with the treasures of a map, by item lot. Of several treasures with the same lot the first counts.
type PartsByLot = HashMap<i32, String>;

/// Keep one closed map. The file can change through another editor or a direct map
/// write, so a map name alone is never sufficient to reuse its parsed treasures.
#[derive(Debug, Default)]
struct ReadTreasures(Option<Arc<Parsed>>);

#[derive(Debug)]
struct Parsed {
    game: ProjectType,
    map: String,
    options: ReadOptions,
    bytes: Arc<[u8]>,
    treasures: PartsByLot,
}

impl Part for ReadTreasures {}

/// Where a treasure keeps its lot.
fn lot_field(game: ProjectType) -> &'static str {
    match game {
        ProjectType::DS1 | ProjectType::DS1R => "ItemLots[0]",
        ProjectType::BB | ProjectType::DS3 => "ItemLot1",
        _ => "ItemLotID",
    }
}

fn add(treasures: &mut PartsByLot, field: &str, event: &dyn Object) {
    let text = |path: &str| Some(sb_fields::get(event, path).ok()?.as_str()?.to_owned());
    let lot = sb_fields::get(event, field).ok().and_then(|value| i32::try_from(value.as_integer()?).ok());
    if let Some(lot) = lot {
        treasures.entry(lot).or_insert_with(|| text("TreasurePartName").unwrap_or_default());
    }
}

/// An open map takes precedence even when its last treasure was just removed.
fn open(project: &Project, map: &str, field: &str) -> Option<PartsByLot> {
    let open = project.parts.get::<MapSession>().ok()?.find(map)?;
    let mut treasures = PartsByLot::new();
    for (_, event) in open.of_kind(EntityKind::Event) {
        if let Some(event) = event.entry().filter(|event| event.kind().name == "Treasure") {
            add(&mut treasures, field, event);
        }
    }
    Some(treasures)
}

fn source(project: &Project, row: u32) -> Result<(ProjectType, Option<ItemLot>)> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let gone = || AppError::not_found("The row isn't there any more");
    let (doc, index) = project.parts.get::<ParamBanks>()?.find(row).ok_or_else(gone)?;
    Ok((game, item_lot(game, &doc.name, doc.param().rows()[index].id)))
}

fn target(item: &ItemLot, treasures: &PartsByLot) -> Option<Treasure> {
    let part = treasures.get(&item.lot).filter(|part| !part.is_empty())?;
    Some(Treasure { map: item.map.clone(), part: part.clone() })
}

/// The treasure that gives the item lot of a row. `None` when its map has none, or the row names no map.
pub(super) fn find(cx: &TaskContext, row: u32) -> Result<Option<Treasure>> {
    let (game, item, live) = cx.read(|project| {
        let (game, item) = source(project, row)?;
        let live = item.as_ref().and_then(|item| open(project, &item.map, lot_field(game)));
        Ok((game, item, live))
    })?;
    let Some(item) = item else { return Ok(None) };
    if let Some(live) = live {
        return Ok(target(&item, &live));
    }
    let saved = read(cx, &item.map, game);
    cx.check()?;
    cx.edit(|project| {
        // The row can be renumbered, or the map opened and edited, during the file read.
        let (current_game, current) = source(project, row)?;
        if current_game != game || current.as_ref() != Some(&item) {
            return Ok(None);
        }
        if let Some(live) = open(project, &item.map, lot_field(game)) {
            return Ok(target(&item, &live));
        }
        let Some(saved) = saved? else { return Ok(None) };
        let answer = target(&item, &saved.treasures);
        project.parts.get_or_default::<ReadTreasures>().0 = Some(saved);
        Ok(answer)
    })
}

fn read(cx: &TaskContext, map: &str, game: ProjectType) -> Result<Option<Arc<Parsed>>> {
    let (model, settings, cached) = cx.read(|project| {
        let cached = project.parts.get::<ReadTreasures>().ok().and_then(|read| read.0.clone());
        Ok((project.parts.get::<ProjectModel>()?.clone(), project.shared.get::<Settings>(), cached))
    })?;
    let Some(info) = find_map(&model, map) else { return Ok(None) };
    let text = sb_core::app_host::text(cx.shared());
    let explain = |key, error: AppError| {
        let reason = error.message.clone();
        AppError { message: text(key, &[info.path.as_str()]), ..error.with_details(reason) }
    };
    // The list of maps also has some without a file
    let bytes = model.files.fs().try_read(&info.path).map_err(|e| explain("MAP_Data_Failed_Read_VPS", e))?;
    let Some(bytes) = bytes else { return Ok(None) };
    let options = read_options(game, &settings);
    if let Some(cached) = cached {
        if cached.map == map && cached.game == game && cached.options == options && cached.bytes == bytes {
            return Ok(Some(cached));
        }
    }
    cx.check()?;
    let file = MapFile::read(game, &bytes, &options)
        .in_file(info.path.as_str())
        .map_err(|e| explain("MAP_Data_Failed_Read_MSB", e))?;
    let mut treasures = PartsByLot::new();
    for event in entries(file.events()).filter(|event| event.kind().name == "Treasure") {
        add(&mut treasures, lot_field(game), event);
    }
    Ok(Some(Arc::new(Parsed { map: map.to_owned(), game, options, bytes, treasures })))
}

/// After the maps were saved: what was read of their files doesn't count any more.
pub(crate) fn forget(project: &mut Project) {
    project.parts.remove::<ReadTreasures>();
}
