use std::collections::{BTreeMap, HashSet};

use sb_contract::{Project, ProjectType, Result};
use sb_maps::read::maps;
use sb_project::project_model::ProjectModel;
use serde::Serialize;
use ts_rs::TS;

use super::tiles::{map_name, map_numbers};
use crate::session::{load_map, LoadOptions, MapSession};

/// What a tile is to another that covers a part of it or more than it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub enum Relation {
    /// The next larger one that covers it.
    Parent,
    /// The one that covers the parent.
    Ancestor,
    /// One of the four next smaller ones.
    Child,
    /// One of a child's.
    Descendant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct RelatedMap {
    pub map: String,
    pub relation: Relation,
}

/// The other sizes of a tile of the world of Elden Ring that the project has, by name
/// (`MapConnections_ER.GetRelatedMaps`). Any other map has none.
pub fn related_maps(project: &Project, map: &str) -> Result<Vec<RelatedMap>> {
    let model = project.parts.get::<ProjectModel>()?;
    let Some([area @ (60 | 61), x, z, size]) = map_numbers(map) else { return Ok(Vec::new()) };
    if x == 0 || z == 0 || model.descriptor.project_type != ProjectType::ER {
        return Ok(Vec::new());
    }
    let known: HashSet<_> = maps(model).into_iter().map(|map| map.name).collect();
    let mut related = BTreeMap::new();
    let mut add = |x: u8, z: u8, size: u8, relation: Relation| {
        let name = map_name([area, x, z, size]);
        let is_known = known.contains(&name);
        if is_known {
            related.insert(name, relation);
        }
        is_known
    };
    let scale = size % 10;
    if scale < 2 && add(x / 2, z / 2, size.wrapping_add(1), Relation::Parent) && scale == 0 {
        add(x / 4, z / 4, size.wrapping_add(2), Relation::Ancestor);
    }
    if scale > 0 {
        for (x, z) in quarters(x, z) {
            if add(x, z, size - 1, Relation::Child) && scale == 2 {
                for (x, z) in quarters(x, z) {
                    add(x, z, size - 2, Relation::Descendant);
                }
            }
        }
    }
    Ok(related.into_iter().map(|(map, relation)| RelatedMap { map, relation }).collect())
}

/// The four tiles of the next smaller size that a tile covers.
fn quarters(x: u8, z: u8) -> [(u8, u8); 4] {
    let (x, z) = (x.wrapping_mul(2), z.wrapping_mul(2));
    [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(right, up)| (x.wrapping_add(right), z.wrapping_add(up)))
}

/// Loads those that aren't open, all at once (`LoadRelatedMapsER`). One that can't be loaded doesn't stop the others.
/// The answer is the first error.
pub fn load_related(project: &mut Project, view: u32, map: &str) -> Result<()> {
    let mut result = Ok(());
    for RelatedMap { map, .. } in related_maps(project, map)? {
        if project.parts.get::<MapSession>()?.find(&map).is_none() {
            let loaded = load_map(project, view, &map, LoadOptions { select: false, at_once: true });
            if let (Err(_), Err(error)) = (&result, &loaded) {
                tracing::error!("{error}");
            }
            result = result.and(loaded);
        }
    }
    result
}
