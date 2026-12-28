//! Joins a map's navmeshes again: which connections no longer fit, which open edges fit each other, and the changes to the
//! NVA and NVC files.
//!
//! A connection within the map is in the NVA in both directions. One between two maps is in their NVC file once, from the
//! first map of its name to the second.

use std::collections::{HashMap, HashSet};

use sb_io::{Result, Vector3};
use sb_nav::nva::{Connector, NavMeshConnection};
use sb_nav::Nvc;

use super::{find, gap, StitchEnd, StitchMesh, StitchParameters};
use crate::nav_model::map::entries_mut;
use crate::nav_model::mesh::edges_of;
use crate::nav_model::profile::is_open_world;
use crate::nav_model::{
    entry_placement, map_uid, packed_map_id, NavigationMap, NavmeshSet, NvcFile, RemapResult, NO_FACE,
};
use crate::nav_rules::validator::Neighbours;

/// A connection whose edges are further apart than this, in metres, doesn't fit any more.
pub const BROKEN_GAP: f32 = 5.0;

/// A connection of the map's files, by where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredConnection {
    /// The NVC file it is in, by position in [`NavigationMap::nvcs`]; `None` for the NVA
    pub nvc: Option<usize>,
    pub connector: usize,
    pub position: usize,
    pub map_a: String,
    pub main_name_id: i32,
    pub map_b: String,
    pub target_name_id: i32,
    pub connection: NavMeshConnection,
}

impl StoredConnection {
    fn ends(&self) -> [StitchEnd<&str>; 2] {
        let c = &self.connection;
        [
            StitchEnd { map: &self.map_a, name_id: self.main_name_id, face: c.face_index, edge: c.edge_index },
            StitchEnd {
                map: &self.map_b,
                name_id: self.target_name_id,
                face: c.opposite_face_index,
                edge: c.opposite_edge_index,
            },
        ]
    }
}

/// What joining a map again would change.
#[derive(Debug, Clone, PartialEq)]
pub struct StitchPlan {
    pub map_id: String,
    pub set: NavmeshSet,
    /// How many connections were looked at
    pub checked: usize,
    /// Those that don't fit any more, with the distance of their edges. [`f32::MAX`] if an edge isn't there or no border
    pub broken: Vec<(StoredConnection, f32)>,
    /// New ones, from the first end to the second
    pub added: Vec<[StitchEnd<String>; 2]>,
    /// How many of the new ones are the way back of one that is there
    pub missing_reverse: usize,
    /// The other maps that were looked at
    pub neighbours: Vec<String>,
    /// NVC files that new connections need and that aren't there yet
    pub new_nvcs: Vec<String>,
}

impl StitchPlan {
    /// How many new connections are within the map, and how many across two.
    pub fn added_counts(&self) -> [usize; 2] {
        let across = self.added.iter().filter(|[a, b]| a.map != b.map).count();
        [self.added.len() - across, across]
    }

    pub fn is_empty(&self) -> bool {
        self.broken.is_empty() && self.added.is_empty()
    }
}

/// What to look for.
#[derive(Debug, Clone, Copy)]
pub struct StitchRequest {
    pub set: NavmeshSet,
    pub parameters: StitchParameters,
    /// Only the connections of the navmesh with this NameID
    pub only: Option<i32>,
    /// Leaves out edges that have a connection already
    pub is_open_edges_only: bool,
    /// Also joins tiles next to the map without an NVC file for both
    pub creates_nvcs: bool,
}

impl StitchRequest {
    pub fn new(set: NavmeshSet) -> Self {
        let parameters = StitchParameters::default();
        Self { set, parameters, only: None, is_open_edges_only: true, creates_nvcs: false }
    }
}

/// How far a tile of the open world is from another, for tiles of any size. `None` for maps that aren't in one world.
pub fn tile_offset(from: &str, to: &str) -> Option<Vector3> {
    fn origin(map: &str) -> Option<(&str, Vector3)> {
        let (x, z): (i32, i32) = (map.get(4..6)?.parse().ok()?, map.get(7..9)?.parse().ok()?);
        let (tiles, centre) = match map.as_bytes().get(11)? {
            b'1' => (2, 128.0),
            b'2' => (4, 384.0),
            _ => (1, 0.0),
        };
        let at = Vector3::new((x * tiles * 256) as f32, 0.0, (z * tiles * 256) as f32);
        is_open_world(map).then_some((&map[..3], at + Vector3::new(centre, 0.0, centre)))
    }
    let ((world, from), (other_world, to)) = (origin(from)?, origin(to)?);
    (world == other_world).then(|| to - from)
}

/// The navmeshes of a set in their places, moved by an offset.
pub fn meshes(map: &NavigationMap, set: NavmeshSet, offset: Vector3) -> Vec<StitchMesh<'_>> {
    let entries = map.entries_of(set).filter(|(_, entry)| entry.unk4c != 1);
    let mesh = entries.filter_map(|(_, entry)| {
        let mesh = map.mesh_of(entry).filter(|mesh| !mesh.faces.is_empty())?;
        let turn = entry_placement(entry);
        let offset = if turn.is_some() { offset } else { entry.position + offset };
        Some(StitchMesh { map_id: &map.map_id, name_id: entry.name_id, mesh, turn, offset })
    });
    mesh.collect()
}

/// All connections of a map's files.
pub fn stored(map: &NavigationMap) -> Vec<StoredConnection> {
    let mut result = Vec::new();
    let mut add = |nvc: Option<usize>, [a, b]: [&str; 2], connectors: &[Connector]| {
        for (c, connector) in connectors.iter().enumerate() {
            result.extend(connector.nav_mesh_connections.iter().enumerate().map(|(position, connection)| {
                StoredConnection {
                    nvc,
                    connector: c,
                    position,
                    map_a: a.to_owned(),
                    main_name_id: connector.main_name_id,
                    map_b: b.to_owned(),
                    target_name_id: connector.target_name_id,
                    connection: connection.clone(),
                }
            }));
        }
    };
    add(None, [&map.map_id; 2], map.connectors());
    for (i, nvc) in map.nvcs.iter().enumerate() {
        add(Some(i), [nvc.map_a(), nvc.map_b()], &nvc.nvc.connectors);
    }
    result
}

/// The tiles around a tile of the open world, whether they exist or not.
pub fn grid_neighbours(map_id: &str) -> Vec<String> {
    let parts = (packed_map_id(map_id).filter(|_| is_open_world(map_id)))
        .and_then(|_| Some((map_id.get(4..6)?.parse::<i32>().ok()?, map_id.get(7..9)?.parse::<i32>().ok()?)));
    let Some((x, z)) = parts else { return Vec::new() };
    let mut result = Vec::new();
    for dx in -1..=1 {
        for dz in -1..=1 {
            let (x, z) = (x + dx, z + dz);
            if (dx, dz) != (0, 0) && (0..=99).contains(&x) && (0..=99).contains(&z) {
                result.push(format!("{}{x:02}_{z:02}{}", &map_id[..4], &map_id[9..]));
            }
        }
    }
    result
}

/// The name of the NVC file of two maps, that with the smaller packed ID first.
pub fn nvc_name(a: &str, b: &str) -> String {
    if packed_map_id(a).unwrap_or(0) <= packed_map_id(b).unwrap_or(0) {
        format!("{a}_{b}")
    } else {
        format!("{b}_{a}")
    }
}

/// An empty NVC file for two maps.
pub fn new_nvc(name: &str, a: &NavigationMap, b: &NavigationMap) -> NvcFile {
    let mut file = NvcFile {
        name: name.to_owned(),
        nvc: Nvc { version: 3, map_uid: 0, opposite_map_uid: 0, connectors: Vec::new() },
    };
    let (first, second) = if file.map_a() == a.map_id { (a, b) } else { (b, a) };
    file.nvc.map_uid = map_uid(&first.nva).unwrap_or(0);
    file.nvc.opposite_map_uid = map_uid(&second.nva).unwrap_or(0);
    file
}

/// Works out how to join a map's navmeshes again. `neighbours` finds the other maps that are open.
pub fn plan(map: &NavigationMap, neighbours: &Neighbours, request: &StitchRequest) -> Result<StitchPlan> {
    let set = request.set;
    let mut plan = StitchPlan {
        map_id: map.map_id.clone(),
        set,
        checked: 0,
        broken: Vec::new(),
        added: Vec::new(),
        missing_reverse: 0,
        neighbours: Vec::new(),
        new_nvcs: Vec::new(),
    };
    let mut all = meshes(map, set, Vector3::ZERO);
    let mut join = |plan: &mut StitchPlan, other: &str| {
        let is_known = other == map.map_id || plan.neighbours.iter().any(|known| known == other);
        let offset = tile_offset(&map.map_id, other).filter(|_| !is_known);
        let found = offset.and_then(|offset| Some((neighbours(other)?, offset)));
        if let Some((other_map, offset)) = found {
            plan.neighbours.push(other.to_owned());
            all.extend(meshes(other_map, set, offset));
        }
        found.is_some()
    };
    for nvc in &map.nvcs {
        join(&mut plan, nvc.opposite(&map.map_id));
    }
    let mut new_nvcs = Vec::new();
    if request.creates_nvcs {
        for other in grid_neighbours(&map.map_id) {
            let name = nvc_name(&map.map_id, &other);
            if !map.nvcs.iter().any(|nvc| nvc.name == name) && join(&mut plan, &other) {
                new_nvcs.push(name);
            }
        }
    }

    let mut placed = HashMap::new();
    for mesh in &all {
        placed.insert((mesh.map_id, mesh.name_id), mesh);
    }
    let is_in_scope = |ends: &[StitchEnd<&str>; 2]| {
        request.only.is_none_or(|only| ends.iter().any(|end| end.map == map.map_id && end.name_id == only))
    };
    let mesh_of = |end: &StitchEnd<&str>| placed.get(&(end.map, end.name_id)).copied();

    let stored = stored(map);
    let mut kept = Vec::new();
    for connection in &stored {
        let ends = connection.ends();
        // Only those of this set, with both navmeshes there
        if let (Some(a), Some(b), true) = (mesh_of(&ends[0]), mesh_of(&ends[1]), is_in_scope(&ends)) {
            plan.checked += 1;
            let gap = if is_border(a, &ends[0]) && is_border(b, &ends[1]) {
                gap(a, ends[0].edge, b, ends[1].edge)
            } else {
                f32::MAX
            };
            if gap > BROKEN_GAP {
                plan.broken.push((connection.clone(), gap));
                continue;
            }
        }
        kept.push((connection.nvc, ends));
    }

    // A kept one in the NVA without its way back gets it
    let edges = |[a, b]: &[StitchEnd<&str>; 2]| [(a.name_id, a.edge), (b.name_id, b.edge)];
    let in_map = || kept.iter().filter(|(nvc, _)| nvc.is_none()).map(|(_, ends)| ends);
    let there: HashSet<_> = in_map().map(edges).collect();
    let owned = |end: &StitchEnd<&str>| StitchEnd {
        map: end.map.to_owned(),
        name_id: end.name_id,
        face: end.face,
        edge: end.edge,
    };
    for ends in in_map() {
        let [a, b] = edges(ends);
        if !there.contains(&[b, a]) && ends.iter().all(|end| mesh_of(end).is_some()) && is_in_scope(ends) {
            plan.added.push([owned(&ends[1]), owned(&ends[0])]);
            plan.missing_reverse += 1;
        }
    }

    // The edges of a broken connection are free again, unless another one has them too
    let key = |end: &StitchEnd<&str>| (end.map.to_owned(), end.name_id, end.edge);
    let mut used = HashSet::new();
    let mut pairs = HashSet::new();
    for (_, [a, b]) in &kept {
        let (a, b) = (key(a), key(b));
        used.extend([a.clone(), b.clone()]);
        pairs.extend([(a.clone(), b.clone()), (b, a)]);
    }
    let has_file = |a: &str, b: &str| {
        map.nvcs.iter().any(|nvc| nvc.map_a() == a && nvc.map_b() == b)
            || new_nvcs.iter().any(|name| name.strip_prefix(a).and_then(|rest| rest.strip_prefix('_')) == Some(b))
    };
    let filter = |a: &StitchMesh, b: &StitchMesh| a.map_id == map.map_id || b.map_id == map.map_id;
    for ends in find(&all, &request.parameters, filter)? {
        let [a, b] = [key(&ends[0]), key(&ends[1])];
        let is_taken = request.is_open_edges_only && (used.contains(&a) || used.contains(&b));
        let is_wanted = !is_taken && !pairs.contains(&(a, b)) && is_in_scope(&ends);
        // Across maps only the way that the file has
        if is_wanted && (ends[0].map == ends[1].map || has_file(ends[0].map, ends[1].map)) {
            plan.added.push([owned(&ends[0]), owned(&ends[1])]);
        }
    }
    let is_needed = |name: &String| plan.added.iter().any(|[a, b]| *name == format!("{}_{}", a.map, b.map));
    plan.new_nvcs = new_nvcs.into_iter().filter(is_needed).collect();
    Ok(plan)
}

/// Whether an end is an edge of its face that leads nowhere in its own navmesh.
fn is_border(mesh: &StitchMesh, end: &StitchEnd<&str>) -> bool {
    let face = usize::try_from(end.face).ok().and_then(|face| mesh.mesh.faces.get(face));
    let edge = usize::try_from(end.edge).ok().and_then(|edge| mesh.mesh.edges.get(edge));
    face.is_some_and(|face| edges_of(face).contains(&end.edge))
        && edge.is_some_and(|edge| edge.opposite_face == NO_FACE)
}

/// Makes the changes of a plan, on the map as it was planned for. New NVC files must be in the map before: a connection
/// without its file is left out.
pub fn apply(map: &mut NavigationMap, plan: &StitchPlan, removes_broken: bool, adds_new: bool) -> RemapResult {
    let mut result = RemapResult::default();
    if removes_broken {
        // The last first, so that the others stay where they are
        for (broken, _) in plan.broken.iter().rev() {
            let connectors = match broken.nvc {
                None => entries_mut(&mut map.nva.connectors),
                Some(i) => map.nvcs.get_mut(i).map_or(&mut [][..], |nvc| &mut nvc.nvc.connectors),
            };
            let connections = connectors.get_mut(broken.connector).map(|connector| &mut connector.nav_mesh_connections);
            if let Some(connections) = connections.filter(|list| list.get(broken.position) == Some(&broken.connection))
            {
                connections.remove(broken.position);
                match broken.nvc {
                    None => result.is_nva_changed = true,
                    Some(nvc) => _ = result.nvcs_changed.insert(nvc),
                }
            }
            result.dropped += 1;
        }
        let is_used = |connector: &Connector| {
            !connector.nav_mesh_connections.is_empty() || !connector.graph_connections.is_empty()
        };
        if let Some(section) = &mut map.nva.connectors {
            let count = section.entries.len();
            section.entries.retain(is_used);
            result.is_nva_changed |= section.entries.len() < count;
        }
        for &nvc in &result.nvcs_changed {
            map.nvcs[nvc].nvc.connectors.retain(is_used);
        }
    }
    if adds_new {
        for [a, b] in &plan.added {
            let connectors = if a.map == b.map {
                let Some(section) = &mut map.nva.connectors else { continue };
                result.is_nva_changed = true;
                &mut section.entries
            } else {
                let file =
                    map.nvcs.iter_mut().enumerate().find(|(_, nvc)| nvc.map_a() == a.map && nvc.map_b() == b.map);
                let Some((i, file)) = file else { continue };
                result.nvcs_changed.insert(i);
                &mut file.nvc.connectors
            };
            connector_of(connectors, a.name_id, b.name_id).nav_mesh_connections.push(NavMeshConnection {
                face_index: a.face,
                edge_index: a.edge,
                opposite_face_index: b.face,
                opposite_edge_index: b.edge,
            });
            result.changed += 1;
        }
    }
    result
}

/// The connector of two navmeshes, or a new one where the game's order of NameIDs has it.
fn connector_of(connectors: &mut Vec<Connector>, main: i32, target: i32) -> &mut Connector {
    let key = |connector: &Connector| (connector.main_name_id as u32, connector.target_name_id as u32);
    let wanted = (main as u32, target as u32);
    let at = connectors.iter().position(|connector| key(connector) == wanted).unwrap_or_else(|| {
        let at = connectors.iter().position(|connector| key(connector) > wanted).unwrap_or(connectors.len());
        connectors.insert(at, Connector { main_name_id: main, target_name_id: target, ..Connector::default() });
        at
    });
    &mut connectors[at]
}
