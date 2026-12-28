//! Project edited map data into the single mesh space before regeneration.

use super::{grid::Faces, SetReport};
use crate::nav_model::{entry_to_map, NavMeshExt, NavigationMap, NavmeshSet};
use crate::nav_rules::user_edges::{original_edge_count, UserLink, DEFAULT_CLEARANCE};
use sb_hkgeom::nav::edge_flags;
use sb_io::{Result, Vector3};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Current {
    pub grid: Faces,
    pub data: Vec<i32>,
    pub model: Vec<i32>,
}

impl Current {
    pub fn new(map: &NavigationMap, set: NavmeshSet) -> Result<Self> {
        let mut result = Self::default();
        for (_, entry) in map.entries_of(set) {
            let Some(mesh) = map.mesh_of(entry) else { continue };
            let to_map = entry_to_map(entry);
            for f in 0..mesh.faces.len() {
                let mut corners = mesh.face_corners(f)?;
                for q in &mut corners {
                    *q = q.transform(&to_map)
                }
                result.grid.add(corners)?;
                result.model.push(entry.model_id);
                let data = (mesh.face_data_striding > 0)
                    .then(|| mesh.face_data.get(f * mesh.face_data_striding as usize))
                    .flatten();
                result.data.push(data.copied().unwrap_or(0));
            }
        }
        Ok(result)
    }
}

/// Lines reached by an existing connection from this map to another one, regardless of NVC name order.
pub(super) fn borders(map: &NavigationMap, set: NavmeshSet) -> Vec<(Vector3, Vector3)> {
    let mut names = HashMap::new();
    for (_, entry) in map.entries_of(set) {
        names.entry(entry.name_id).or_insert(entry);
    }
    let mut seen = HashSet::new();
    let mut lines = Vec::new();
    for nvc in &map.nvcs {
        let (is_a, is_b) = (nvc.map_a() == map.map_id, nvc.map_b() == map.map_id);
        if is_a == is_b {
            continue;
        }
        for connector in &nvc.nvc.connectors {
            for c in &connector.nav_mesh_connections {
                let key = if is_a {
                    (connector.main_name_id, c.edge_index)
                } else {
                    (connector.target_name_id, c.opposite_edge_index)
                };
                if !seen.insert(key) {
                    continue;
                }
                let Some(&entry) = names.get(&key.0) else { continue };
                let Some(mesh) = map.mesh_of(entry) else { continue };
                let Some(edge) = mesh.edges.get(key.1 as usize) else { continue };
                let (Ok(a), Ok(b)) = (mesh.vertex(edge.a), mesh.vertex(edge.b)) else { continue };
                let to_map = entry_to_map(entry);
                lines.push((a.transform(&to_map), b.transform(&to_map)));
            }
        }
    }
    lines
}

fn links(map: &NavigationMap, set: NavmeshSet) -> Result<Vec<UserLink>> {
    let mut links = Vec::new();
    for (_, entry) in map.entries_of(set) {
        let Some(mesh) = map.mesh_of(entry) else { continue };
        let to_map = entry_to_map(entry);
        let middle = |k: usize| -> Result<Vector3> {
            let edge = &mesh.edges[k];
            Ok(((mesh.vertex(edge.a)? + mesh.vertex(edge.b)?) / 2.).transform(&to_map))
        };
        for k in original_edge_count(mesh)..mesh.edges.len() {
            let edge = &mesh.edges[k];
            if edge.flags & edge_flags::BLOCKED != 0 || edge.opposite_edge >> 22 != 0 {
                continue;
            }
            let back = edge.opposite_edge as usize;
            let Some(opposite) = mesh.edges.get(back) else { continue };
            let both = opposite.flags & edge_flags::BLOCKED == 0;
            if both && back < k {
                continue;
            }
            let data = (mesh.edge_data_striding > 0)
                .then(|| mesh.edge_data.get(k * mesh.edge_data_striding as usize))
                .flatten();
            links.push(UserLink {
                from_face: 0,
                to_face: 0,
                from_point: middle(k)?,
                to_point: middle(back)?,
                bidirectional: both,
                edge_data: data.copied().unwrap_or(0),
                clearance: DEFAULT_CLEARANCE,
            });
        }
    }
    Ok(links)
}

fn same(a: &UserLink, b: &UserLink) -> bool {
    (a.from_point.distance(b.from_point) < 2. && a.to_point.distance(b.to_point) < 2.)
        || (a.bidirectional
            && b.bidirectional
            && a.from_point.distance(b.to_point) < 2.
            && a.to_point.distance(b.from_point) < 2.)
}

/// Existing links take precedence over generated ones, by face pair or by the placement of their endpoints.
pub(super) fn merge(
    map: &NavigationMap,
    set: NavmeshSet,
    faces: &Faces,
    labels: &[i32],
    generated: Vec<UserLink>,
    report: &mut SetReport,
) -> Result<Vec<UserLink>> {
    let mut kept = Vec::new();
    for mut link in links(map, set)? {
        let (Some(a), Some(b)) = (faces.nearest(link.from_point), faces.nearest(link.to_point)) else {
            report.links_no_face += 1;
            continue;
        };
        if a == b {
            report.links_same_face += 1;
            continue;
        }
        if labels[a] < 0 || labels[b] < 0 {
            report.links_pruned += 1;
            continue;
        }
        link.from_face = a;
        link.to_face = b;
        link.from_point = faces.project(a, link.from_point);
        link.to_point = faces.project(b, link.to_point);
        kept.push(link);
    }
    report.links_kept = kept.len();
    let pair = |link: &UserLink| (link.from_face.min(link.to_face), link.from_face.max(link.to_face));
    let pairs: HashSet<_> = kept.iter().map(pair).collect();
    for link in generated {
        if pairs.contains(&pair(&link)) || kept[..report.links_kept].iter().any(|k| same(k, &link)) {
            continue;
        }
        kept.push(link);
    }
    Ok(kept)
}
