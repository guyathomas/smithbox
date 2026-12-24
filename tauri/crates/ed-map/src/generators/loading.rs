use std::collections::HashMap;

use ed_param::bank::{MapParam, ParamBanks};
use sb_contract::{DocId, Project, Result};
use sb_settings::Localization;

use super::{missing_params, not_loaded, LoadedGenerators};
use crate::actions::rows::name_start;
use crate::session::{EntityData, EntityKind, MapSession, Placed};

/// The order in which the C# loads and names them.
pub(super) const ORDER: [MapParam; 6] = [
    MapParam::GeneratorRegist,
    MapParam::GeneratorLocation,
    MapParam::Generator,
    MapParam::Event,
    MapParam::EventLocation,
    MapParam::ObjectInstance,
];

fn kind_of(param: MapParam) -> EntityKind {
    match param {
        MapParam::Generator | MapParam::GeneratorLocation => EntityKind::DS2Generator,
        MapParam::GeneratorRegist => EntityKind::DS2GeneratorRegist,
        MapParam::Event => EntityKind::DS2Event,
        MapParam::EventLocation => EntityKind::DS2EventLocation,
        MapParam::ObjectInstance => EntityKind::DS2ObjectInstance,
    }
}

/// What the objects of a map show, in their order.
struct NewObject {
    kind: EntityKind,
    /// The rows of a generator, or the only one.
    location: Option<u32>,
    row: Option<u32>,
    is_placed: bool,
}

/// Gives an open map objects for the rows of its params (`LoadDS2Generators`). Without one of the params, or without any,
/// it gets none, and says so in the log.
pub(super) fn load(project: &mut Project, map: DocId) -> Result<()> {
    let name = project.parts.get::<MapSession>()?.map(map)?.name().to_owned();
    let words = project.shared.get::<Localization>();
    let missing = missing_params(project, &name);
    if missing.as_ref().is_none_or(|missing| !missing.is_empty()) {
        tracing::error!("{}", not_loaded(&words, &name, missing.as_deref()));
        return Ok(());
    }
    name_rows(project, &name)?;
    let (objects, duplicates) = objects_of(project.parts.get()?, &name);

    let open = project.parts.get::<MapSession>()?.map(map)?;
    let (root, offset) = (open.root(), open.offset());
    let mut next = HashMap::new();
    for parent in [root, offset] {
        next.insert(parent, open.entity(parent)?.children().len());
    }
    let first = open.objects().len();
    let mut placed = Vec::with_capacity(objects.len());
    for (index, NewObject { kind, location, row, is_placed }) in objects.into_iter().enumerate() {
        // Of a generator without its own row, the location is all there is
        let data = match (row, location) {
            (Some(row), location) => EntityData::Rows { row, location },
            (None, Some(row)) => EntityData::Rows { row, location: None },
            (None, None) => continue,
        };
        let parent = if is_placed { offset } else { root };
        let child = next.entry(parent).or_default();
        placed.push(Placed { id: project.new_id(), index: first + index, parent, child_index: *child, kind, data });
        *child += 1;
    }
    project.parts.get_mut::<MapSession>()?.edit(map)?.insert(placed)?;
    if let Ok(loaded) = project.parts.get_mut::<LoadedGenerators>() {
        loaded.0.insert(map);
    }
    if !duplicates.is_empty() {
        let duplicates = duplicates.join(", ");
        tracing::error!("{}", words.format("MAP_Universe_DS2_Generator_Duplicate_IDs", &[&name, &duplicates]));
    }
    Ok(())
}

/// Names the rows that have no name. As in the C#, that is no change that the user has to save.
fn name_rows(project: &mut Project, map: &str) -> Result<()> {
    let params = project.parts.get_mut::<ParamBanks>()?;
    for param in ORDER {
        let Some(doc) = params.primary.map_param(param, map) else { continue };
        let rows = doc.rows().iter().zip(doc.param().rows());
        let unnamed = rows.filter(|(_, row)| row.name.as_deref().unwrap_or_default().is_empty());
        let start = name_start(kind_of(param));
        let names: Vec<_> = unnamed.map(|(id, row)| (*id, format!("{start}{}", row.id))).collect();
        if names.is_empty() {
            continue;
        }
        let mut edit = params.edit(doc.id)?;
        for (row, name) in names {
            edit.set_name(row, Some(name))?;
        }
    }
    Ok(())
}

/// The objects for the rows of a map, and which rows have the ID of an earlier one.
fn objects_of(params: &ParamBanks, map: &str) -> (Vec<NewObject>, Vec<String>) {
    let (mut objects, mut duplicates): (Vec<NewObject>, Vec<String>) = (Vec::new(), Vec::new());
    // The first object of each ID that generators have
    let mut generators: HashMap<i32, usize> = HashMap::new();
    for param in ORDER {
        let Some(doc) = params.primary.map_param(param, map) else { continue };
        let kind = kind_of(param);
        for (index, (uid, row)) in doc.rows().iter().zip(doc.param().rows()).enumerate() {
            let known = (kind == EntityKind::DS2Generator).then(|| generators.get(&row.id).copied()).flatten();
            let duplicate = || format!("{} {}", param.name("").trim_end_matches('_'), row.id);
            match param {
                MapParam::Generator => {
                    let joined = known.and_then(|known| objects.get_mut(known)).filter(|object| object.row.is_none());
                    if let Some(object) = joined {
                        object.row = Some(*uid);
                        continue;
                    }
                    if known.is_some() {
                        duplicates.push(duplicate());
                    }
                }
                MapParam::GeneratorLocation if known.is_some() => duplicates.push(duplicate()),
                // The C# only looks for them in this one, and finds the others when it saves
                MapParam::GeneratorRegist if doc.occurrence(index) > 0 => duplicates.push(duplicate()),
                _ => {}
            }
            if kind == EntityKind::DS2Generator {
                generators.entry(row.id).or_insert(objects.len());
            }
            let (location, own) = match param {
                MapParam::GeneratorLocation => (Some(*uid), None),
                _ => (None, Some(*uid)),
            };
            let is_placed = matches!(param, MapParam::GeneratorLocation | MapParam::EventLocation);
            objects.push(NewObject { kind, location, row: own, is_placed });
        }
    }
    (objects, duplicates)
}
