use std::collections::HashMap;
use std::sync::Arc;

use sb_contract::{DocId, Project, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::table::{doc, Table};
use super::variations::small_base_map;
use super::PlacementRules;

pub const SITES: &str = "LotResultSmallBaseAndSpot";
pub const ATTACH_POINTS: &str = "SmallBaseAndSpotAttachPoint";
pub const SMALL_BASES: &str = "SmallBaseMapVariationParam";

/// A small base that a pattern of the world of Nightreign puts somewhere: a row of `LotResultSmallBaseAndSpot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PatternSite {
    pub pattern: i32,
    pub row: i32,
    /// The row of `SmallBaseAndSpotAttachPoint`.
    pub attach_row: i32,
    /// The entity ID of the region that the base is put at. 0 when there is none.
    pub region: u32,
    /// `m32_10_00_00`. Null when the row has none.
    pub base: Option<String>,
    /// What the row of the base is called. Can be empty.
    pub base_name: String,
    pub variation: i32,
}

/// Which sites to list.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SitesOf {
    /// By its entity ID.
    Region(u32),
    /// The map of a small base.
    Base(String),
    Pattern(i32),
}

impl SitesOf {
    fn has(&self, site: &PatternSite) -> bool {
        match self {
            Self::Region(id) => *id != 0 && site.region == *id,
            Self::Base(map) => site.base.as_ref().is_some_and(|base| base.eq_ignore_ascii_case(map)),
            Self::Pattern(pattern) => site.pattern == *pattern,
        }
    }
}

/// The sites, and the params they were made from with their numbers of changes.
#[derive(Debug, Clone)]
pub(super) struct KnownSites {
    params: Vec<Option<(DocId, u64)>>,
    sites: Arc<Vec<PatternSite>>,
}

/// All sites of all patterns, in the order of the param (`NrPatternSites`). `None` when the project doesn't have the
/// params or their fields.
pub fn pattern_sites(project: &Project) -> Result<Option<Arc<Vec<PatternSite>>>> {
    let state = |name| doc(project, name).map(|doc| (doc.id, doc.changes()));
    let params = [SITES, ATTACH_POINTS, SMALL_BASES].map(state).to_vec();
    let mut known = project.parts.get::<PlacementRules>()?.sites.lock();
    if let Some(known) = known.as_ref().filter(|known| known.params == params) {
        return Ok(Some(known.sites.clone()));
    }
    let sites = read(project).map(Arc::new);
    *known = sites.clone().map(|sites| KnownSites { params, sites });
    Ok(sites)
}

fn read(project: &Project) -> Option<Vec<PatternSite>> {
    let sites = Table::of(project, SITES, ["patternId", "attachId", "smallBaseMapId", "variationId"])?;
    let points = Table::of(project, ATTACH_POINTS, ["attachPointEntityId"])?;
    let mut regions = HashMap::new();
    for (id, [region]) in points.rows() {
        regions.entry(id).or_insert(region as u32);
    }
    let bases = doc(project, SMALL_BASES).map(|doc| doc.param());
    let name_of = |id| {
        let rows = bases?.rows();
        rows.get(bases?.index_of_id(id)?)?.name.clone()
    };
    let mut names = HashMap::new();
    let site = |(row, [pattern, attach_row, base, variation]): (i32, [i32; 4])| PatternSite {
        pattern,
        row,
        attach_row,
        region: regions.get(&attach_row).copied().unwrap_or_default(),
        base: small_base_map(base),
        base_name: names.entry(base).or_insert_with(|| name_of(base).unwrap_or_default()).clone(),
        variation,
    };
    Some(sites.rows().map(site).collect())
}

/// Those of one region, base or pattern. `None` when the project doesn't have the params.
pub fn sites_of(project: &Project, of: &SitesOf) -> Result<Option<Vec<PatternSite>>> {
    let sites = pattern_sites(project)?;
    Ok(sites.map(|sites| sites.iter().filter(|site| of.has(site)).cloned().collect()))
}
