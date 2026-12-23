//! The entities of a map, to pick from where a script needs the ID of one (`Data/EmevdMapEntities.cs`).

use sb_contract::{Result, TaskContext};
use sb_maps::read::{entity_id, entries, find_map, open_map, MapReader};
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::Serialize;
use ts_rs::TS;

use super::{text_of, words};

/// Something in a map that has an entity ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EmevdMapEntity")]
pub struct MapEntity {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    /// `Enemy`, `Asset`, `SpawnPoint`.
    pub class: String,
    /// `Part: Enemy`. Of a region of an old game only `Region`, as those have no kinds.
    pub kind: String,
    /// Of any game, dummies too. In Dark Souls II enemies come from params, not from the map.
    pub is_enemy: bool,
}

/// The entities of the map of a file, `m10_00_00_00`, by ID: only of one that is open in the Map Editor, with its unsaved edits.
/// `None` for others, as in C#.
pub fn map_entities(cx: &TaskContext, map: &str) -> Result<Option<Vec<MapEntity>>> {
    let found = cx.read(|project| {
        let Some(open) = open_map(project, map) else { return Ok(None) };
        let model = project.parts.get::<ProjectModel>()?;
        let reader = MapReader::new(model, &project.shared.get::<Settings>(), &text_of(words(project)));
        Ok(find_map(model, map).map(|info| (reader, info, open)))
    })?;
    let Some((reader, info, open)) = found else { return Ok(None) };
    let file = reader.read_open_or_saved(&info, Some(&open))?;
    let mut found = Vec::new();
    for param in [file.parts(), file.regions(), file.events()] {
        for entry in entries(param) {
            let Some(id) = entity_id(entry).filter(|id| *id > 0) else { continue };
            let class = entry.kind().name.to_owned();
            // `SoulsFormats.MSBE+Part+Enemy`, but `SoulsFormats.MSB1+Region`, where C# says `MSB1: Region`
            let kind = match entry.kind().type_name.split('+').skip(1).collect::<Vec<_>>()[..] {
                [section, _] => format!("{section}: {class}"),
                _ => class.clone(),
            };
            let is_enemy = class.to_ascii_lowercase().contains("enemy");
            found.push(MapEntity { id, name: entry.name().to_owned(), class, kind, is_enemy });
        }
    }
    found.sort_by_key(|entity| entity.id);
    Ok(Some(found))
}
