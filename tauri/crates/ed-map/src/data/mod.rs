//! Map Data. The categories and table operate on the live objects of the view, including unsaved changes.
//! Column settings use the full C# class name and field paths verbatim.
mod overview;
mod table;

use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, DocId, Project, Registry, Result};
use sb_maps::read::{entries, map_alias};
use sb_msb::MsbParam;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::actions::classes;
use crate::check_search::is_compared;
use crate::session::{EntityKind, MapSession, MapViews, OpenMap};

pub fn register(r: &mut Registry) {
    r.query("map/data/info", info);
    r.query("map/data/table", table::table);
    r.edit("map/data/set", table::set);
    r.query("map/data/overview", overview::overview);
}

#[derive(Debug, Deserialize, TS)]
struct MapDataView {
    view: u32,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct DataInfo {
    map: DocId,
    name: String,
    alias: String,
    groups: Vec<DataGroup>,
    selected: Vec<u32>,
    follow: Option<DataClass>,
    needs_vanilla: bool,
}

#[derive(Debug, Serialize, TS)]
struct DataGroup {
    kind: EntityKind,
    count: u32,
    types: Vec<DataType>,
}

#[derive(Debug, Serialize, TS)]
struct DataType {
    name: String,
    count: u32,
    create: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, TS)]
struct DataClass {
    kind: EntityKind,
    name: String,
}

const ORDER: [EntityKind; 16] = [
    EntityKind::Models,
    EntityKind::Event,
    EntityKind::Region,
    EntityKind::Part,
    EntityKind::Routes,
    EntityKind::Layers,
    EntityKind::PartPose,
    EntityKind::Light,
    EntityKind::LightAtlas,
    EntityKind::LightProbeVolume,
    EntityKind::AutoInvadePoint,
    EntityKind::MultiPlayerWall,
    EntityKind::FogVolume,
    EntityKind::MapLimitArea,
    EntityKind::MapLimitEdge,
    EntityKind::AssetConfiguration,
];

/// Routes and layers are preserved in the MSB itself. They have no editor object to select or edit.
fn listed(map: &OpenMap, kind: EntityKind) -> Option<&dyn MsbParam> {
    let name = match kind {
        EntityKind::Routes => "Routes",
        EntityKind::Layers => "Layers",
        _ => return None,
    };
    map.rest().param(name)
}

fn ids(map: &OpenMap) -> impl Iterator<Item = u32> + '_ {
    map.models()
        .iter()
        .chain(map.objects())
        .copied()
        .filter(|id| map.entity(*id).is_ok_and(|e| ORDER.contains(&e.kind())))
}

fn info(project: &Project, args: MapDataView) -> Result<Option<DataInfo>> {
    let view = project.parts.get::<MapViews>()?.get(args.view)?;
    let session = project.parts.get::<MapSession>()?;
    let Some(map) = view.map().and_then(|name| session.find(name)) else { return Ok(None) };
    let settings = project.shared.get::<Settings>();
    let settings = &settings.map_editor;
    let mut counts: HashMap<_, HashMap<_, u32>> = HashMap::new();
    let mut follow = None;
    let selected: Vec<u32> = view.objects().iter().copied().filter(|id| map.entity(*id).is_ok()).collect();
    // MsbEntryView.UpdateFollowSelection does not switch categories during a multi-selection.
    let single = match view.objects() {
        [object] => Some(*object),
        _ => None,
    };
    for id in ids(map) {
        let kind = map.entity(id)?.kind();
        let name = map.type_name(id)?;
        if single == Some(id) {
            follow = Some(DataClass { kind, name: name.clone() })
        }
        *counts.entry(kind).or_default().entry(name).or_insert(0) += 1;
    }
    let mut groups = Vec::new();
    let model = project.parts.get::<ProjectModel>()?;
    let supported = crate::page::categories(model);
    for kind in ORDER {
        let list = listed(map, kind);
        let present = match kind {
            EntityKind::Models => true,
            EntityKind::Routes | EntityKind::Layers => list.is_some(),
            EntityKind::MapLimitEdge => supported.contains(&EntityKind::MapLimitArea),
            _ => supported.contains(&kind),
        };
        let mut counts_of_kind = counts.remove(&kind).unwrap_or_default();
        if let Some(list) = list {
            for entry in entries(list) {
                *counts_of_kind.entry(entry.kind().name.to_owned()).or_default() += 1;
            }
        }
        if counts_of_kind.is_empty() && (!present || !settings.MapDataEditor_CategoryView_Display_Empty_Base_Categories)
        {
            continue;
        }
        let mut known = classes(map, kind);
        let creatable: HashSet<_> = known.iter().copied().collect();
        if kind == EntityKind::Models {
            known.extend(map.rest().models().kinds().iter().map(|c| c.name))
        }
        if let Some(list) = list {
            known.extend(list.kinds().iter().map(|c| c.name));
        }
        let mut names: Vec<_> = known.into_iter().map(str::to_owned).collect();
        let mut others: Vec<_> = counts_of_kind.keys().filter(|s| !names.contains(*s)).cloned().collect();
        others.sort();
        names.extend(others);
        let types = names
            .into_iter()
            .filter_map(|name| {
                let count = counts_of_kind.get(&name).copied().unwrap_or(0);
                (count > 0 || settings.MapDataEditor_CategoryView_Display_Empty_Sub_Categories).then(|| DataType {
                    create: creatable.contains(name.as_str()),
                    name,
                    count,
                })
            })
            .collect();
        groups.push(DataGroup { kind, count: counts_of_kind.values().sum(), types });
    }
    let alias = map_alias(model, map.name()).to_owned();
    Ok(Some(DataInfo {
        map: map.id(),
        name: map.name().to_owned(),
        alias,
        groups,
        selected,
        follow,
        needs_vanilla: !is_compared(project, map),
    }))
}

fn of_view(project: &Project, view: u32, map: DocId) -> Result<&OpenMap> {
    let map = project.parts.get::<MapSession>()?.map(map)?;
    if map.view() != view {
        return Err(AppError::invalid("This map belongs to another view"));
    }
    Ok(map)
}
