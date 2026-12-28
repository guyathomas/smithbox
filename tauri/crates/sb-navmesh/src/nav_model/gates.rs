//! The gates of the NVA: the points where the graph between navmeshes passes from one to the next.
//!
//! What the game's files do:
//!
//! - A gate is a point shared by two navmeshes of one map. A paired gate has exactly its partner's position, and names the
//!   partner's navmesh (by position in the list) and the partner.
//! - It sits on a connection edge, at the middle of the overlap of that edge and the neighbour's edge it is joined to.
//! - Most neighbours get one gate; long or broken-up borders get more.
//! - There are at most 16 per navmesh. A gate whose target is full has no partner (-1).
//! - Its costs are 16 unsigned 16-bit numbers, in cm of walking distance to each of its own navmesh's gates: 0 to itself,
//!   0xFFFF (-1) when unreachable, and -1 past the owner's gates. The table is symmetric.
//!
//! Gate positions are in map space, and meshes in their navmesh's own. Every function that needs both takes a [`Placement`],
//! which places a navmesh's mesh in map space.

use std::collections::BTreeSet;

use indexmap::IndexMap;
use sb_hkgeom::nav::{edge_flags, NavMesh};
use sb_io::{Matrix4x4, Result, Vector3};
use sb_nav::nva::{GateNode, Navmesh};

use super::edit::remove_gate;
use super::mesh::{edge, edges_of, user_edges_of};
use super::queue::PriorityQueue;
use super::{
    compare_floats, distinct, max, min, EditError, EditResult, NavGameProfile, NavMeshExt, NavigationMap, Placement,
};

/// The most gates a navmesh can have where its gates' cost lists have 16 entries.
pub const MAX_GATES: usize = 16;

/// The cost of an unreachable gate.
pub const UNREACHABLE: i16 = -1;

/// Connection edges within this distance are one run, which gets one gate.
pub const DEFAULT_RUN_JOIN: f32 = 5.0;

const NOT_CONNECTED: EditError = EditError::Refused("MAP_Navigation_Gates_Error_Not_Connected");

/// How a gate stands with its partner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateStatus {
    /// Its partner points back at it.
    Paired,
    /// No partner, because the target navmesh has 16 gates, as with all of the game's unpaired gates.
    UnpairedFull,
    /// No partner although the target has room.
    Unpaired,
    /// Its target or partner doesn't exist, the partner doesn't point back, or the target isn't connected to it.
    Broken,
}

/// What a gate edit did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GateEdit {
    pub added: usize,
    pub removed: usize,
    /// The positions of the navmeshes whose gates changed.
    pub touched: BTreeSet<usize>,
}

/// The gates of every navmesh as they were.
#[derive(Debug, Clone)]
pub struct GateState(Vec<Vec<GateNode>>);

impl GateState {
    pub fn new(map: &NavigationMap) -> Self {
        Self(map.navmeshes().iter().map(|entry| entry.gate_nodes.clone()).collect())
    }

    pub fn restore(&self, map: &mut NavigationMap) {
        for (entry, gates) in map.navmeshes_mut().iter_mut().zip(&self.0) {
            entry.gate_nodes.clone_from(gates);
        }
    }
}

/// Runs an edit. If it fails, every gate is as before.
fn undo_failed<T>(map: &mut NavigationMap, edit: impl FnOnce(&mut NavigationMap) -> Result<T>) -> Result<T> {
    let before = GateState::new(map);
    let result = edit(map);
    if result.is_err() {
        before.restore(map);
    }
    result
}

/// A walking distance in metres as a gate cost.
pub fn encode_cost(metres: f32) -> i16 {
    if !metres.is_finite() || metres < 0.0 {
        return UNREACHABLE;
    }
    let cm = (metres * 100.0).round_ties_even() as i32;
    cm.clamp(0, 0xFFFE) as u16 as i16
}

/// A gate cost in metres, or `None` for unreachable.
pub fn cost_metres(cost: i16) -> Option<f32> {
    (cost != UNREACHABLE).then(|| f32::from(cost as u16) / 100.0)
}

/// The navmesh a gate leads to, if there is one at that position.
fn target_of(map: &NavigationMap, gate: &GateNode) -> Option<usize> {
    usize::try_from(gate.connected_navmesh_index).ok().filter(|&target| target < map.navmeshes().len())
}

/// How a gate of a navmesh stands with its partner. Panics if there is no such gate.
pub fn status(map: &NavigationMap, owner: usize, gate: usize) -> GateStatus {
    let list = map.navmeshes();
    let node = &list[owner].gate_nodes[gate];
    let Some(target) = target_of(map, node).filter(|&target| target != owner) else { return GateStatus::Broken };
    if !are_connected(map, owner, target) {
        return GateStatus::Broken;
    }
    let Ok(partner) = usize::try_from(node.node_sub_id) else {
        let is_full = list[target].gate_nodes.len() >= map.profile.max_gates();
        return if is_full { GateStatus::UnpairedFull } else { GateStatus::Unpaired };
    };
    let points_back = |back: &GateNode| {
        i64::from(back.connected_navmesh_index) == owner as i64 && i64::from(back.node_sub_id) == gate as i64
    };
    if list[target].gate_nodes.get(partner).is_some_and(points_back) {
        GateStatus::Paired
    } else {
        GateStatus::Broken
    }
}

/// The navmesh and index of the partner of a paired gate.
pub fn partner(map: &NavigationMap, owner: usize, gate: usize) -> Option<(usize, usize)> {
    if status(map, owner, gate) != GateStatus::Paired {
        return None;
    }
    let node = &map.navmeshes()[owner].gate_nodes[gate];
    Some((target_of(map, node)?, usize::try_from(node.node_sub_id).ok()?))
}

fn are_connected(map: &NavigationMap, a: usize, b: usize) -> bool {
    let (a, b) = (map.navmeshes()[a].name_id, map.navmeshes()[b].name_id);
    let joins = |c: &sb_nav::nva::Connector| c.main_name_id == a && c.target_name_id == b;
    map.connectors().iter().any(|connector| joins(connector) && !connector.nav_mesh_connections.is_empty())
}

/// The navmeshes of the map that a navmesh is joined to by NVA connectors. Gates never go across maps.
pub fn neighbours(map: &NavigationMap, owner: usize) -> Vec<usize> {
    let name_id = map.navmeshes()[owner].name_id;
    let connectors = map.connectors().iter();
    let own = connectors.filter(|c| c.main_name_id == name_id && !c.nav_mesh_connections.is_empty());
    distinct(own.filter_map(|c| map.find_navmesh(c.target_name_id)).filter(|&target| target != owner))
}

fn closest(p: Vector3, a: Vector3, b: Vector3) -> Vector3 {
    let ab = b - a;
    let d = ab.length_squared();
    let t = if d < 1e-12 { 0.0 } else { ((p - a).dot(ab) / d).clamp(0.0, 1.0) };
    a + ab * t
}

fn segment_distance(p: Vector3, a: Vector3, b: Vector3) -> f32 {
    p.distance(closest(p, a, b))
}

/// One connection from a navmesh to a neighbour, in map space: the owner's edge, and its overlap with the neighbour's.
struct Joint {
    a: Vector3,
    b: Vector3,
    overlap_middle: Vector3,
    overlap_length: f32,
}

fn joints(map: &NavigationMap, owner: usize, target: usize, to_map: &Placement) -> Result<Vec<Joint>> {
    let (owner, owner_entry) = (owner, &map.navmeshes()[owner]);
    let target_entry = &map.navmeshes()[target];
    let Some(mesh) = map.mesh_of(owner_entry) else { return Ok(Vec::new()) };
    let target_mesh = map.mesh_of(target_entry);
    let (world, target_world) = (to_map(owner, owner_entry), to_map(target, target_entry));

    let ends = |mesh: &NavMesh, index: i32, world: &Matrix4x4| -> Result<Option<(Vector3, Vector3)>> {
        let Some(edge) = usize::try_from(index).ok().and_then(|i| mesh.edges.get(i)) else { return Ok(None) };
        Ok(Some((mesh.vertex(edge.a)?.transform(world), mesh.vertex(edge.b)?.transform(world))))
    };

    let mut joints = Vec::new();
    let connectors = map.connectors().iter();
    let own = connectors.filter(|c| c.main_name_id == owner_entry.name_id && c.target_name_id == target_entry.name_id);
    for connection in own.flat_map(|connector| &connector.nav_mesh_connections) {
        let Some((a, b)) = ends(mesh, connection.edge_index, &world)? else { continue };
        let mut joint = Joint { a, b, overlap_middle: (a + b) / 2.0, overlap_length: a.distance(b) };

        // The part of the owner's edge that the neighbour's edge lies along
        if let Some(target_mesh) = target_mesh.filter(|_| joint.overlap_length > 1e-5) {
            if let Some((c, d)) = ends(target_mesh, connection.opposite_edge_index, &target_world)? {
                let ab = b - a;
                let length_squared = ab.length_squared();
                let along = |p: Vector3| ((p - a).dot(ab) / length_squared).clamp(0.0, 1.0);
                let (t0, t1) = (along(c), along(d));
                let (low, high) = (min(t0, t1), max(t0, t1));
                joint.overlap_middle = a + ab * ((low + high) / 2.0);
                joint.overlap_length = (high - low) * length_squared.sqrt();
            }
        }
        joints.push(joint);
    }
    Ok(joints)
}

/// Where the gates between two navmeshes go, in map space: the connections are joined into runs whose edges come within the
/// join distance, and each run gets a gate at the middle of the overlap of its longest connection.
fn sites(map: &NavigationMap, owner: usize, target: usize, to_map: &Placement, join: f32) -> Result<Vec<Vector3>> {
    let joints = joints(map, owner, target, to_map)?;
    let mut parent = Vec::from_iter(0..joints.len());
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for (i, p) in joints.iter().enumerate() {
        for (j, q) in joints.iter().enumerate().skip(i + 1) {
            let distances = [
                segment_distance(p.a, q.a, q.b),
                segment_distance(p.b, q.a, q.b),
                segment_distance(q.a, p.a, p.b),
                segment_distance(q.b, p.a, p.b),
            ];
            if distances.into_iter().fold(f32::INFINITY, min) < join {
                let (i, j) = (find(&mut parent, i), find(&mut parent, j));
                parent[i] = j;
            }
        }
    }

    // The longest connection of each run, in the order the runs begin
    let mut longest = IndexMap::<usize, &Joint>::new();
    for (i, joint) in joints.iter().enumerate() {
        let best = longest.entry(find(&mut parent, i)).or_insert(joint);
        if compare_floats(joint.overlap_length, best.overlap_length).is_gt() {
            *best = joint;
        }
    }
    Ok(longest.values().map(|joint| joint.overlap_middle).collect())
}

/// The point on the owner's connection edges to the target nearest a point, in map space, or `None` if it has none.
fn snap(
    map: &NavigationMap,
    owner: usize,
    target: usize,
    point: Vector3,
    to_map: &Placement,
) -> Result<Option<Vector3>> {
    let points = joints(map, owner, target, to_map)?.into_iter().map(|joint| closest(point, joint.a, joint.b));
    Ok(points.min_by(|a, b| compare_floats(a.distance(point), b.distance(point))))
}

/// The walking distances in metres from each point to each other over a navmesh's faces, all in map space; infinity where
/// there is no walk. The walk goes from edge middle to edge middle (blocked edges are skipped, other user edges are taken),
/// so it is a little longer than the game's.
fn walking_distances(mesh: Option<&NavMesh>, to_map: &Matrix4x4, points: &[Vector3]) -> Result<Vec<Vec<f32>>> {
    let mut result = vec![vec![f32::INFINITY; points.len()]; points.len()];
    (0..points.len()).for_each(|i| result[i][i] = 0.0);
    let mesh = mesh.filter(|mesh| !mesh.faces.is_empty());
    let (Some(mesh), Some(to_mesh)) = (mesh, to_map.invert()) else { return Ok(result) };

    // In the mesh's own space, which keeps distances
    let points: Vec<_> = points.iter().map(|point| point.transform(&to_mesh)).collect();
    let faces: Vec<_> = points.iter().map(|&point| face_of_point(mesh, point)).collect::<Result<_>>()?;
    let centres: Vec<_> = (0..mesh.faces.len()).map(|face| mesh.face_centre(face)).collect::<Result<_>>()?;

    for (i, row) in result.iter_mut().enumerate() {
        let Some(start) = faces[i] else { continue };
        let mut walk = Walk {
            mesh,
            points: &points,
            faces: &faces,
            centres: &centres,
            distances: row,
            crossed: vec![Crossing::default(); mesh.edges.len()],
            queue: PriorityQueue::new(),
        };
        walk.leave(start, points[i], 0.0)?;
        while let Some((k, distance)) = walk.queue.pop() {
            let Crossing { shortest, face, point } = walk.crossed[k];
            if distance <= shortest {
                walk.leave(face, point, distance)?;
            }
        }
    }

    // The game's tables are symmetric; the walk can differ by direction through one-way links
    for i in 0..result.len() {
        for j in i + 1..result.len() {
            let distance = min(result[i][j], result[j][i]);
            (result[i][j], result[j][i]) = (distance, distance);
        }
    }
    Ok(result)
}

/// The face whose edges come nearest a point: a gate sits on a boundary edge of it.
fn face_of_point(mesh: &NavMesh, point: Vector3) -> Result<Option<usize>> {
    let (mut best, mut best_distance) = (None, f32::MAX);
    for (f, face) in mesh.faces.iter().enumerate() {
        for k in edges_of(face) {
            let edge = edge(mesh, k)?;
            let distance = segment_distance(point, mesh.vertex(edge.a)?, mesh.vertex(edge.b)?);
            if distance < best_distance {
                (best, best_distance) = (Some(f), distance);
            }
        }
    }
    Ok(best)
}

/// The state of a walk from one gate over a navmesh.
struct Walk<'a> {
    mesh: &'a NavMesh,
    points: &'a [Vector3],
    /// The face of each point.
    faces: &'a [Option<usize>],
    centres: &'a [Vector3],
    /// To each point.
    distances: &'a mut [f32],
    /// By edge.
    crossed: Vec<Crossing>,
    queue: PriorityQueue<usize>,
}

/// The shortest walk over an edge, and the face and point it is at then.
#[derive(Clone, Copy)]
struct Crossing {
    shortest: f32,
    face: usize,
    point: Vector3,
}

impl Default for Crossing {
    fn default() -> Self {
        Self { shortest: f32::INFINITY, face: 0, point: Vector3::ZERO }
    }
}

impl Walk<'_> {
    /// Goes on from a point in a face to the gates in it and over its edges.
    fn leave(&mut self, face: usize, from: Vector3, walked: f32) -> Result<()> {
        for ((distance, &point), &at) in self.distances.iter_mut().zip(self.points).zip(self.faces) {
            if at == Some(face) {
                *distance = min(*distance, walked + from.distance(point));
            }
        }
        let mesh = self.mesh;
        let face = &mesh.faces[face];
        let user_edges = if face.num_user_edges > 0 { user_edges_of(face) } else { 0..0 };
        for (k, is_user) in edges_of(face).map(|k| (k, false)).chain(user_edges.map(|k| (k, true))) {
            let edge = edge(mesh, k)?;
            if edge.flags & edge_flags::BLOCKED != 0 {
                continue;
            }
            let Some(other) = mesh.opposite_face(edge.opposite_face) else { continue };
            let middle = (mesh.vertex(edge.a)? + mesh.vertex(edge.b)?) / 2.0;
            // A user edge lands in the middle of its target face; an inner edge is crossed at its middle
            let point = if is_user { self.centres[other] } else { middle };
            let jump = if is_user { middle.distance(point) } else { 0.0 };
            let walked = walked + from.distance(middle) + jump;
            let crossing = &mut self.crossed[k as usize];
            if walked < crossing.shortest {
                *crossing = Crossing { shortest: walked, face: other, point };
                self.queue.push(k as usize, walked);
            }
        }
        Ok(())
    }
}

/// The costs of a navmesh's gates as they were before an edit, and which of them each gate is that it has now.
struct KeptCosts {
    costs: Vec<Vec<i16>>,
    /// `None` for a gate that is new or has moved. Gates past the end are new too.
    origins: Vec<Option<usize>>,
}

impl KeptCosts {
    fn new(owner: &Navmesh) -> Self {
        let count = owner.gate_nodes.len();
        let row = |gate: &GateNode| gate.neighbour_gate_node_costs.iter().copied().take(count).collect();
        Self { costs: owner.gate_nodes.iter().map(row).collect(), origins: (0..count).map(Some).collect() }
    }

    fn get(&self, from: usize, to: usize) -> Option<i16> {
        let origin = |gate: usize| *self.origins.get(gate)?;
        self.costs[origin(from)?].get(origin(to)?).copied()
    }
}

/// Writes a navmesh's cost table: 0 from each gate to itself, and -1 past its gates. Costs that were kept stay, and the
/// others are walked.
fn refresh_costs(map: &mut NavigationMap, owner: usize, to_map: &Placement, kept: Option<&KeptCosts>) -> Result<()> {
    let entry = &map.navmeshes()[owner];
    let count = entry.gate_nodes.len();
    let kept = |i, j| kept.and_then(|kept| kept.get(i, j));
    // AC6 stores no costs between gates
    let stores = map.profile.stores_gate_costs;
    let is_missing = |i: usize| (0..count).any(|j| i != j && kept(i, j).is_none());
    let walked = if stores && (0..count).any(is_missing) {
        let points: Vec<_> = entry.gate_nodes.iter().map(|gate| gate.position).collect();
        walking_distances(map.mesh_of(entry), &to_map(owner, entry), &points)?
    } else {
        Vec::new()
    };

    let slots = map.profile.gate_cost_slots(count);
    let cost = |i: usize, j: usize| match kept(i, j) {
        _ if i == j => 0,
        _ if j >= count || !stores => UNREACHABLE,
        Some(cost) => cost,
        None => encode_cost(walked[i][j]),
    };
    let table: Vec<Vec<_>> = (0..count).map(|i| (0..slots).map(|j| cost(i, j)).collect()).collect();
    for (gate, costs) in map.navmeshes_mut()[owner].gate_nodes.iter_mut().zip(table) {
        gate.neighbour_gate_node_costs = costs;
    }
    Ok(())
}

/// Walks every cost of a navmesh's gates again, e.g. after its faces moved.
pub fn recompute_costs(map: &mut NavigationMap, owner: usize, to_map: &Placement) -> Result<()> {
    refresh_costs(map, owner, to_map, None)
}

/// Sets the cost between two gates of a navmesh, both ways. Without a slot for either gate in the cost lists, it does
/// nothing.
pub fn set_cost(map: &mut NavigationMap, owner: usize, a: usize, b: usize, cost: i16) {
    let profile = map.profile;
    let owner = &mut map.navmeshes_mut()[owner];
    let count = owner.gate_nodes.len();
    let slots = profile.gate_cost_slots(count);
    let has_slot = |owner: &Navmesh, from: usize, to: usize| {
        to < slots.max(owner.gate_nodes[from].neighbour_gate_node_costs.len())
    };
    if a == b || a.max(b) >= count || !has_slot(owner, a, b) || !has_slot(owner, b, a) {
        return;
    }
    for (from, to) in [(a, b), (b, a)] {
        let gate = &mut owner.gate_nodes[from];
        pad(gate, slots);
        gate.neighbour_gate_node_costs[to] = cost;
    }
}

fn pad(gate: &mut GateNode, slots: usize) {
    let costs = &mut gate.neighbour_gate_node_costs;
    costs.resize(slots.max(costs.len()), UNREACHABLE);
}

/// Rebuilds the gates between each of the owners and each navmesh of the map it is connected to: the gates the two have to
/// each other go, and each run of connections gets a new pair, or a gate on the side with room when the other is full. The
/// cost tables of every navmesh that changed are written again; costs between gates that stayed are kept.
pub fn rebuild(map: &mut NavigationMap, owners: &[usize], to_map: &Placement, join: f32) -> Result<GateEdit> {
    let mut pairs = Vec::new();
    // Each pair once, from the side earlier in the list
    let pair = |a: usize, b: usize| (a.min(b), a.max(b));
    for &owner in owners {
        pairs.extend(neighbours(map, owner).into_iter().map(|other| pair(owner, other)));
        // Gates to navmeshes it is no longer connected to go too
        let gates = map.navmeshes()[owner].gate_nodes.iter().filter_map(|gate| target_of(map, gate));
        let left = gates.filter(|&target| target != owner && !are_connected(map, owner, target));
        pairs.extend(left.map(|target| pair(owner, target)));
    }
    rebuild_pairs(map, &pairs, to_map, join)
}

/// Rebuilds the gates of some pairs of navmeshes, as [`rebuild`] does.
pub fn rebuild_pairs(
    map: &mut NavigationMap,
    pairs: &[(usize, usize)],
    to_map: &Placement,
    join: f32,
) -> Result<GateEdit> {
    let count = map.navmeshes().len();
    let pairs = distinct(pairs.iter().copied().filter(|&(a, b)| a != b && a.max(b) < count));
    let mut new_gates = Vec::new();
    for &(a, b) in &pairs {
        let is_joined = are_connected(map, a, b);
        new_gates.push(if is_joined { sites(map, a, b, to_map, join)? } else { Vec::new() });
    }

    let mut result = GateEdit::default();
    let mut kept = IndexMap::new();
    for entry in pairs.iter().flat_map(|&(a, b)| [a, b]) {
        kept.entry(entry).or_insert_with(|| KeptCosts::new(&map.navmeshes()[entry]));
    }
    undo_failed(map, |map| {
        let profile = map.profile;
        let list = map.navmeshes_mut();
        for (owner, target) in pairs.iter().flat_map(|&(a, b)| [(a, b), (b, a)]) {
            for gate in (0..list[owner].gate_nodes.len()).rev() {
                if i64::from(list[owner].gate_nodes[gate].connected_navmesh_index) == target as i64 {
                    remove_gate(list, owner, gate, profile);
                    kept[&owner].origins.remove(gate);
                    result.removed += 1;
                }
            }
        }
        for (&(a, b), points) in pairs.iter().zip(new_gates) {
            for point in points {
                result.added += add_pair(list, a, b, point, profile);
            }
        }
        for (&entry, kept) in &kept {
            refresh_costs(map, entry, to_map, Some(kept))?;
            result.touched.insert(entry);
        }
        Ok(result)
    })
}

/// Adds a gate at a point to each side that has room, paired when both do; returns how many were added.
fn add_pair(list: &mut [Navmesh], a: usize, b: usize, point: Vector3, profile: &NavGameProfile) -> usize {
    let has_room = |entry: &Navmesh| entry.gate_nodes.len() < profile.max_gates();
    let sides = [(a, b), (b, a)].map(|(owner, target)| (owner, target, has_room(&list[owner])));
    let mut added = Vec::new();
    for (owner, target, _) in sides.into_iter().filter(|&(.., has_room)| has_room) {
        let mut gate = GateNode { position: point, node_sub_id: -1, ..GateNode::default() };
        gate.connected_navmesh_index = target as i16;
        pad(&mut gate, MAX_GATES);
        added.push((owner, list[owner].gate_nodes.len()));
        list[owner].gate_nodes.push(gate);
    }
    if let [(a, gate_a), (b, gate_b)] = added[..] {
        // The last gate of the other's list, which is its own when a navmesh is joined to itself
        let last = |entry: usize| (list[entry].gate_nodes.len() - 1) as i16;
        let (last_a, last_b) = (last(a), last(b));
        list[a].gate_nodes[gate_a].node_sub_id = last_b;
        list[b].gate_nodes[gate_b].node_sub_id = last_a;
    }
    added.len()
}

/// Adds a gate between a navmesh and one it is connected to, at the point of their connection edges nearest a point, or
/// where [`rebuild`] would put one. It is paired when both have room.
pub fn add(
    map: &mut NavigationMap,
    owner: usize,
    target: usize,
    near: Option<Vector3>,
    to_map: &Placement,
) -> EditResult<GateEdit> {
    if !are_connected(map, owner, target) {
        return Err(NOT_CONNECTED);
    }
    if map.navmeshes()[owner].gate_nodes.len() >= map.profile.max_gates() {
        return Err(EditError::Refused("MAP_Navigation_Gates_Error_Full"));
    }
    let point = match near {
        Some(point) => snap(map, owner, target, point, to_map)?,
        None => sites(map, owner, target, to_map, DEFAULT_RUN_JOIN)?.first().copied(),
    };
    let point = point.ok_or(NOT_CONNECTED)?;

    let kept = [owner, target].map(|entry| (entry, KeptCosts::new(&map.navmeshes()[entry])));
    let profile = map.profile;
    let added = undo_failed(map, |map| {
        let added = add_pair(map.navmeshes_mut(), owner, target, point, profile);
        for (entry, kept) in &kept {
            refresh_costs(map, *entry, to_map, Some(kept))?;
        }
        Ok(added)
    })?;
    Ok(GateEdit { added, removed: 0, touched: [owner, target].into() })
}

/// Removes a gate and its partner, with their costs.
pub fn remove(map: &mut NavigationMap, owner: usize, gate: usize) -> GateEdit {
    let mut result = GateEdit::default();
    if gate >= map.navmeshes()[owner].gate_nodes.len() {
        return result;
    }
    let partner = partner(map, owner, gate);
    let profile = map.profile;
    for (entry, gate) in std::iter::once((owner, gate)).chain(partner) {
        remove_gate(map.navmeshes_mut(), entry, gate, profile);
        result.removed += 1;
        result.touched.insert(entry);
    }
    result
}

/// Moves a gate, kept on the owner's connection edges to its target, and its partner with it, then walks the costs of the two
/// again.
pub fn move_to(
    map: &mut NavigationMap,
    owner: usize,
    gate: usize,
    point: Vector3,
    to_map: &Placement,
) -> EditResult<GateEdit> {
    let target = target_of(map, &map.navmeshes()[owner].gate_nodes[gate]);
    let target = target.ok_or(EditError::Refused("MAP_Navigation_Gates_Error_Broken"))?;
    let point = snap(map, owner, target, point, to_map)?.ok_or(NOT_CONNECTED)?;
    let gates = std::iter::once((owner, gate)).chain(partner(map, owner, gate));
    let touched = undo_failed(map, |map| {
        gates
            .map(|(entry, gate)| {
                let mut kept = KeptCosts::new(&map.navmeshes()[entry]);
                kept.origins[gate] = None;
                map.navmeshes_mut()[entry].gate_nodes[gate].position = point;
                refresh_costs(map, entry, to_map, Some(&kept))?;
                Ok(entry)
            })
            .collect()
    })?;
    Ok(GateEdit { touched, ..GateEdit::default() })
}

/// The snapped map-space position during a drag. A viewport with a shared snapshot can
/// draw the new position without cloning the NVA or changing the document before release.
pub fn preview_position(
    map: &NavigationMap,
    owner: usize,
    gate: usize,
    point: Vector3,
    to_map: &Placement,
) -> Result<Option<Vector3>> {
    let Some(node) = map.navmeshes().get(owner).and_then(|entry| entry.gate_nodes.get(gate)) else {
        return Ok(None);
    };
    let Some(target) = target_of(map, node) else { return Ok(None) };
    snap(map, owner, target, point, to_map)
}

/// Moves a gate and its partner without their costs, for a drag; [`move_to`] walks them at the end. Returns where the gate
/// went, or `None` if it leads nowhere.
pub fn drag_to(
    map: &mut NavigationMap,
    owner: usize,
    gate: usize,
    point: Vector3,
    to_map: &Placement,
) -> Result<Option<Vector3>> {
    let Some(point) = preview_position(map, owner, gate, point, to_map)? else { return Ok(None) };
    for (entry, gate) in std::iter::once((owner, gate)).chain(partner(map, owner, gate)) {
        map.navmeshes_mut()[entry].gate_nodes[gate].position = point;
    }
    Ok(Some(point))
}
