//! A preview of missing and broken connections. Applying a plan touches only the NVA and loaded NVCs.
//! The caller controls whether to create new files and whether to rebuild gates afterwards.

use std::collections::{HashMap, HashSet};

use indexmap::IndexSet;
use sb_io::{Result, Vector3};
use sb_nav::nva::{Connector, NavMeshConnection, Section};
use sb_nav::Nvc;

use super::{find, gap, Pair, Parameters, Placed};
use crate::nav_model::mesh::edges_of;
use crate::nav_model::profile::is_open_world;
use crate::nav_model::{
    entry_placement, map_uid, packed_map_id, NavigationMap, NavmeshSet, NvcFile, RemapResult, NO_FACE,
};

pub const BROKEN_GAP: f32 = 5.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    /// None denotes the map's NVA. Keep list positions to distinguish duplicate connection records.
    pub nvc: Option<usize>,
    pub connector: usize,
    pub index: usize,
    pub pair: Pair,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub map_id: String,
    pub set: NavmeshSet,
    pub checked: usize,
    pub broken: Vec<(Stored, f32)>,
    pub added: Vec<Pair>,
    pub missing_reverse: usize,
    pub neighbours: Vec<String>,
    pub new_nvcs: Vec<String>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.broken.is_empty() && self.added.is_empty()
    }
    pub fn added_in_map(&self) -> usize {
        self.added.iter().filter(|p| p.map_a == p.map_b).count()
    }
    pub fn added_cross_map(&self) -> usize {
        self.added.len() - self.added_in_map()
    }
}

/// B's origin in A's map space. Tile scale affects origin and centre independently.
pub fn tile_offset(a: &str, b: &str) -> Option<Vector3> {
    fn origin(m: &str) -> Option<Vector3> {
        if !is_open_world(m) {
            return None;
        }
        let [_, x, z, version] = packed_map_id(m)?.to_be_bytes();
        let (factor, centre) = match version % 10 {
            1 => (2., 128.),
            2 => (4., 384.),
            _ => (1., 0.),
        };
        Some(Vector3::new(x as f32 * factor * 256. + centre, 0., z as f32 * factor * 256. + centre))
    }
    if a.get(..3) != b.get(..3) {
        return None;
    }
    Some(origin(b)? - origin(a)?)
}

pub fn grid_neighbours(map: &str) -> Vec<String> {
    let mut result = Vec::new();
    let Some(packed) = packed_map_id(map).filter(|_| is_open_world(map)) else { return result };
    let [area, x, z, version] = packed.to_be_bytes();
    for dx in -1..=1 {
        for dz in -1..=1 {
            let (x, z) = (i32::from(x) + dx, i32::from(z) + dz);
            if (dx, dz) != (0, 0) && (0..=99).contains(&x) && (0..=99).contains(&z) {
                result.push(format!("m{area:02}_{x:02}_{z:02}_{version:02}"));
            }
        }
    }
    result
}

pub fn nvc_name(a: &str, b: &str) -> String {
    if packed_map_id(a).unwrap_or_default() <= packed_map_id(b).unwrap_or_default() {
        format!("{a}_{b}")
    } else {
        format!("{b}_{a}")
    }
}

pub fn new_nvc(name: &str, a: &NavigationMap, b: &NavigationMap) -> NvcFile {
    let (first, second) = if name.get(..12) == Some(&a.map_id) { (a, b) } else { (b, a) };
    NvcFile {
        name: name.to_owned(),
        nvc: Nvc {
            map_uid: map_uid(&first.nva).unwrap_or_default(),
            opposite_map_uid: map_uid(&second.nva).unwrap_or_default(),
            ..Nvc::default()
        },
    }
}

/// AC6 has some nonempty overlaid navigation entries marked 1. The game never connects them.
pub fn meshes(map: &NavigationMap, set: NavmeshSet, offset: Vector3) -> Vec<Placed<'_>> {
    map.entries_of(set)
        .filter(|(_, n)| n.unk4c != 1)
        .filter_map(|(_, n)| {
            let mesh = map.mesh_of(n).filter(|m| !m.faces.is_empty())?;
            let turn = entry_placement(n);
            let offset = if turn.is_some() { offset } else { n.position + offset };
            Some(Placed { name_id: n.name_id, mesh, offset, map_id: &map.map_id, turn })
        })
        .collect()
}

pub fn stored(map: &NavigationMap) -> Vec<Stored> {
    let mut result = Vec::new();
    let mut collect = |nvc, map_a: &str, map_b: &str, connectors: &[Connector]| {
        for (connector, c) in connectors.iter().enumerate() {
            for (index, item) in c.nav_mesh_connections.iter().enumerate() {
                result.push(Stored {
                    nvc,
                    connector,
                    index,
                    pair: Pair {
                        map_a: map_a.to_owned(),
                        name_a: c.main_name_id,
                        face_a: item.face_index,
                        edge_a: item.edge_index,
                        map_b: map_b.to_owned(),
                        name_b: c.target_name_id,
                        face_b: item.opposite_face_index,
                        edge_b: item.opposite_edge_index,
                    },
                });
            }
        }
    };
    collect(None, &map.map_id, &map.map_id, map.connectors());
    for (i, file) in map.nvcs.iter().enumerate() {
        collect(Some(i), file.map_a(), file.map_b(), &file.nvc.connectors)
    }
    result
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanOptions {
    pub parameters: Parameters,
    pub only_name_id: Option<i32>,
    pub open_edges_only: bool,
    pub create_nvcs: bool,
}

impl Default for PlanOptions {
    fn default() -> Self {
        Self { parameters: Parameters::default(), only_name_id: None, open_edges_only: true, create_nvcs: false }
    }
}

fn fits(m: &Placed, face: i32, index: i32) -> bool {
    m.mesh.faces.get(face as usize).is_some_and(|f| edges_of(f).contains(&index))
        && m.mesh.edges.get(index as usize).is_some_and(|e| e.opposite_face == NO_FACE)
}

pub fn plan<'a>(
    map: &NavigationMap,
    set: NavmeshSet,
    neighbour: impl Fn(&str) -> Option<&'a NavigationMap>,
    options: &PlanOptions,
) -> Result<Plan> {
    let mut plan = Plan {
        map_id: map.map_id.clone(),
        set,
        checked: 0,
        broken: vec![],
        added: vec![],
        missing_reverse: 0,
        neighbours: vec![],
        new_nvcs: vec![],
    };
    let mut all = meshes(map, set, Vector3::ZERO);
    let mut new_pairs = IndexSet::new();
    let existing: HashSet<_> = map.nvcs.iter().map(|n| n.name.as_str()).collect();
    let current = map.nvcs.iter().map(|n| (n.opposite(&map.map_id).to_owned(), false));
    let nearby = grid_neighbours(&map.map_id).into_iter().filter(|_| options.create_nvcs).map(|m| (m, true));
    for (other, new) in current.chain(nearby) {
        if other == map.map_id || plan.neighbours.contains(&other) {
            continue;
        }
        let name = nvc_name(&map.map_id, &other);
        if new && existing.contains(name.as_str()) {
            continue;
        }
        let Some(offset) = tile_offset(&map.map_id, &other) else { continue };
        let Some(other_map) = neighbour(&other) else { continue };
        plan.neighbours.push(other);
        all.extend(meshes(other_map, set, offset));
        if new {
            new_pairs.insert((name[..12].to_owned(), name[13..].to_owned()));
        }
    }
    let placed: HashMap<_, _> = all.iter().map(|m| ((m.map_id, m.name_id), m)).collect();
    let scope = |p: &Pair| {
        options
            .only_name_id
            .is_none_or(|id| (p.map_a == map.map_id && p.name_a == id) || (p.map_b == map.map_id && p.name_b == id))
    };
    let stored = stored(map);
    let mut kept = Vec::new();
    for item in &stored {
        let p = &item.pair;
        let a = placed.get(&(p.map_a.as_str(), p.name_a));
        let b = placed.get(&(p.map_b.as_str(), p.name_b));
        if let (Some(a), Some(b)) = (a, b) {
            if scope(p) {
                plan.checked += 1;
                let d = if !fits(a, p.face_a, p.edge_a) || !fits(b, p.face_b, p.edge_b) {
                    f32::MAX
                } else {
                    gap(a, p.edge_a, b, p.edge_b)?
                };
                if d > BROKEN_GAP {
                    plan.broken.push((item.clone(), d));
                    continue;
                }
            }
        }
        kept.push(item);
    }
    let nva_keys: HashSet<_> = kept.iter().filter(|s| s.nvc.is_none()).map(|s| s.pair.keys()).collect();
    let mut connected = HashSet::new();
    let mut pairs = HashSet::new();
    for item in kept {
        let p = &item.pair;
        let (a, b) = p.keys();
        if item.nvc.is_none()
            && !nva_keys.contains(&(b, a))
            && placed.contains_key(&(a.0, a.1))
            && placed.contains_key(&(b.0, b.1))
            && scope(p)
        {
            plan.added.push(p.reversed());
            plan.missing_reverse += 1;
        }
        connected.extend([a, b]);
        pairs.extend([(a, b), (b, a)]);
    }
    let nvc_pairs: HashSet<_> = map
        .nvcs
        .iter()
        .map(|n| (n.map_a(), n.map_b()))
        .chain(new_pairs.iter().map(|(a, b)| (a.as_str(), b.as_str())))
        .collect();
    for pair in find(&all, &options.parameters, |x, y| x.map_id == map.map_id || y.map_id == map.map_id)? {
        let (a, b) = pair.keys();
        if pairs.contains(&(a, b)) || !scope(&pair) {
            continue;
        }
        if options.open_edges_only && (connected.contains(&a) || connected.contains(&b)) {
            continue;
        }
        if a.0 != b.0 && !nvc_pairs.contains(&(a.0, b.0)) {
            continue;
        }
        plan.added.push(pair);
    }
    for (a, b) in new_pairs {
        if plan.added.iter().any(|p| p.map_a == a && p.map_b == b) {
            plan.new_nvcs.push(format!("{a}_{b}"))
        }
    }
    Ok(plan)
}

fn insert(connectors: &mut Vec<Connector>, pair: &Pair) {
    let key = (pair.name_a as u32, pair.name_b as u32);
    let key_of = |c: &Connector| (c.main_name_id as u32, c.target_name_id as u32);
    let i = connectors.iter().position(|c| key_of(c) == key).unwrap_or_else(|| {
        let at = connectors.iter().position(|c| key_of(c) > key).unwrap_or(connectors.len());
        connectors
            .insert(at, Connector { main_name_id: pair.name_a, target_name_id: pair.name_b, ..Default::default() });
        at
    });
    connectors[i].nav_mesh_connections.push(NavMeshConnection {
        face_index: pair.face_a,
        edge_index: pair.edge_a,
        opposite_face_index: pair.face_b,
        opposite_edge_index: pair.edge_b,
    });
}

/// Apply to the same map used for planning, after appending any new NVCs. Remove in reverse order to retain
/// the original indices. A stale index is never used to remove a different connection.
pub fn apply(map: &mut NavigationMap, plan: &Plan, remove_broken: bool, add_new: bool) -> RemapResult {
    let mut result = RemapResult::default();
    if map.map_id != plan.map_id {
        return result;
    }
    if remove_broken {
        for (item, _) in plan.broken.iter().rev() {
            let connectors = match item.nvc {
                None => map.nva.connectors.as_mut().map(|s| &mut s.entries),
                Some(i) => map.nvcs.get_mut(i).map(|f| &mut f.nvc.connectors),
            };
            let Some(c) = connectors.and_then(|list| list.get_mut(item.connector)) else { continue };
            let p = &item.pair;
            let Some(record) = c.nav_mesh_connections.get(item.index) else { continue };
            if c.main_name_id != p.name_a
                || c.target_name_id != p.name_b
                || (record.face_index, record.edge_index, record.opposite_face_index, record.opposite_edge_index)
                    != (p.face_a, p.edge_a, p.face_b, p.edge_b)
            {
                continue;
            }
            c.nav_mesh_connections.remove(item.index);
            if let Some(i) = item.nvc {
                result.nvcs_changed.insert(i);
            } else {
                result.is_nva_changed = true
            }
            result.dropped += 1;
        }
        let keep = |c: &Connector| !c.nav_mesh_connections.is_empty() || !c.graph_connections.is_empty();
        if let Some(section) = &mut map.nva.connectors {
            let count = section.entries.len();
            section.entries.retain(keep);
            result.is_nva_changed |= count != section.entries.len();
        }
        for &i in &result.nvcs_changed {
            map.nvcs[i].nvc.connectors.retain(keep)
        }
    }
    if add_new {
        for p in &plan.added {
            if p.map_a == p.map_b {
                insert(&mut map.nva.connectors.get_or_insert_with(|| Section::new(1)).entries, p);
                result.is_nva_changed = true;
            } else {
                let Some(i) = map.nvcs.iter().position(|f| f.map_a() == p.map_a && f.map_b() == p.map_b) else {
                    continue;
                };
                insert(&mut map.nvcs[i].nvc.connectors, p);
                result.nvcs_changed.insert(i);
            }
            result.changed += 1;
        }
    }
    result
}
