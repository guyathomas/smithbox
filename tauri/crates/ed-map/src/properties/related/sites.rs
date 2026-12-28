//! Nightreign attachment sites are grouped by (base, variation), with
//! ties kept in table order. Previewing a site is display-only.
use super::*;
use crate::{
    placement_rules::{self, SitesOf},
    visibility,
};
use std::collections::{HashMap, HashSet};

#[derive(Serialize, TS)]
pub(super) struct Base {
    base: String,
    alias: String,
    variation: i32,
    patterns: usize,
    placed: bool,
}

pub(super) fn at(project: &Project, map: &OpenMap, object: u32) -> Result<Vec<Base>> {
    let entity = map.entity(object)?;
    if entity.kind() != EntityKind::Region {
        return Ok(Vec::new());
    }
    let id = map.fields(object).map(sb_maps::read::entity_id_u32).unwrap_or(0);
    if id == 0 {
        return Ok(Vec::new());
    }
    let region = map.name_of(object);
    let sites = placement_rules::sites_of(project, &SitesOf::Region(id))?.unwrap_or_default();
    let placed = placement_rules::placed_bases(project)?;
    let mut groups = Vec::new();
    let mut indexes = HashMap::new();
    let mut patterns = HashSet::new();
    for site in sites {
        let Some(base) = site.base.filter(|b| !b.is_empty()) else { continue };
        let index = *indexes.entry((base.clone(), site.variation)).or_insert_with(|| {
            let here = placed.iter().any(|p| p.base == base && p.map == map.name() && p.region == region);
            groups.push(Base { base, alias: site.base_name, variation: site.variation, patterns: 0, placed: here });
            groups.len() - 1
        });
        if patterns.insert((index, site.pattern)) {
            groups[index].patterns += 1
        }
    }
    groups.sort_by_key(|group| std::cmp::Reverse(group.patterns));
    Ok(groups)
}

#[derive(Deserialize, TS)]
pub(super) struct PlaceBase {
    stamp: Stamp,
    base: String,
    variation: i32,
    reset: bool,
}

pub(super) fn change(project: &mut Project, args: PlaceBase) -> Result<()> {
    if project.parts.get::<ProjectModel>()?.descriptor.project_type != ProjectType::NR {
        return Err(stale());
    }
    let PlaceBase { stamp, base, variation, reset } = args;
    let map = stamp.check(project)?;
    if !at(project, map, stamp.object)?.iter().any(|g| g.base == base && g.variation == variation && g.placed == reset)
    {
        return Err(stale());
    }
    if reset {
        return placement_rules::reset_base(project, &base);
    }
    let region = map.name_of(stamp.object).into_owned();
    let map = map.name().to_owned();
    let owner = project.parts.get::<MapSession>()?.find(&base).map_or(stamp.view, OpenMap::view);
    let info = visibility::info(project, owner)?;
    let mut control = info.options;
    placement_rules::show_base(project, stamp.view, &base, &map, &region)?;
    control.enabled = true;
    control.variations.insert(base, variation);
    visibility::preview(project, owner, info.instance, control)
}
