//! Everything in an NGP that follows from its meshes: bounds, edges, trees, gates and all numbers, made as in the games'
//! files.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use sb_io::{Error, Result, Vector3};
use sb_nav::ngp::{ids, Edge, Gate, GateLink, Mesh, SplitNode};
use sb_nav::Ngp;

use super::flags::DEFAULT_LEVEL;
use super::geometry::{corners, vertices_of};
use crate::nav_model::{compare_floats, min};
use crate::nav_rules::moving::bounds;

/// The most faces that a node of the tree has, unless it can't be split.
const LEAF_FACES: usize = 16;
const MAX_DEPTH: usize = 10;

/// How far the ends of two edges may be apart in all for a gate.
pub const GATE_TOLERANCE: f32 = 0.05;

/// Makes an NGP whole after its meshes have changed. Changed meshes get new bounds, trees and edges, or keep their edges with
/// `keeps_edges`. Gates between unchanged meshes stay, and the others are found again. An NGP that can't be made whole,
/// because a face or an edge has a vertex that isn't there, is an error and stays as it was.
pub fn rebuild(ngp: &mut Ngp, changed: &BTreeSet<usize>, keeps_edges: bool) -> Result<()> {
    check(ngp, changed, keeps_edges)?;
    let map = ngp.map_index();
    ngp.map_id = ids::map(map);
    for (m, mesh) in ngp.meshes.iter_mut().enumerate() {
        mesh.id = ids::mesh(map, m as u32);
        if changed.contains(&m) {
            rebuild_mesh(mesh, keeps_edges);
        }
    }
    rebuild_gates(ngp, changed);
    Ok(())
}

/// Moves the vertices of meshes, by their numbers.
pub fn set_vertices(ngp: &mut Ngp, vertices: &BTreeMap<usize, Vec<Vector3>>) -> Result<()> {
    let mut moved = ngp.clone();
    for (&mesh, positions) in vertices {
        let mesh = moved.meshes.get_mut(mesh).ok_or_else(|| Error::invalid_data("The mesh isn't there."))?;
        mesh.vertices.iter_mut().zip(positions).for_each(|(vertex, &position)| *vertex = position);
    }
    rebuild(&mut moved, &vertices.keys().copied().collect(), true)?;
    *ngp = moved;
    Ok(())
}

fn check(ngp: &Ngp, changed: &BTreeSet<usize>, keeps_edges: bool) -> Result<()> {
    for (m, mesh) in ngp.meshes.iter().enumerate() {
        let is_changed = changed.contains(&m);
        if is_changed && mesh.faces.iter().any(|face| corners(face, &mesh.vertices).is_none()) {
            return Err(Error::invalid_data(format!("Mesh {m} has a face with a vertex that isn't there.")));
        }
        let gets_edges = is_changed && (!keeps_edges || mesh.edges.is_empty());
        if !gets_edges && mesh.edges.iter().any(|edge| ends(mesh, edge).is_none()) {
            return Err(Error::invalid_data(format!("Mesh {m} has an edge with a vertex that isn't there.")));
        }
    }
    Ok(())
}

/// The ends of an edge. `None` if one isn't there.
pub(crate) fn ends(mesh: &Mesh, edge: &Edge) -> Option<[Vector3; 2]> {
    let vertex = |v: i16| mesh.vertices.get(usize::try_from(v).ok()?).copied();
    Some([vertex(edge.vertex_a)?, vertex(edge.vertex_b)?])
}

fn rebuild_mesh(mesh: &mut Mesh, keeps_edges: bool) {
    if !mesh.vertices.is_empty() {
        (mesh.bounding_box_min, mesh.bounding_box_max) = bounds(&mesh.vertices);
    }
    mesh.face_flags.resize(mesh.faces.len(), DEFAULT_LEVEL);
    if !keeps_edges || mesh.edges.is_empty() {
        build_edges(mesh);
    }
    mesh.split_tree_root = build_tree(mesh);
}

/// Makes the edges of the faces. An edge has two faces: a third one on it counts as the second side, but isn't named.
fn build_edges(mesh: &mut Mesh) {
    let mut edges: Vec<Edge> = Vec::new();
    let mut known = HashMap::new();
    for (f, face) in mesh.faces.iter_mut().enumerate() {
        let f = f as i16;
        let [a, b, c] = vertices_of(face);
        let [first, second, third] = [(a, b), (b, c), (c, a)].map(|(a, b)| {
            let next = edges.len();
            let e = *known.entry((a.min(b), a.max(b))).or_insert(next);
            if e == next {
                edges.push(Edge { vertex_a: a, vertex_b: b, face0: f, ..Edge::default() });
                return (e << 1) as u16;
            }
            if edges[e].face1 == ids::NONE && edges[e].face0 != f {
                edges[e].face1 = f;
            }
            (e << 1 | 1) as u16
        });
        (face.half_edge1, face.half_edge2, face.half_edge3) = (first, second, third);
    }
    for (f, face) in mesh.faces.iter().enumerate() {
        let halves = [face.half_edge1, face.half_edge2, face.half_edge3];
        for k in 0..3 {
            let Some(edge) = edges.get_mut(usize::from(halves[k] >> 1)) else { continue };
            let [next, previous] = [1, 2].map(|by| (halves[(k + by) % 3] >> 1) as i16);
            if halves[k] & 1 == 0 && edge.face0 == f as i16 {
                (edge.face0_next, edge.face0_prev) = (next, previous);
            } else if halves[k] & 1 == 1 && edge.face1 == f as i16 {
                (edge.face1_next, edge.face1_prev) = (next, previous);
            }
        }
    }
    mesh.edges = edges;
}

/// Splits the faces along X and Z in turn, at the mean of their centres. A face on both sides is in both.
fn build_tree(mesh: &Mesh) -> SplitNode {
    let faces: Vec<_> = mesh.faces.iter().filter_map(|face| corners(face, &mesh.vertices)).collect();
    let all = (0..faces.len()).collect();
    split(&faces, all, 0)
}

fn split(corners: &[[Vector3; 3]], faces: Vec<usize>, depth: usize) -> SplitNode {
    let axis = |v: Vector3| if depth.is_multiple_of(2) { v.x } else { v.z };
    let centre = |[a, b, c]: [Vector3; 3]| (a + b + c) / 3.0;
    let sum: f64 = faces.iter().map(|&f| f64::from(axis(centre(corners[f])))).sum();
    let mut node = SplitNode::default();
    if !faces.is_empty() {
        node.split = (sum / faces.len() as f64) as f32;
    }
    if faces.len() > LEAF_FACES && depth < MAX_DEPTH {
        let ends = |f: usize| bounds(&corners[f]);
        let left: Vec<_> = faces.iter().copied().filter(|&f| axis(ends(f).1) > node.split).collect();
        let right: Vec<_> = faces.iter().copied().filter(|&f| axis(ends(f).0) <= node.split).collect();
        if [&left, &right].iter().all(|side| !side.is_empty() && side.len() < faces.len()) {
            node.left = Some(Box::new(split(corners, left, depth + 1)));
            node.right = Some(Box::new(split(corners, right, depth + 1)));
            return node;
        }
    }
    node.face_indices = (!faces.is_empty()).then(|| faces.into_iter().map(|f| f as i16).collect());
    node
}

/// A gate before it has numbers.
struct GatePlan {
    meshes: [usize; 2],
    /// The edges of both meshes, in the same order
    edges: [Vec<u32>; 2],
    /// Where a kept one is. A new one is in the middle of its first edge
    position: Option<Vector3>,
}

fn rebuild_gates(ngp: &mut Ngp, changed: &BTreeSet<usize>) {
    let mut plans: Vec<_> = ngp.gates.iter().filter_map(|gate| kept(ngp, changed, gate)).collect();
    if !changed.is_empty() {
        plans.extend(find_gates(ngp, changed));
    }
    plans.sort_by_key(|plan| (plan.meshes, plan.edges[0].iter().min().copied()));

    let map = ngp.map_index();
    let mut gates_of = vec![Vec::new(); ngp.meshes.len()];
    (ngp.gates, ngp.gate_edge_refs) = (Vec::new(), Vec::new());
    for (g, plan) in plans.iter().enumerate() {
        let [a, b] = plan.meshes;
        let first = &ngp.meshes[a].edges[plan.edges[0][0] as usize];
        let middle = || ends(&ngp.meshes[a], first).map(|[a, b]| (a + b) / 2.0);
        let start = ngp.gate_edge_refs.len();
        let count = plan.edges[0].len();
        ngp.gates.push(Gate {
            position: plan.position.or_else(middle).unwrap_or_default(),
            id: ids::gate(map, a as u32, b as u32, g as u32),
            edge_count: count as i32,
            side_a_edge_start: start as i16,
            side_b_edge_start: (start + count) as i16,
            mesh_a_id: ids::mesh(map, a as u32),
            mesh_b_id: ids::mesh(map, b as u32),
            ..Gate::default()
        });
        for (&mesh, edges) in plan.meshes.iter().zip(&plan.edges) {
            ngp.gate_edge_refs.extend(edges.iter().map(|&edge| ids::edge_ref(map, mesh as u32, edge)));
            gates_of[mesh].push(g);
        }
    }

    ngp.mesh_gate_indices.clear();
    for (mesh, gates) in ngp.meshes.iter_mut().zip(&gates_of) {
        mesh.gate_count = gates.len() as i16;
        mesh.gate_start = if gates.is_empty() { -1 } else { ngp.mesh_gate_indices.len() as i16 };
        ngp.mesh_gate_indices.extend(gates.iter().map(|&g| g as i16));
    }

    // Each gate has a link to all others of its two meshes
    ngp.gate_links.clear();
    for (g, (gate, plan)) in ngp.gates.iter_mut().zip(&plans).enumerate() {
        let start = ngp.gate_links.len();
        for (mesh, edge) in plan.meshes.into_iter().zip([gate.side_a_edge_start, gate.side_b_edge_start]) {
            let Some(&edge_ref) = usize::try_from(edge).ok().and_then(|edge| ngp.gate_edge_refs.get(edge)) else {
                continue;
            };
            let others = gates_of[mesh].iter().filter(|&&other| other != g);
            ngp.gate_links.extend(others.map(|&other| GateLink {
                edge_ref,
                target_gate: other as i32,
                cost: f32::MAX,
            }));
        }
        gate.link_count = (ngp.gate_links.len() - start) as i16;
        gate.link_start = if gate.link_count == 0 { -1 } else { start as i16 };
    }
}

/// A gate between two unchanged meshes, whose edges are there.
fn kept(ngp: &Ngp, changed: &BTreeSet<usize>, gate: &Gate) -> Option<GatePlan> {
    let meshes = [gate.mesh_a_id, gate.mesh_b_id].map(|id| ids::mesh_of(id) as usize);
    if meshes.iter().any(|mesh| *mesh >= ngp.meshes.len() || changed.contains(mesh)) || gate.edge_count < 1 {
        return None;
    }
    let edges = |start: i16| {
        let start = usize::try_from(start).ok()?;
        let refs = ngp.gate_edge_refs.get(start..start.checked_add(gate.edge_count as usize)?)?;
        Some(refs.iter().map(|&edge| ids::index_of(edge)).collect::<Vec<_>>())
    };
    let edges = [edges(gate.side_a_edge_start)?, edges(gate.side_b_edge_start)?];
    let is_there = (edges[0][0] as usize) < ngp.meshes[meshes[0]].edges.len();
    is_there.then_some(GatePlan { meshes, edges, position: Some(gate.position) })
}

/// The open edges of a mesh, with their ends.
fn open_edges(mesh: &Mesh) -> impl Iterator<Item = (u32, [Vector3; 2])> + '_ {
    let open = (0..).zip(&mesh.edges).filter(|(_, edge)| edge.face1 == ids::NONE);
    open.filter_map(|(e, edge)| Some((e, ends(mesh, edge)?)))
}

/// The gates of changed meshes: runs of open edges that are where those of another mesh are.
fn find_gates(ngp: &Ngp, changed: &BTreeSet<usize>) -> Vec<GatePlan> {
    let cell = |v: Vector3| [v.x, v.y, v.z].map(|at| (at / GATE_TOLERANCE).floor() as i32);
    let mut by_cell = HashMap::<_, Vec<_>>::new();
    for (m, mesh) in ngp.meshes.iter().enumerate() {
        for (e, ends) in open_edges(mesh) {
            by_cell.entry(cell(ends[0])).or_default().push((m, e, ends));
        }
    }
    let mut found = Vec::new();
    for (m, mesh) in ngp.meshes.iter().enumerate() {
        for (e, [a, b]) in open_edges(mesh) {
            for near in [b, a] {
                let [x, y, z] = cell(near);
                for by in 0..27 {
                    let [dx, dy, dz] = [by / 9 - 1, by / 3 % 3 - 1, by % 3 - 1];
                    let cell = [x.wrapping_add(dx), y.wrapping_add(dy), z.wrapping_add(dz)];
                    for &(other, other_edge, [c, d]) in by_cell.get(&cell).into_iter().flatten() {
                        if other <= m || (!changed.contains(&m) && !changed.contains(&other)) {
                            continue;
                        }
                        let apart = min(a.distance(d) + b.distance(c), a.distance(c) + b.distance(d));
                        if apart <= GATE_TOLERANCE {
                            found.push((apart, m, e, other, other_edge));
                        }
                    }
                }
            }
        }
    }

    // Each edge is in one pair, the nearest first
    found.sort_by(|a, b| compare_floats(a.0, b.0).then_with(|| (a.1, a.2, a.3, a.4).cmp(&(b.1, b.2, b.3, b.4))));
    let mut used = HashSet::new();
    let mut pairs = BTreeMap::<_, BTreeMap<_, _>>::new();
    for (_, m, e, other, other_edge) in found {
        if !used.contains(&(m, e)) && !used.contains(&(other, other_edge)) {
            used.extend([(m, e), (other, other_edge)]);
            pairs.entry([m, other]).or_default().insert(e, other_edge);
        }
    }

    let mut plans = Vec::new();
    for (meshes, mut pairs) in pairs {
        while let Some(&first) = pairs.keys().next() {
            let run = take_run(&ngp.meshes[meshes[0]], &mut pairs, first);
            let (own, others) = run.into_iter().unzip();
            plans.push(GatePlan { meshes, edges: [own, others], position: None });
        }
    }
    plans
}

/// Takes the pairs out whose edges hang together with one, in their order along the way. It begins at the end with the lower
/// number, and what a fork leaves over comes last.
fn take_run(mesh: &Mesh, pairs: &mut BTreeMap<u32, u32>, first: u32) -> Vec<(u32, u32)> {
    let vertices = |e: u32| [mesh.edges[e as usize].vertex_a, mesh.edges[e as usize].vertex_b];
    let mut left: BTreeSet<_> = pairs.keys().copied().collect();
    left.remove(&first);
    let mut run = vec![first];
    let mut next = 0;
    while let Some(&e) = run.get(next) {
        let beside: Vec<_> =
            left.iter().copied().filter(|&o| vertices(o).iter().any(|v| vertices(e).contains(v))).collect();
        beside.iter().for_each(|e| _ = left.remove(e));
        run.extend(beside);
        next += 1;
    }
    run.sort_unstable();

    let mut at = HashMap::<_, Vec<_>>::new();
    for &e in &run {
        vertices(e).into_iter().for_each(|v| at.entry(v).or_default().push(e));
    }
    let end = run.iter().copied().find(|&e| vertices(e).iter().any(|v| at[v].len() == 1));
    let mut current = end.or(run.first().copied());
    let mut ordered = Vec::new();
    while let Some(e) = current {
        ordered.push(e);
        let beside = vertices(e).into_iter().flat_map(|v| &at[&v]);
        current = beside.copied().filter(|e| !ordered.contains(e)).min();
    }
    run.retain(|e| !ordered.contains(e));
    ordered.extend(run);
    ordered.into_iter().filter_map(|e| Some((e, pairs.remove(&e)?))).collect()
}
