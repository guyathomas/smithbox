//! The lines and triangles that are drawn over a map to show its navigation data, and finding the face or gate under the
//! cursor. The renderer gives them their colours.

use std::collections::{HashMap, HashSet};

use sb_hkgeom::nav::{edge_flags, NavMesh};
use sb_io::{Matrix4x4, Result, Vector3, Vector4};
use sb_nav::nva::Navmesh;

use super::gates::{self, GateStatus};
use super::mesh::{edge, edges_of, user_edges_of};
use super::{compare_floats, connections, max, min, setups, NavMeshExt, NavigationMap, NavmeshSet, Placement, NO_FACE};

/// The things the overlay can draw, each in a colour of its own; faces in one colour for each face data value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum OverlayLayer {
    /// The faces, filled.
    Faces,
    /// The edges between two faces of the same navmesh.
    InnerEdges,
    /// Boundary edges that no connection uses.
    OpenEdges,
    /// Boundary edges joined to another navmesh of the map by an NVA connector.
    ConnectedInMap,
    /// Boundary edges joined to a navmesh of a neighbouring map by an NVC file.
    ConnectedCrossMap,
    /// Jump, ladder and drop links: the edge, and an arc to the face it leads to.
    UserEdges,
    /// User edges that are also blocked.
    BlockedUserEdges,
    /// Gates that pair with a gate of their neighbour, with a tick into their navmesh.
    GateNodes,
    GateNodesUnpaired,
    GateNodesBroken,
    /// For a chosen navmesh, a line between each two of its gates that can reach each other.
    GateCosts,
    /// The chosen gate, drawn over everything.
    GateSelected,
    /// The outline of the picked face, drawn over everything.
    Highlight,
    /// The collision of the parts tagged as blockers, which generation goes around.
    Blockers,
    /// The bounds of the loaded assets under which the game cuts or marks the navmesh. Drawn by the tool, not here.
    RuntimeCuts,
    /// The outer envelope of an AC6 map's flying navigation volume, as lines. Drawn by the tool, not here.
    FlyingVolume,

    // DeS and DS1, which use Faces, InnerEdges, OpenEdges and Highlight too
    /// The outline of the triangles flagged as gates, where MCG nodes join navmeshes.
    NvmGates,
    /// The outline of the triangles that an entity lists, which an event disables.
    NvmEntities,
    /// The boxes of the map's own MCP rooms.
    McpRooms,
    McgNodes,
    McgEdges,
    /// The chosen MCG node or edge, drawn over everything.
    McgSelected,
}

impl OverlayLayer {
    pub const ALL: [Self; 22] = [
        Self::Faces,
        Self::InnerEdges,
        Self::OpenEdges,
        Self::ConnectedInMap,
        Self::ConnectedCrossMap,
        Self::UserEdges,
        Self::BlockedUserEdges,
        Self::GateNodes,
        Self::GateNodesUnpaired,
        Self::GateNodesBroken,
        Self::GateCosts,
        Self::GateSelected,
        Self::Highlight,
        Self::Blockers,
        Self::RuntimeCuts,
        Self::FlyingVolume,
        Self::NvmGates,
        Self::NvmEntities,
        Self::McpRooms,
        Self::McgNodes,
        Self::McgEdges,
        Self::McgSelected,
    ];
}

/// Which layers to draw.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OverlayLayers(u32);

impl OverlayLayers {
    pub const ALL: Self = Self(u32::MAX);

    pub fn contains(self, layer: OverlayLayer) -> bool {
        self.0 & 1 << layer as u8 != 0
    }

    pub fn set(&mut self, layer: OverlayLayer, is_on: bool) {
        let bit = 1 << layer as u8;
        self.0 = if is_on { self.0 | bit } else { self.0 & !bit };
    }
}

impl FromIterator<OverlayLayer> for OverlayLayers {
    fn from_iter<T: IntoIterator<Item = OverlayLayer>>(layers: T) -> Self {
        let mut result = Self::default();
        layers.into_iter().for_each(|layer| result.set(layer, true));
        result
    }
}

/// One colour's worth of an overlay.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayBatch {
    pub layer: OverlayLayer,
    /// For faces, the face data value they share; 0 for the other layers.
    pub key: u32,
    pub lines: Vec<[Vector3; 2]>,
    pub triangles: Vec<[Vector3; 3]>,
    pub face_count: usize,
}

/// The overlay of one map and navmesh set.
#[derive(Debug, Clone, Default)]
pub struct Overlay {
    batches: Vec<OverlayBatch>,
    /// Positions in `batches`.
    by_key: HashMap<(OverlayLayer, u32), usize>,
    /// The user edges whose target face isn't in their own navmesh, drawn without an arc.
    pub user_edges_without_target: usize,
}

impl Overlay {
    /// In the order they were first drawn in.
    pub fn batches(&self) -> &[OverlayBatch] {
        &self.batches
    }

    pub fn batch(&mut self, layer: OverlayLayer, key: u32) -> &mut OverlayBatch {
        let i = *self.by_key.entry((layer, key)).or_insert_with(|| {
            let batch = OverlayBatch { layer, key, lines: Vec::new(), triangles: Vec::new(), face_count: 0 };
            self.batches.push(batch);
            self.batches.len() - 1
        });
        &mut self.batches[i]
    }
}

/// How far faces and edges are lifted above the navmesh, so that they show over other drawings of it.
pub const LIFT: f32 = 0.04;

/// The size of a gate's marker.
pub const GATE_SIZE: f32 = 0.6;

/// Whether to draw an entry: gets its position in the NVA's list, and the entry.
pub type EntryFilter<'a> = dyn Fn(usize, &Navmesh) -> bool + 'a;

/// Builds the overlay of a map's set. The transforms place a navmesh and the map's own data (gates) in the viewport.
pub fn build(
    map: &NavigationMap,
    set: NavmeshSet,
    entry_world: &Placement,
    map_world: &Matrix4x4,
    layers: OverlayLayers,
    only: &EntryFilter,
) -> Result<Overlay> {
    let mut overlay = Overlay::default();
    let ends = ConnectionEnds::new(map);
    let entries = || map.entries_of(set).filter(|(i, entry)| only(*i, entry));

    for (i, entry) in entries() {
        if let Some(mesh) = map.mesh_of(entry) {
            add_mesh(&mut overlay, entry, mesh, &entry_world(i, entry), layers, &ends)?;
        }
    }
    for (i, entry) in entries() {
        add_gates(&mut overlay, map, (i, entry), entry_world, map_world, layers)?;
    }
    // Only where the links are setups. ER's files keep setups too, beside the user edges made from them
    if layers.contains(OverlayLayer::UserEdges) && !map.profile.has_mesh_user_edges {
        for (i, entry) in entries() {
            add_setups(&mut overlay, map, (i, entry), entry_world, map_world)?;
        }
    }
    Ok(overlay)
}

/// The overlay of a single navmesh, drawn from the given mesh, e.g. one with edited vertices: only its faces, edges and user
/// edges.
pub fn build_entry(
    entry: &Navmesh,
    mesh: &NavMesh,
    world: &Matrix4x4,
    layers: OverlayLayers,
    ends: &ConnectionEnds,
) -> Result<Overlay> {
    let mut overlay = Overlay::default();
    add_mesh(&mut overlay, entry, mesh, world, layers, ends)?;
    Ok(overlay)
}

/// The ends of every connection of a map, by navmesh NameID and edge, from this map's side.
#[derive(Debug, Clone, Default)]
pub struct ConnectionEnds {
    in_map: HashSet<(i32, i32)>,
    cross_map: HashSet<(i32, i32)>,
}

impl ConnectionEnds {
    pub fn new(map: &NavigationMap) -> Self {
        let mut ends = Self::default();
        for view in connections(map) {
            let (target, is_a, is_b) = match view.nvc.map(|i| &map.nvcs[i]) {
                Some(nvc) => (&mut ends.cross_map, nvc.map_a() == map.map_id, nvc.map_b() == map.map_id),
                None => (&mut ends.in_map, true, true),
            };
            if is_a {
                target.insert((view.main_name_id, view.connection.edge_index));
            }
            if is_b {
                target.insert((view.target_name_id, view.connection.opposite_edge_index));
            }
        }
        ends
    }

    /// The layer of a navmesh's boundary edge.
    fn layer(&self, name_id: i32, edge: i32) -> OverlayLayer {
        if self.cross_map.contains(&(name_id, edge)) {
            OverlayLayer::ConnectedCrossMap
        } else if self.in_map.contains(&(name_id, edge)) {
            OverlayLayer::ConnectedInMap
        } else {
            OverlayLayer::OpenEdges
        }
    }
}

fn add_mesh(
    overlay: &mut Overlay,
    entry: &Navmesh,
    mesh: &NavMesh,
    world: &Matrix4x4,
    layers: OverlayLayers,
    ends: &ConnectionEnds,
) -> Result<()> {
    let lift = Vector3::new(0.0, LIFT, 0.0);
    let place = |point: Vector3| point.transform(world) + lift;
    let line = |k: i32| -> Result<[Vector3; 2]> {
        let edge = edge(mesh, k)?;
        Ok([place(mesh.vertex(edge.a)?), place(mesh.vertex(edge.b)?)])
    };
    let stride = usize::try_from(mesh.face_data_striding).unwrap_or(0);
    let has_face_data = stride > 0 && mesh.face_data.len() >= mesh.faces.len().saturating_mul(stride);
    let has_user_edges = layers.contains(OverlayLayer::UserEdges) || layers.contains(OverlayLayer::BlockedUserEdges);

    for (f, face) in mesh.faces.iter().enumerate() {
        if layers.contains(OverlayLayer::Faces) && face.num_edges >= 3 {
            let data = if has_face_data { mesh.face_data[f * stride] as u32 } else { 0 };
            let corners: Vec<_> = mesh.face_corners(f)?.into_iter().map(place).collect();
            let batch = overlay.batch(OverlayLayer::Faces, data);
            batch.triangles.extend(corners[1..].windows(2).map(|pair| [corners[0], pair[0], pair[1]]));
            batch.face_count += 1;
        }

        for k in edges_of(face) {
            let opposite = edge(mesh, k)?.opposite_face;
            let layer = if opposite == NO_FACE {
                ends.layer(entry.name_id, k)
            } else if mesh.opposite_face(opposite).is_some_and(|other| other < f) {
                // Drawn from the other face already
                continue;
            } else {
                OverlayLayer::InnerEdges
            };
            if layers.contains(layer) {
                overlay.batch(layer, 0).lines.push(line(k)?);
            }
        }

        // User edges: the edge, and an arc from its middle to the face it leads to
        if face.num_user_edges <= 0 || !has_user_edges {
            continue;
        }
        for k in user_edges_of(face) {
            let edge = edge(mesh, k)?;
            let is_blocked = edge.flags & edge_flags::BLOCKED != 0;
            let layer = if is_blocked { OverlayLayer::BlockedUserEdges } else { OverlayLayer::UserEdges };
            if !layers.contains(layer) {
                continue;
            }
            let [a, b] = line(k)?;
            let batch = overlay.batch(layer, 0);
            batch.lines.push([a, b]);
            match mesh.opposite_face(edge.opposite_face) {
                Some(target) => add_arc(batch, (a + b) / 2.0, place(mesh.face_centre(target)?)),
                None => overlay.user_edges_without_target += 1,
            }
        }
    }
    Ok(())
}

/// The gates of a navmesh, coloured by how each stands with its partner. A paired gate is at the same point as its partner,
/// so each gets a short tick towards the middle of the nearest face of its own navmesh.
fn add_gates(
    overlay: &mut Overlay,
    map: &NavigationMap,
    (i, entry): (usize, &Navmesh),
    entry_world: &Placement,
    map_world: &Matrix4x4,
    layers: OverlayLayers,
) -> Result<()> {
    let mut centres = None;
    for (g, gate) in entry.gate_nodes.iter().enumerate() {
        let layer = match gates::status(map, i, g) {
            GateStatus::Paired => OverlayLayer::GateNodes,
            GateStatus::Broken => OverlayLayer::GateNodesBroken,
            GateStatus::Unpaired | GateStatus::UnpairedFull => OverlayLayer::GateNodesUnpaired,
        };
        if !layers.contains(layer) {
            continue;
        }
        let point = gate.position.transform(map_world);
        add_gate_marker(overlay.batch(layer, 0), point, GATE_SIZE);

        let Some(mesh) = map.mesh_of(entry) else { continue };
        if centres.is_none() {
            let world = entry_world(i, entry);
            let centre = |face| Ok(mesh.face_centre(face)?.transform(&world));
            centres = Some((0..mesh.faces.len()).map(centre).collect::<Result<Vec<Vector3>>>()?);
        }
        let by_distance =
            |a: &&Vector3, b: &&Vector3| compare_floats(a.distance_squared(point), b.distance_squared(point));
        let Some(nearest) = centres.iter().flatten().min_by(by_distance) else { continue };
        let towards = Vector3::new(nearest.x - point.x, 0.0, nearest.z - point.z);
        if towards.length_squared() > 1e-6 {
            let tick = towards.normalize() * GATE_SIZE * 1.5;
            overlay.batch(layer, 0).lines.push([point, point + tick]);
        }
    }
    Ok(())
}

/// The user edge setups of DS3, BB and Sekiro: each box's footprint, and an arc from A to B. Local boxes are in their mesh's
/// space, world ones in the map's.
fn add_setups(
    overlay: &mut Overlay,
    map: &NavigationMap,
    (i, entry): (usize, &Navmesh),
    entry_world: &Placement,
    map_world: &Matrix4x4,
) -> Result<()> {
    let Some(file) = map.file_of(entry) else { return Ok(()) };
    let setups = setups::setups_of(&file.document.objects)?;
    if setups.is_empty() {
        return Ok(());
    }
    let world = entry_world(i, entry);
    let batch = overlay.batch(OverlayLayer::UserEdges, 0);
    for setup in &setups {
        let place = if setup.world_space { map_world } else { &world };
        let (a, b) = (setup.transform_a * *place, setup.transform_b * *place);
        add_box(batch, &a, setup.half_extents_a);
        add_box(batch, &b, setup.half_extents_b);
        add_arc(batch, Vector3::ZERO.transform(&a), Vector3::ZERO.transform(&b));
    }
    Ok(())
}

/// The footprint of a box: the rectangle of its x and z half extents through its centre.
fn add_box(batch: &mut OverlayBatch, transform: &Matrix4x4, half: Vector4) {
    let corners = [(-half.x, -half.z), (half.x, -half.z), (half.x, half.z), (-half.x, half.z)]
        .map(|(x, z)| Vector3::new(x, 0.0, z).transform(transform));
    batch.lines.extend((0..4).map(|i| [corners[i], corners[(i + 1) % 4]]));
}

fn add_arc(batch: &mut OverlayBatch, from: Vector3, to: Vector3) {
    const SEGMENTS: u8 = 10;
    let height = 0.5 + from.distance(to) * 0.25;
    let control = (from + to) / 2.0 + Vector3::new(0.0, height, 0.0);
    let mut previous = from;
    for i in 1..=SEGMENTS {
        let t = f32::from(i) / f32::from(SEGMENTS);
        let point = (1.0 - t) * (1.0 - t) * from + 2.0 * (1.0 - t) * t * control + t * t * to;
        batch.lines.push([previous, point]);
        previous = point;
    }

    // An arrow head at the target
    let direction = (to - previous).normalize();
    let side = direction.cross(Vector3::UNIT_Y).normalize() * 0.15;
    batch.lines.push([to, to - direction * 0.3 + side]);
    batch.lines.push([to, to - direction * 0.3 - side]);
}

/// A diamond, whose triangles the renderer fills half transparent, with its edges drawn over them.
pub(crate) fn add_gate_marker(batch: &mut OverlayBatch, at: Vector3, size: f32) {
    let up = at + Vector3::UNIT_Y * size;
    let down = at - Vector3::UNIT_Y * size;
    let (x, z) = (Vector3::UNIT_X * size, Vector3::UNIT_Z * size);
    let ring = [at + x, at + z, at - x, at - z];
    for i in 0..4 {
        let (a, b) = (ring[i], ring[(i + 1) % 4]);
        batch.triangles.extend([[up, b, a], [down, a, b]]);
        batch.lines.extend([[a, b], [a, up], [a, down]]);
    }
}

pub(crate) fn add_cross(batch: &mut OverlayBatch, at: Vector3, size: f32) {
    let axes = [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z];
    batch.lines.extend(axes.map(|axis| [at - axis * size, at + axis * size]));
}

/// A chosen navmesh's gates: a line between each two that can reach each other, if wanted, and the chosen gate's marker,
/// larger, over everything.
pub fn highlight_gates(entry: &Navmesh, selected: Option<usize>, map_world: &Matrix4x4, with_costs: bool) -> Overlay {
    let mut overlay = Overlay::default();
    let gates = &entry.gate_nodes;
    let lift = Vector3::new(0.0, LIFT * 3.0, 0.0);
    let place = |gate: usize| gates[gate].position.transform(map_world) + lift;

    if with_costs {
        let batch = overlay.batch(OverlayLayer::GateCosts, 0);
        for (i, gate) in gates.iter().enumerate() {
            let costs = gate.neighbour_gate_node_costs.iter().enumerate().take(gates.len()).skip(i + 1);
            let reachable = costs.filter(|&(_, &cost)| cost != gates::UNREACHABLE);
            batch.lines.extend(reachable.map(|(j, _)| [place(i), place(j)]));
        }
    }
    if let Some(selected) = selected.filter(|&selected| selected < gates.len()) {
        let batch = overlay.batch(OverlayLayer::GateSelected, 0);
        let point = place(selected);
        add_gate_marker(batch, point, GATE_SIZE * 1.6);
        batch.lines.push([point, point + Vector3::new(0.0, GATE_SIZE * 3.0, 0.0)]);
    }
    overlay
}

/// The navmesh and gate nearest a ray, within a distance of it that grows with the distance along it.
pub fn pick_gate(
    map: &NavigationMap,
    set: NavmeshSet,
    origin: Vector3,
    direction: Vector3,
    map_world: &Matrix4x4,
) -> Option<(usize, usize)> {
    let direction = direction.normalize();
    let (mut best, mut best_distance) = (None, f32::MAX);
    for (i, entry) in map.entries_of(set) {
        for (g, gate) in entry.gate_nodes.iter().enumerate() {
            let point = gate.position.transform(map_world);
            let along = (point - origin).dot(direction);
            if along <= 0.0 {
                continue;
            }
            let distance = point.distance(origin + direction * along);
            if distance <= super::max(GATE_SIZE, along * 0.015) && distance < best_distance {
                (best, best_distance) = (Some((i, g)), distance);
            }
        }
    }
    best
}

/// A face under the cursor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceHit {
    /// The position of its navmesh.
    pub entry: usize,
    pub face: usize,
    pub distance: f32,
    pub point: Vector3,
}

/// The outline of a face, with a cross at its centre.
pub fn highlight_face(mesh: &NavMesh, face: usize, world: &Matrix4x4) -> Result<Overlay> {
    let mut overlay = Overlay::default();
    if face >= mesh.faces.len() {
        return Ok(overlay);
    }
    let batch = overlay.batch(OverlayLayer::Highlight, 0);
    let lift = Vector3::new(0.0, LIFT * 2.0, 0.0);
    let corners: Vec<_> = mesh.face_corners(face)?.into_iter().map(|corner| corner.transform(world) + lift).collect();
    batch.lines.extend((0..corners.len()).map(|i| [corners[i], corners[(i + 1) % corners.len()]]));
    add_cross(batch, mesh.face_centre(face)?.transform(world) + lift, 0.25);
    Ok(overlay)
}

/// The nearest face of a set that a ray in viewport space hits.
pub fn pick_face(
    map: &NavigationMap,
    set: NavmeshSet,
    origin: Vector3,
    direction: Vector3,
    entry_world: &Placement,
) -> Result<Option<FaceHit>> {
    let mut best: Option<FaceHit> = None;
    for (i, entry) in map.entries_of(set) {
        let Some(mesh) = map.mesh_of(entry) else { continue };
        let world = entry_world(i, entry);
        let Some(inverse) = world.invert() else { continue };
        // Picked in the navmesh's own space, then measured back in the viewport's
        let local_origin = origin.transform(&inverse);
        let local_direction = direction.transform_normal(&inverse);

        for face in 0..mesh.faces.len() {
            let corners = mesh.face_corners(face)?;
            for pair in corners.get(1..).unwrap_or_default().windows(2) {
                let Some(t) = ray_triangle(local_origin, local_direction, [corners[0], pair[0], pair[1]]) else {
                    continue;
                };
                let point = (local_origin + local_direction * t).transform(&world);
                let distance = origin.distance(point);
                if best.is_none_or(|best| distance < best.distance) {
                    best = Some(FaceHit { entry: i, face, distance, point });
                }
            }
        }
    }
    Ok(best)
}

/// Where a ray hits a triangle, from either side, as a multiple of its direction (Möller-Trumbore).
pub(crate) fn ray_triangle(origin: Vector3, direction: Vector3, [a, b, c]: [Vector3; 3]) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = direction.cross(e2);
    let determinant = e1.dot(p);
    if determinant.abs() < 1e-8 {
        return None;
    }
    let inverse = 1.0 / determinant;
    let s = origin - a;
    let u = s.dot(p) * inverse;
    if !(0.0..=1.0).contains(&u) && !u.is_nan() {
        return None;
    }
    let q = s.cross(e1);
    let v = direction.dot(q) * inverse;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inverse;
    (t > 0.0).then_some(t)
}

pub(crate) fn ray_hits_box(origin: Vector3, direction: Vector3, low: Vector3, high: Vector3) -> bool {
    let (mut near, mut far) = (0.0, f32::MAX);
    let axes = [
        [origin.x, direction.x, low.x, high.x],
        [origin.y, direction.y, low.y, high.y],
        [origin.z, direction.z, low.z, high.z],
    ];
    for [origin, direction, low, high] in axes {
        if direction.abs() < 1e-12 {
            if origin < low || origin > high {
                return false;
            }
            continue;
        }
        let (a, b) = ((low - origin) / direction, (high - origin) / direction);
        let (first, last) = if a > b { (b, a) } else { (a, b) };
        (near, far) = (max(near, first), min(far, last));
        if near > far {
            return false;
        }
    }
    true
}

/// The outline of a triangle.
pub(crate) fn outline(batch: &mut OverlayBatch, corners: [Vector3; 3], lift: Vector3) {
    let [a, b, c] = corners.map(|corner| corner + lift);
    batch.lines.extend([[a, b], [b, c], [c, a]]);
}

/// A cross on the ground with a line up from it.
pub(crate) fn draw_node(batch: &mut OverlayBatch, at: Vector3, size: f32) {
    let half = size / 2.0;
    let (x, z) = (Vector3::new(half, 0.0, 0.0), Vector3::new(0.0, 0.0, half));
    batch.lines.extend([[at - x, at + x], [at - z, at + z], [at, at + Vector3::new(0.0, size, 0.0)]]);
}

/// The nearest triangle on a ray in the world, of those of a mesh that is somewhere in it.
pub(crate) fn pick_triangle(
    triangles: impl Iterator<Item = Option<[Vector3; 3]>>,
    world: &Matrix4x4,
    inverse: &Matrix4x4,
    origin: Vector3,
    direction: Vector3,
) -> Option<FaceHit> {
    let (local_origin, local_direction) = (origin.transform(inverse), direction.transform_normal(inverse));
    let mut best: Option<FaceHit> = None;
    for (face, triangle) in triangles.enumerate() {
        let t = triangle.and_then(|corners| ray_triangle(local_origin, local_direction, corners));
        let Some(t) = t else { continue };
        let point = (local_origin + local_direction * t).transform(world);
        let distance = origin.distance(point);
        if best.is_none_or(|best| distance < best.distance) {
            best = Some(FaceHit { entry: 0, face, distance, point });
        }
    }
    best
}
