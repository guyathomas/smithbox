//! Validate the file in presentation order, including half-edge orientation, split-tree coverage and gate links.

use std::collections::{BTreeMap, HashSet};

use indexmap::IndexMap;
use sb_io::Vector3;
use sb_nav::ngp::{ids, Mesh};
use sb_nav::Ngp;

use super::{
    edge_of, ends, flags, half_edges, indices, side_of, slope, NgpMap, DROP_MIN_SLOPE, GATE_TOLERANCE,
    LADDER_MIN_SLOPE, MAX_ELEMENTS, MAX_MESHES,
};
use crate::nav_model::{legacy_issue as add, NavIssue};

pub fn validate(map: &NgpMap) -> Vec<NavIssue> {
    let mut issues = Vec::new();
    let file = format!("{}.ngp", map.map_id);
    let ngp = &map.ngp;
    if ngp.version != map.profile {
        add!(issues, Error, NgpVersion, file, None, None, ngp.version as u16, map.profile as u16);
    }
    if map.parts.len() != ngp.meshes.len() {
        add!(issues, Error, NgpPartCount, file, None, None, map.parts.len(), ngp.meshes.len());
    }
    if ngp.map_id & 0xffffff != 0xffffff {
        add!(issues, Error, NgpMapId, file, None, None, format!("{:08X}", ngp.map_id));
    }
    if ngp.meshes.len() > MAX_MESHES {
        add!(issues, Error, NgpCountLimit, file, None, None, "-", "meshes", ngp.meshes.len(), MAX_MESHES);
    }
    if ngp.gates.len() > 1024 {
        add!(issues, Error, NgpCountLimit, file, None, None, "-", "gates", ngp.gates.len(), 1024);
    }
    for m in 0..ngp.meshes.len() {
        validate_mesh(map, m, &mut issues)
    }
    validate_gates(map, &mut issues);
    for issue in &mut issues {
        issue.map_id = Some(map.map_id.clone())
    }
    issues
}

#[derive(Default)]
struct Count {
    first: Option<usize>,
    total: usize,
}
impl Count {
    fn push(&mut self, face: usize) {
        self.first.get_or_insert(face);
        self.total += 1;
    }
}

fn validate_mesh(map: &NgpMap, m: usize, issues: &mut Vec<NavIssue>) {
    let file = format!("{}.ngp", map.map_id);
    let mesh = &map.ngp.meshes[m];
    let (vc, fc, ec) = (mesh.vertices.len(), mesh.faces.len(), mesh.edges.len());
    let label = map.label(m);
    let expected = ids::mesh(map.ngp.map_index(), m as u32);
    if mesh.id != expected {
        add!(
            issues,
            Error,
            NgpMeshId,
            file,
            Some(m),
            None,
            label,
            format!("{:08X}", mesh.id),
            format!("{expected:08X}")
        );
    }
    if vc.max(fc).max(ec) > MAX_ELEMENTS {
        add!(
            issues,
            Error,
            NgpCountLimit,
            file,
            Some(m),
            None,
            label,
            "vertices/faces/edges",
            vc.max(fc).max(ec),
            MAX_ELEMENTS
        );
    }
    if mesh.face_flags.len() != fc {
        add!(issues, Error, NgpFlagsCount, file, Some(m), None, label, mesh.face_flags.len(), fc);
    }
    if vc > 0 {
        let (lo, hi) = crate::nav_rules::bounds(mesh.vertices.iter().copied());
        if lo.distance(mesh.bounding_box_min) > 1e-3 || hi.distance(mesh.bounding_box_max) > 1e-3 {
            add!(issues, Error, NgpBoundingBox, file, Some(m), None, label);
        }
    }
    let (mut shared, mut unknown, mut ladders, mut drops) =
        (Count::default(), Count::default(), Count::default(), Count::default());
    for (i, face) in mesh.faces.iter().enumerate() {
        let v = indices(face);
        if v.iter().any(|&v| v as usize >= vc) {
            add!(issues, Error, NgpFaceRange, file, Some(m), Some(i), label, i, vc);
            continue;
        }
        if let Some(&flags) = mesh.face_flags.get(i) {
            if flags & !flags::KNOWN != 0 {
                unknown.push(i)
            }
            let kind = flags & flags::TYPE;
            if kind == 0x20 || kind == 0x40 {
                let angle = slope(mesh, i);
                if kind == 0x20 && (0.0..LADDER_MIN_SLOPE).contains(&angle) {
                    ladders.push(i)
                }
                if kind == 0x40 && (0.0..DROP_MIN_SLOPE).contains(&angle) {
                    drops.push(i)
                }
            }
        }
        let mut bad = false;
        for (k, h) in half_edges(face).into_iter().enumerate() {
            let index = edge_of(h);
            let Some(e) = mesh.edges.get(index) else {
                add!(issues, Error, NgpHalfEdgeRange, file, Some(m), Some(i), label, i, index, ec);
                bad = false;
                break;
            };
            let (a, b) = if side_of(h) == 0 { (e.vertex_a, e.vertex_b) } else { (e.vertex_b, e.vertex_a) };
            if [e.face0, e.face1][side_of(h)] as usize != i || v[k] != a || v[(k + 1) % 3] != b {
                bad = true
            }
        }
        if bad {
            shared.push(i)
        }
    }
    if shared.total > 0 {
        add!(issues, Warning, NgpHalfEdgeShared, file, Some(m), shared.first, label, shared.total)
    }
    if unknown.total > 0 {
        add!(issues, Warning, NgpFlagsUnknown, file, Some(m), unknown.first, label, unknown.total)
    }
    if ladders.total > 0 {
        add!(
            issues,
            Warning,
            NgpLadderNotVertical,
            file,
            Some(m),
            ladders.first,
            label,
            ladders.total,
            LADDER_MIN_SLOPE
        )
    }
    if drops.total > 0 {
        add!(issues, Warning, NgpDropFlat, file, Some(m), drops.first, label, drops.total, DROP_MIN_SLOPE)
    }
    for (i, e) in mesh.edges.iter().enumerate() {
        if ends(mesh, e).is_none() || e.face0 as usize >= fc || (e.face1 != ids::NONE && e.face1 as usize >= fc) {
            add!(issues, Error, NgpEdgeRange, file, Some(m), None, label, i);
            break;
        }
    }
    let (range, listed) = tree_faces(mesh);
    if range {
        add!(issues, Error, NgpTreeRange, file, Some(m), None, label)
    }
    if let Some(first) = listed.iter().position(|&ok| !ok) {
        let missing = listed.iter().filter(|&&b| !b).count();
        add!(issues, Error, NgpTreeMissingFace, file, Some(m), Some(first), label, missing);
    }
}

fn tree_faces(mesh: &Mesh) -> (bool, Vec<bool>) {
    let mut stack = vec![&mesh.split_tree_root];
    let mut listed = vec![false; mesh.faces.len()];
    let mut range = false;
    while let Some(node) = stack.pop() {
        if let Some(faces) = &node.face_indices {
            for &f in faces {
                if let Some(b) = listed.get_mut(f as usize) {
                    *b = true
                } else {
                    range = true
                }
            }
        }
        stack.extend(node.left.as_deref());
        stack.extend(node.right.as_deref());
    }
    (range, listed)
}

fn range(start: i16, count: i16, len: usize) -> Option<std::ops::Range<usize>> {
    if count == 0 && start == -1 {
        return Some(0..0);
    }
    if start < 0 || count <= 0 {
        return None;
    }
    let start = start as usize;
    let end = start + count as usize;
    (end <= len).then_some(start..end)
}

fn gate_edge(ngp: &Ngp, r: u32, m: usize) -> Option<(usize, [Vector3; 2])> {
    let e = ids::index_of(r) as usize;
    if r != ids::edge_ref(ngp.map_index(), m as u32, e as u32) {
        return None;
    }
    let mesh = ngp.meshes.get(m)?;
    let edge = mesh.edges.get(e)?;
    if edge.face1 != ids::NONE {
        return None;
    }
    Some((e, ends(mesh, edge)?))
}

fn validate_gates(map: &NgpMap, issues: &mut Vec<NavIssue>) {
    let file = format!("{}.ngp", map.map_id);
    let ngp = &map.ngp;
    let index = ngp.map_index();
    let mut gates = vec![Vec::new(); ngp.meshes.len()];
    let mut used = HashSet::new();
    for (g, gate) in ngp.gates.iter().enumerate() {
        let (a, b) = (ids::mesh_of(gate.mesh_a_id) as usize, ids::mesh_of(gate.mesh_b_id) as usize);
        let ids_ok = a < b
            && b < ngp.meshes.len()
            && gate.mesh_a_id == ids::mesh(index, a as u32)
            && gate.mesh_b_id == ids::mesh(index, b as u32);
        let invalid_range = |issues: &mut Vec<NavIssue>, mesh| {
            add!(
                issues,
                Error,
                NgpGateRange,
                file,
                mesh,
                None,
                g,
                format!("{:08X}", gate.mesh_a_id),
                format!("{:08X}", gate.mesh_b_id)
            )
        };
        if !ids_ok {
            invalid_range(issues, None);
            continue;
        }
        gates[a].push(g);
        gates[b].push(g);
        let expected = ids::gate(index, a as u32, b as u32, g as u32);
        if gate.id != expected {
            add!(
                issues,
                Error,
                NgpGateId,
                file,
                Some(a),
                None,
                g,
                format!("{:08X}", gate.id),
                format!("{expected:08X}")
            );
        }
        let (sa, sb) = (gate.side_a_edge_start as usize, gate.side_b_edge_start as usize);
        let count = gate.edge_count as usize;
        if gate.edge_count <= 0
            || gate.side_a_edge_start < 0
            || sb != sa + count
            || sb + count > ngp.gate_edge_refs.len()
            || range(gate.link_start, gate.link_count, ngp.gate_links.len()).is_none()
        {
            invalid_range(issues, Some(a));
            continue;
        }
        let mut worst = 0f32;
        let mut valid = true;
        for k in 0..count {
            let (Some((ea, [p, q])), Some((eb, [r, s]))) =
                (gate_edge(ngp, ngp.gate_edge_refs[sa + k], a), gate_edge(ngp, ngp.gate_edge_refs[sb + k], b))
            else {
                valid = false;
                break;
            };
            used.extend([(a, ea), (b, eb)]);
            worst = worst.max((p.distance(s) + q.distance(r)).min(p.distance(r) + q.distance(s)));
        }
        if !valid {
            add!(issues, Error, NgpGateEdge, file, Some(a), None, g)
        } else if worst > GATE_TOLERANCE {
            add!(issues, Warning, NgpGateSidesApart, file, Some(a), None, g, format!("{worst:.2}"))
        }
    }
    for (m, mesh) in ngp.meshes.iter().enumerate() {
        let listed = range(mesh.gate_start, mesh.gate_count, ngp.mesh_gate_indices.len());
        if !listed.is_some_and(|r| ngp.mesh_gate_indices[r].iter().map(|&g| g as usize).eq(gates[m].iter().copied())) {
            add!(issues, Error, NgpMeshGateList, file, Some(m), None, map.label(m));
        }
    }
    for (g, gate) in ngp.gates.iter().enumerate() {
        let (a, b) = (ids::mesh_of(gate.mesh_a_id) as usize, ids::mesh_of(gate.mesh_b_id) as usize);
        let (Some(ga), Some(gb)) = (gates.get(a), gates.get(b)) else { continue };
        let (Some(&ra), Some(&rb)) = (
            ngp.gate_edge_refs.get(gate.side_a_edge_start as usize),
            ngp.gate_edge_refs.get(gate.side_b_edge_start as usize),
        ) else {
            continue;
        };
        // A stale start with no links is already reported as a bad range. The list is still known to be empty,
        // so report missing links independently (NavigationNgpValidator, check B).
        let r = if gate.link_count == 0 {
            0..0
        } else if let Some(range) = range(gate.link_start, gate.link_count, ngp.gate_links.len()) {
            range
        } else {
            continue;
        };
        let expected: Vec<_> = [(ga, ra), (gb, rb)]
            .into_iter()
            .flat_map(|(list, edge)| {
                list.iter().copied().filter(move |&target| target != g).map(move |target| (edge, target as i32))
            })
            .collect();
        let actual = &ngp.gate_links[r];
        if !actual.iter().map(|l| (l.edge_ref, l.target_gate)).eq(expected.iter().copied()) {
            add!(issues, Error, NgpGateLinks, file, Some(a), None, g, actual.len(), expected.len());
        }
    }
    for x in unused_shared_edges(map, &used) {
        add!(issues, Warning, NgpSharedEdgeNoGate, file, Some(x.a), x.face, map.label(x.a), map.label(x.b), x.count);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnusedBoundary {
    pub a: usize,
    pub b: usize,
    pub count: usize,
    pub face: Option<usize>,
}

/// Rounded endpoints are used by the check tab, while rebuilding gates uses minimum summed distance.
pub fn unused_shared_edges(map: &NgpMap, used: &HashSet<(usize, usize)>) -> Vec<UnusedBoundary> {
    let key = |v: Vector3| [v.x, v.y, v.z].map(|n| (n / GATE_TOLERANCE).round_ties_even() as i32);
    let mut by_ends: IndexMap<_, Vec<(usize, i16, usize)>> = IndexMap::new();
    for (m, mesh) in map.ngp.meshes.iter().enumerate() {
        for (i, edge) in mesh.edges.iter().enumerate() {
            if edge.face1 != ids::NONE || used.contains(&(m, i)) {
                continue;
            }
            let Some([a, b]) = ends(mesh, edge) else { continue };
            let (a, b) = (key(a), key(b));
            let entries = by_ends.entry((a.min(b), a.max(b))).or_default();
            if let Some(last) = entries.last_mut().filter(|e| e.0 == m) {
                last.2 += 1
            } else {
                entries.push((m, edge.face0, 1))
            }
        }
    }
    let mut pairs = BTreeMap::new();
    for entries in by_ends.values() {
        for (i, &(a, f, p)) in entries.iter().enumerate() {
            for &(b, _, q) in &entries[i + 1..] {
                let pair =
                    pairs.entry((a, b)).or_insert(UnusedBoundary { a, b, count: 0, face: usize::try_from(f).ok() });
                pair.count += p * q;
            }
        }
    }
    pairs.into_values().collect()
}
