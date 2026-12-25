//! The treasure of a map that gives an item lot.

use std::collections::HashMap;
use std::sync::Arc;

use ed_param::bank::ParamBanks;
use sb_contract::{AppError, Part, Project, ProjectType, Result, TaskContext};
use sb_fields::Object;
use sb_maps::read::{entries, find_map, MapReader};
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

/// Of the maps that aren't open: the last one that was asked for, as its file was then.
#[derive(Debug, Default)]
pub(super) struct ReadTreasures(Option<(String, Arc<PartsByLot>)>);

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

/// What the open map or the last file that was read says. `None` when the file has to be read.
fn known(project: &Project, map: &str, field: &str) -> Result<Option<Arc<PartsByLot>>> {
    let open = project.parts.get::<MapSession>().ok().and_then(|session| session.find(map));
    let Some(open) = open else {
        let read = project.parts.get::<ReadTreasures>().ok().and_then(|read| read.0.as_ref());
        return Ok(read.filter(|(name, _)| name == map).map(|(_, treasures)| treasures.clone()));
    };
    let mut treasures = PartsByLot::new();
    for (_, event) in open.of_kind(EntityKind::Event) {
        if let Some(event) = event.entry().filter(|event| event.kind().name == "Treasure") {
            add(&mut treasures, field, event);
        }
    }
    Ok(Some(Arc::new(treasures)))
}

/// The treasure that gives the item lot of a row. `None` when its map has none, or the row names no map.
pub(super) fn find(cx: &TaskContext, row: u32) -> Result<Option<Treasure>> {
    let (game, lot, known) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?;
        let gone = || AppError::not_found("The row isn't there any more");
        let (doc, index) = project.parts.get::<ParamBanks>()?.find(row).ok_or_else(gone)?;
        let game = model.descriptor.project_type;
        let lot = item_lot(game, &doc.name, doc.param().rows()[index].id);
        let known = lot.as_ref().map(|lot| known(project, &lot.map, lot_field(game))).transpose()?.flatten();
        Ok((game, lot, known))
    })?;
    let Some(ItemLot { map, lot }) = lot else { return Ok(None) };
    let treasures = match known {
        Some(treasures) => treasures,
        None => match read(cx, &map, lot_field(game))? {
            Some(treasures) => treasures,
            None => return Ok(None),
        },
    };
    let part = treasures.get(&lot).filter(|part| !part.is_empty()).cloned();
    Ok(part.map(|part| Treasure { map, part }))
}

fn read(cx: &TaskContext, map: &str, field: &str) -> Result<Option<Arc<PartsByLot>>> {
    let (model, settings) =
        cx.read(|project| Ok((project.parts.get::<ProjectModel>()?.clone(), project.shared.get::<Settings>())))?;
    let Some(info) = find_map(&model, map) else { return Ok(None) };
    let text = sb_core::app_host::text(cx.shared());
    // The list of maps also has some without a file
    if !model.files.fs().exists(&info.path) {
        return Ok(None);
    }
    let file = MapReader::new(&model, &settings, &text).read(&info)?;
    let mut treasures = PartsByLot::new();
    for event in entries(file.events()).filter(|event| event.kind().name == "Treasure") {
        add(&mut treasures, field, event);
    }
    let treasures = Arc::new(treasures);
    cx.edit(|project| {
        project.parts.get_or_default::<ReadTreasures>().0 = Some((map.to_owned(), treasures.clone()));
        Ok(())
    })?;
    Ok(Some(treasures))
}

/// After the maps were saved: what was read of their files doesn't count any more.
pub(crate) fn forget(project: &mut Project) {
    project.parts.remove::<ReadTreasures>();
}
