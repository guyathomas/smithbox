//! Checks a map's NGP against what the games' files hold.

use std::collections::{BTreeMap, HashSet};

use indexmap::IndexMap;
use sb_nav::ngp::{ids, Edge, Gate, SplitNode};
use sb_nav::Ngp;

use super::flags::{DROP, KNOWN_MASK, LADDER, TYPE_MASK};
use super::geometry::{corners, slope, vertices_of};
use super::models::{MAX_ELEMENTS, MAX_MESHES};
use super::rebuild::{ends, GATE_TOLERANCE};
use super::NgpMap;
use crate::nav_model::NavIssueCode::*;
use crate::nav_model::NavIssueSeverity::{Error, Warning};
use crate::nav_model::{max, min, rounded, NavIssue, NavIssueCode, NavIssueSeverity};
use crate::nav_rules::moving::bounds;

const MAX_GATES: usize = 1024;
/// Ladders are at least so steep, in degrees.
pub const LADDER_MIN_SLOPE: f32 = 80.0;
/// Drops are at least so steep, in degrees.
pub const DROP_MIN_SLOPE: f32 = 20.0;

macro_rules! args {
    ($($arg:expr),* $(,)?) => { vec![$($arg.to_string()),*] };
}

struct Checker<'a> {
    map: &'a NgpMap,
    ngp: &'a Ngp,
    issues: Vec<NavIssue>,
}

/// How many of a mesh's faces have a problem, and the first one.
#[derive(Default)]
struct Tally {
    count: usize,
    first: Option<usize>,
}

impl Tally {
    fn add(&mut self, face: usize) {
        self.count += 1;
        self.first.get_or_insert(face);
    }
}

pub fn validate(map: &NgpMap) -> Vec<NavIssue> {
    let ngp = &map.ngp;
    let mut checker = Checker { map, ngp, issues: Vec::new() };
    if ngp.version != map.profile.version {
        checker.add(Error, NgpVersion, None, None, args![ngp.version as u16, map.profile.version as u16]);
    }
    if map.parts.len() != ngp.meshes.len() {
        checker.add(Error, NgpPartCount, None, None, args![map.parts.len(), ngp.meshes.len()]);
    }
    if ngp.map_id & 0xFF_FFFF != 0xFF_FFFF {
        checker.add(Error, NgpMapId, None, None, args![hex(ngp.map_id)]);
    }
    for (what, count, most) in [("meshes", ngp.meshes.len(), MAX_MESHES), ("gates", ngp.gates.len(), MAX_GATES)] {
        if count > most {
            checker.add(Error, NgpCountLimit, None, None, args!["-", what, count, most]);
        }
    }
    for mesh in 0..ngp.meshes.len() {
        checker.mesh(mesh);
    }
    checker.gates();
    checker.issues
}

fn hex(id: u32) -> String {
    format!("{id:08X}")
}

impl Checker<'_> {
    fn add(
        &mut self,
        severity: NavIssueSeverity,
        code: NavIssueCode,
        mesh: Option<usize>,
        face: Option<usize>,
        args: Vec<String>,
    ) {
        let issue = NavIssue::new(severity, code, format!("{}.ngp", self.map.map_id), args);
        self.issues.push(NavIssue { map_id: Some(self.map.map_id.clone()), room: mesh, face, ..issue });
    }

    fn mesh(&mut self, m: usize) {
        let (mesh, label) = (&self.ngp.meshes[m], &self.map.label(m));
        let (vertices, faces, edges) = (mesh.vertices.len(), mesh.faces.len(), mesh.edges.len());
        let at = Some(m);
        let id = ids::mesh(self.ngp.map_index(), m as u32);
        if mesh.id != id {
            self.add(Error, NgpMeshId, at, None, args![label, hex(mesh.id), hex(id)]);
        }
        let most = vertices.max(faces).max(edges);
        if most > MAX_ELEMENTS {
            self.add(Error, NgpCountLimit, at, None, args![label, "vertices/faces/edges", most, MAX_ELEMENTS]);
        }
        if mesh.face_flags.len() != faces {
            self.add(Error, NgpFlagsCount, at, None, args![label, mesh.face_flags.len(), faces]);
        }
        if vertices > 0 {
            let (low, high) = bounds(&mesh.vertices);
            if low.distance(mesh.bounding_box_min) > 1e-3 || high.distance(mesh.bounding_box_max) > 1e-3 {
                self.add(Error, NgpBoundingBox, at, None, args![label]);
            }
        }

        let [mut shared, mut unknown, mut ladders, mut drops] = [(); 4].map(|()| Tally::default());
        for (f, face) in mesh.faces.iter().enumerate() {
            let Some(corners) = corners(face, &mesh.vertices) else {
                self.add(Error, NgpFaceRange, at, Some(f), args![label, f, vertices]);
                continue;
            };
            let flags = mesh.face_flags.get(f).copied();
            if flags.is_some_and(|flags| flags & !KNOWN_MASK != 0) {
                unknown.add(f);
            }
            let is_flat = |min_slope: f32| slope(corners).is_some_and(|slope| slope < min_slope);
            match flags.map(|flags| flags & TYPE_MASK) {
                Some(LADDER) if is_flat(LADDER_MIN_SLOPE) => ladders.add(f),
                Some(DROP) if is_flat(DROP_MIN_SLOPE) => drops.add(f),
                _ => (),
            }
            let halves = [face.half_edge1, face.half_edge2, face.half_edge3];
            if let Some(half) = halves.into_iter().find(|&half| usize::from(half >> 1) >= edges) {
                self.add(Error, NgpHalfEdgeRange, at, Some(f), args![label, f, half >> 1, edges]);
                continue;
            }
            // An edge has space for two faces. Others on it have the half-edges of one of them
            let [a, b, c] = vertices_of(face);
            let is_own = |(half, (a, b)): (u16, (i16, i16))| {
                let edge = &mesh.edges[usize::from(half >> 1)];
                if half & 1 == 0 {
                    edge.face0 == f as i16 && (edge.vertex_a, edge.vertex_b) == (a, b)
                } else {
                    edge.face1 == f as i16 && (edge.vertex_b, edge.vertex_a) == (a, b)
                }
            };
            if !halves.into_iter().zip([(a, b), (b, c), (c, a)]).all(is_own) {
                shared.add(f);
            }
        }
        let tallies = [
            (shared, NgpHalfEdgeShared, None),
            (unknown, NgpFlagsUnknown, None),
            (ladders, NgpLadderNotVertical, Some(LADDER_MIN_SLOPE)),
            (drops, NgpDropFlat, Some(DROP_MIN_SLOPE)),
        ];
        for (tally, code, min_slope) in tallies {
            if tally.count > 0 {
                let mut args = args![label, tally.count];
                args.extend(min_slope.map(|slope| slope.to_string()));
                self.add(Warning, code, at, tally.first, args);
            }
        }

        let is_face = |f: i16| usize::try_from(f).is_ok_and(|f| f < faces);
        let is_broken = |edge: &Edge| {
            let Edge { face0, face1, .. } = *edge;
            ends(mesh, edge).is_none() || !is_face(face0) || (face1 != ids::NONE && !is_face(face1))
        };
        if let Some(e) = mesh.edges.iter().position(is_broken) {
            self.add(Error, NgpEdgeRange, at, None, args![label, e]);
        }

        let (mut is_listed, mut is_outside) = (vec![false; faces], false);
        let mut open = vec![&mesh.split_tree_root];
        while let Some(SplitNode { left, right, face_indices, .. }) = open.pop() {
            for &f in face_indices.iter().flatten() {
                match usize::try_from(f).ok().and_then(|f| is_listed.get_mut(f)) {
                    Some(is_listed) => *is_listed = true,
                    None => is_outside = true,
                }
            }
            open.extend([left, right].into_iter().flatten().map(Box::as_ref));
        }
        if is_outside {
            self.add(Error, NgpTreeRange, at, None, args![label]);
        }
        if let Some(first) = is_listed.iter().position(|is_listed| !is_listed) {
            let missing = is_listed.iter().filter(|&&is_listed| !is_listed).count();
            self.add(Error, NgpTreeMissingFace, at, Some(first), args![label, missing]);
        }
    }

    fn gates(&mut self) {
        let ngp = self.ngp;
        let map = ngp.map_index();
        let mut gates_of = vec![Vec::new(); ngp.meshes.len()];
        let mut used = HashSet::new();
        for (g, gate) in ngp.gates.iter().enumerate() {
            let [a, b] = [gate.mesh_a_id, gate.mesh_b_id].map(ids::mesh_of);
            let is_right = a < b
                && (b as usize) < ngp.meshes.len()
                && (gate.mesh_a_id, gate.mesh_b_id) == (ids::mesh(map, a), ids::mesh(map, b));
            let range = args![g, hex(gate.mesh_a_id), hex(gate.mesh_b_id)];
            if !is_right {
                self.add(Error, NgpGateRange, None, None, range);
                continue;
            }
            let at = Some(a as usize);
            gates_of[a as usize].push(g);
            gates_of[b as usize].push(g);
            let id = ids::gate(map, a, b, g as u32);
            if gate.id != id {
                self.add(Error, NgpGateId, at, None, args![g, hex(gate.id), hex(id)]);
            }
            let Some(sides) = sides_of(ngp, gate) else {
                self.add(Error, NgpGateRange, at, None, range);
                continue;
            };
            let mut worst = 0.0;
            let mut is_whole = true;
            for (&first, &second) in sides.0.iter().zip(sides.1) {
                let edges = open_edge(ngp, first, a).zip(open_edge(ngp, second, b));
                let Some(([a0, a1], [b0, b1])) = edges else {
                    is_whole = false;
                    break;
                };
                used.extend([(a, ids::index_of(first)), (b, ids::index_of(second))]);
                worst = max(worst, min(a0.distance(b1) + a1.distance(b0), a0.distance(b0) + a1.distance(b1)));
            }
            if !is_whole {
                self.add(Error, NgpGateEdge, at, None, args![g]);
            } else if worst > GATE_TOLERANCE {
                self.add(Warning, NgpGateSidesApart, at, None, args![g, rounded(worst, 2)]);
            }
        }

        for (m, (mesh, gates)) in ngp.meshes.iter().zip(&gates_of).enumerate() {
            let listed = if mesh.gate_count == 0 {
                (mesh.gate_start == -1).then_some(&[][..])
            } else {
                part(&ngp.mesh_gate_indices, mesh.gate_start, i32::from(mesh.gate_count))
            };
            if listed.is_none_or(|listed| !listed.iter().copied().eq(gates.iter().map(|&g| g as i16))) {
                self.add(Error, NgpMeshGateList, Some(m), None, args![self.map.label(m)]);
            }
        }
        for (g, gate) in ngp.gates.iter().enumerate() {
            let [a, b] = [gate.mesh_a_id, gate.mesh_b_id].map(|id| ids::mesh_of(id) as usize);
            let (Some(first), Some(second)) = (gates_of.get(a), gates_of.get(b)) else { continue };
            let edge = |at: i16| ngp.gate_edge_refs.get(usize::try_from(at).ok()?).copied();
            let edges = (edge(gate.side_a_edge_start), edge(gate.side_b_edge_start));
            let (Some(edge_a), Some(edge_b)) = edges else { continue };
            let links = if gate.link_count == 0 {
                Some(&[][..])
            } else {
                part(&ngp.gate_links, gate.link_start, i32::from(gate.link_count))
            };
            let Some(links) = links else { continue };
            let others = |edge: u32, gates: &'_ [usize]| -> Vec<_> {
                gates.iter().filter(|&&other| other != g).map(|&other| (edge, other as i32)).collect()
            };
            let expected = [others(edge_a, first), others(edge_b, second)].concat();
            if !links.iter().map(|link| (link.edge_ref, link.target_gate)).eq(expected.iter().copied()) {
                self.add(Error, NgpGateLinks, Some(a), None, args![g, links.len(), expected.len()]);
            }
        }
        for ([a, b], (count, face)) in unused_shared_edges(ngp, &used) {
            let args = args![self.map.label(a), self.map.label(b), count];
            self.add(Warning, NgpSharedEdgeNoGate, Some(a), face, args);
        }
    }
}

/// A part of a list. `None` if it isn't all there.
fn part<T>(list: &[T], start: i16, count: i32) -> Option<&[T]> {
    let start = usize::try_from(start).ok()?;
    list.get(start..start.checked_add(usize::try_from(count).ok()?)?)
}

/// The edges of a gate in both meshes. `None` if they or its links aren't where they have to be.
fn sides_of<'a>(ngp: &'a Ngp, gate: &Gate) -> Option<(&'a [u32], &'a [u32])> {
    let (first, second) = (gate.side_a_edge_start, gate.side_b_edge_start);
    let are_links_right = match gate.link_count {
        0 => gate.link_start == -1,
        count => part(&ngp.gate_links, gate.link_start, i32::from(count)).is_some(),
    };
    let is_right = gate.edge_count > 0
        && i32::from(first).checked_add(gate.edge_count) == Some(i32::from(second))
        && are_links_right;
    let side = |start| part(&ngp.gate_edge_refs, start, gate.edge_count);
    is_right.then(|| Some((side(first)?, side(second)?)))?
}

/// The ends of the open edge of a mesh that a gate names.
fn open_edge(ngp: &Ngp, edge: u32, mesh: u32) -> Option<[sb_io::Vector3; 2]> {
    let is_right = ids::map_of(edge) == ngp.map_index() && edge & 0x18000 == 0x8000 && ids::mesh_of(edge) == mesh;
    let mesh = ngp.meshes.get(mesh as usize).filter(|_| is_right)?;
    ends(mesh, mesh.edges.get(ids::index_of(edge) as usize).filter(|edge| edge.face1 == ids::NONE)?)
}

/// The meshes that have open edges at the same places without a gate: how many, and the face of the first one.
fn unused_shared_edges(ngp: &Ngp, used: &HashSet<(u32, u32)>) -> BTreeMap<[usize; 2], (usize, Option<usize>)> {
    let place = |v: sb_io::Vector3| [v.x, v.y, v.z].map(|at| (at / GATE_TOLERANCE).round_ties_even() as i32);
    let mut by_ends = IndexMap::<_, Vec<_>>::new();
    for (m, mesh) in ngp.meshes.iter().enumerate() {
        for (e, edge) in (0..).zip(&mesh.edges) {
            if edge.face1 != ids::NONE || used.contains(&(m as u32, e)) {
                continue;
            }
            let Some([a, b]) = ends(mesh, edge).map(|ends| ends.map(place)) else { continue };
            by_ends.entry((a.min(b), a.max(b))).or_default().push((m, edge.face0));
        }
    }
    let mut pairs = BTreeMap::new();
    for edges in by_ends.values() {
        for (i, &first) in edges.iter().enumerate() {
            for &second in edges[i + 1..].iter().filter(|second| second.0 != first.0) {
                let (first, second) = if first.0 < second.0 { (first, second) } else { (second, first) };
                let pair = pairs.entry([first.0, second.0]).or_insert((0, usize::try_from(first.1).ok()));
                pair.0 += 1;
            }
        }
    }
    pairs
}
