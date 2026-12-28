//! Rebuild only changed meshes. The order of edge creation, gate matching and gate links determines on-disk IDs.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use sb_io::{Error, Result, Vector3};
use sb_nav::ngp::{ids, Edge, Gate, GateLink, Mesh, SplitNode};
use sb_nav::Ngp;

use super::{corners, edge_of, ends, finite, flags, indices, side_of, GATE_TOLERANCE, MAX_ELEMENTS, MAX_MESHES};

const LEAF_FACES: usize = 16;
const MAX_DEPTH: usize = 10;
const MAX_GATES: usize = 1024;

pub fn rebuild(source: &Ngp, changed: &[usize], keep_topology: bool) -> Result<Ngp> {
    apply(source.clone(), changed, keep_topology)
}

pub(crate) fn apply(mut ngp: Ngp, changed: &[usize], keep_topology: bool) -> Result<Ngp> {
    if changed.iter().any(|&i| i >= ngp.meshes.len()) {
        return Err(Error::invalid_data("Mesh outside NGP"));
    }
    if ngp.meshes.len() > MAX_MESHES {
        return Err(Error::invalid_data("NGP supports at most 128 meshes"));
    }
    let changed: HashSet<_> = changed.iter().copied().collect();
    let map = ngp.map_index();
    ngp.map_id = ids::map(map);
    for (m, mesh) in ngp.meshes.iter_mut().enumerate() {
        mesh.id = ids::mesh(map, m as u32);
        if changed.contains(&m) {
            rebuild_mesh(mesh, keep_topology)?
        }
    }
    rebuild_gates(&mut ngp, &changed)?;
    Ok(ngp)
}

fn element_limit() -> Error {
    Error::invalid_data("NGP mesh exceeds 15-bit element limit")
}
fn invalid_vertex() -> Error {
    Error::invalid_data("Invalid NGP vertex reference or position")
}

pub fn rebuild_mesh(mesh: &mut Mesh, keep_topology: bool) -> Result<()> {
    if mesh.vertices.len() > MAX_ELEMENTS || mesh.faces.len() > MAX_ELEMENTS {
        return Err(element_limit());
    }
    if !mesh.vertices.is_empty() {
        if !mesh.vertices.iter().copied().all(finite) {
            return Err(invalid_vertex());
        }
        (mesh.bounding_box_min, mesh.bounding_box_max) = crate::nav_rules::bounds(mesh.vertices.iter().copied());
    }
    mesh.face_flags.resize(mesh.faces.len(), flags::DEFAULT_LEVEL);
    if !keep_topology || mesh.edges.is_empty() {
        build_edges(mesh)?
    }
    mesh.split_tree_root = build_tree(mesh)?;
    Ok(())
}

/// The first triangle encountering an undirected edge owns side 0. The low bit of a half-edge selects the side.
pub fn build_edges(mesh: &mut Mesh) -> Result<()> {
    if mesh.faces.len() > MAX_ELEMENTS {
        return Err(element_limit());
    }
    let mut edges: Vec<Edge> = Vec::new();
    let mut index: HashMap<(i16, i16), usize> = HashMap::new();
    let mut halves = Vec::with_capacity(mesh.faces.len());
    let mut triangles = HashSet::with_capacity(mesh.faces.len());
    for (f, face) in mesh.faces.iter().enumerate() {
        let v = indices(face);
        let mut key = v;
        key.sort_unstable();
        if !triangles.insert(key) {
            return Err(Error::invalid_data("Repeated NGP face"));
        }
        let mut h = [0; 3];
        for k in 0..3 {
            let (a, b) = (v[k], v[(k + 1) % 3]);
            if a as usize >= mesh.vertices.len() || a == b {
                return Err(invalid_vertex());
            }
            let key = (a.min(b), a.max(b));
            if let Some(&i) = index.get(&key) {
                let edge = &mut edges[i];
                // Vanilla files can have three faces sharing one edge. Extra faces use side 1 while the first
                // two faces retain their ownership and neighbour rings (NavigationNgpRebuild.BuildEdges).
                if edge.face1 == ids::NONE {
                    edge.face1 = f as i16;
                }
                h[k] = (i as u16) << 1 | 1;
            } else {
                let i = edges.len();
                if i >= MAX_ELEMENTS {
                    return Err(element_limit());
                }
                index.insert(key, i);
                edges.push(Edge { vertex_a: a, vertex_b: b, face0: f as i16, ..Default::default() });
                h[k] = (i as u16) << 1;
            }
        }
        halves.push(h);
    }
    for (f, (face, h)) in mesh.faces.iter_mut().zip(halves).enumerate() {
        [face.half_edge1, face.half_edge2, face.half_edge3] = h;
        for k in 0..3 {
            let e = &mut edges[edge_of(h[k])];
            let next = edge_of(h[(k + 1) % 3]) as i16;
            let prev = edge_of(h[(k + 2) % 3]) as i16;
            if side_of(h[k]) == 0 && e.face0 == f as i16 {
                e.face0_next = next;
                e.face0_prev = prev
            } else if side_of(h[k]) == 1 && e.face1 == f as i16 {
                e.face1_next = next;
                e.face1_prev = prev
            }
        }
    }
    mesh.edges = edges;
    Ok(())
}

pub fn build_tree(mesh: &Mesh) -> Result<SplitNode> {
    if mesh.faces.len() > MAX_ELEMENTS {
        return Err(element_limit());
    }
    let mut bounds = Vec::with_capacity(mesh.faces.len());
    for i in 0..mesh.faces.len() {
        let [a, b, c] = corners(mesh, i).ok_or_else(invalid_vertex)?;
        bounds.push(((a + b + c) / 3., a.min(b.min(c)), a.max(b.max(c))));
    }
    fn build(bounds: &[(Vector3, Vector3, Vector3)], faces: Vec<i16>, depth: usize) -> SplitNode {
        let axis = |v: Vector3| if depth.is_multiple_of(2) { v.x } else { v.z };
        let sum: f64 = faces.iter().map(|&i| f64::from(axis(bounds[i as usize].0))).sum();
        let split = if faces.is_empty() { 0. } else { (sum / faces.len() as f64) as f32 };
        let mut node = SplitNode { split, ..Default::default() };
        if faces.len() > LEAF_FACES && depth < MAX_DEPTH {
            let left: Vec<_> = faces.iter().copied().filter(|&i| axis(bounds[i as usize].2) > split).collect();
            let right: Vec<_> = faces.iter().copied().filter(|&i| axis(bounds[i as usize].1) <= split).collect();
            if !left.is_empty() && !right.is_empty() && left.len() < faces.len() && right.len() < faces.len() {
                node.left = Some(Box::new(build(bounds, left, depth + 1)));
                node.right = Some(Box::new(build(bounds, right, depth + 1)));
                return node;
            }
        }
        node.face_indices = (!faces.is_empty()).then_some(faces);
        node
    }
    Ok(build(&bounds, (0..mesh.faces.len() as i16).collect(), 0))
}

struct Spec {
    a: usize,
    b: usize,
    edges_a: Vec<usize>,
    edges_b: Vec<usize>,
    position: Option<Vector3>,
}

fn existing_gates(ngp: &Ngp, changed: &HashSet<usize>) -> Vec<Spec> {
    let mut specs = Vec::new();
    for gate in &ngp.gates {
        let a = ids::mesh_of(gate.mesh_a_id) as usize;
        let b = ids::mesh_of(gate.mesh_b_id) as usize;
        if a >= ngp.meshes.len()
            || b >= ngp.meshes.len()
            || changed.contains(&a)
            || changed.contains(&b)
            || gate.edge_count <= 0
        {
            continue;
        }
        let refs = |start: i16| {
            let start = usize::try_from(start).ok()?;
            let refs = ngp.gate_edge_refs.get(start..start + gate.edge_count as usize)?;
            Some(refs.iter().map(|&r| ids::index_of(r) as usize).collect::<Vec<_>>())
        };
        if let (Some(edges_a), Some(edges_b)) = (refs(gate.side_a_edge_start), refs(gate.side_b_edge_start)) {
            specs.push(Spec { a, b, edges_a, edges_b, position: Some(gate.position) });
        }
    }
    specs
}

fn rebuild_gates(ngp: &mut Ngp, changed: &HashSet<usize>) -> Result<()> {
    let mut specs = existing_gates(ngp, changed);
    if !changed.is_empty() {
        specs.extend(find_gates(ngp, changed)?)
    }
    if specs.len() > MAX_GATES {
        return Err(Error::invalid_data("NGP supports at most 1024 gates"));
    }
    specs.sort_by_key(|s| (s.a, s.b, s.edges_a.iter().copied().min()));
    let map = ngp.map_index();
    let mut by_mesh = vec![Vec::new(); ngp.meshes.len()];
    ngp.gates.clear();
    ngp.gate_edge_refs.clear();
    for (g, s) in specs.iter().enumerate() {
        let start = ngp.gate_edge_refs.len();
        if start + s.edges_a.len() > i16::MAX as usize {
            return Err(Error::invalid_data("NGP gate edge list exceeds its 16-bit offset"));
        }
        let position = if let Some(position) = s.position {
            position
        } else {
            let mesh = &ngp.meshes[s.a];
            let [a, b] = ends(mesh, &mesh.edges[s.edges_a[0]]).ok_or_else(invalid_vertex)?;
            (a + b) / 2.
        };
        ngp.gates.push(Gate {
            position,
            id: ids::gate(map, s.a as u32, s.b as u32, g as u32),
            edge_count: s.edges_a.len() as i32,
            side_a_edge_start: start as i16,
            side_b_edge_start: (start + s.edges_a.len()) as i16,
            mesh_a_id: ids::mesh(map, s.a as u32),
            mesh_b_id: ids::mesh(map, s.b as u32),
            ..Default::default()
        });
        for (m, edges) in [(s.a, &s.edges_a), (s.b, &s.edges_b)] {
            ngp.gate_edge_refs.extend(edges.iter().map(|&i| ids::edge_ref(map, m as u32, i as u32)));
            by_mesh[m].push(g);
        }
    }
    ngp.mesh_gate_indices.clear();
    for (mesh, gates) in ngp.meshes.iter_mut().zip(&by_mesh) {
        mesh.gate_count = gates.len() as i16;
        mesh.gate_start = if gates.is_empty() { -1 } else { ngp.mesh_gate_indices.len() as i16 };
        ngp.mesh_gate_indices.extend(gates.iter().map(|&i| i as i16));
    }
    ngp.gate_links.clear();
    for (g, (gate, s)) in ngp.gates.iter_mut().zip(&specs).enumerate() {
        let start = ngp.gate_links.len();
        for (m, side) in [(s.a, gate.side_a_edge_start), (s.b, gate.side_b_edge_start)] {
            for &other in &by_mesh[m] {
                if g != other {
                    ngp.gate_links.push(GateLink {
                        edge_ref: ngp.gate_edge_refs[side as usize],
                        target_gate: other as i32,
                        cost: f32::MAX,
                    });
                }
            }
        }
        gate.link_count = (ngp.gate_links.len() - start) as i16;
        gate.link_start = if gate.link_count == 0 {
            -1
        } else {
            i16::try_from(start).map_err(|_| Error::invalid_data("NGP gate links exceed their 16-bit offsets"))?
        };
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Boundary {
    mesh: usize,
    edge: usize,
    points: [Vector3; 2],
}

/// Compare both orientations. Match the closest pair first, breaking ties by mesh and original edge index.
fn find_gates(ngp: &Ngp, changed: &HashSet<usize>) -> Result<Vec<Spec>> {
    let cell = |v: Vector3| [v.x, v.y, v.z].map(|c| (c / GATE_TOLERANCE).floor() as i32);
    let mut by_cell: HashMap<_, Vec<Boundary>> = HashMap::new();
    let mut candidates = Vec::new();
    for (m, mesh) in ngp.meshes.iter().enumerate() {
        let mut boundary = Vec::new();
        for (e, edge) in mesh.edges.iter().enumerate().filter(|(_, e)| e.face1 == ids::NONE) {
            let points = ends(mesh, edge).ok_or_else(invalid_vertex)?;
            let [a, b] = points;
            // Every eligible pair has its first point of one side near either point of the other.
            for [x, y, z] in [cell(b), cell(a)] {
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            let near = [x.wrapping_add(dx), y.wrapping_add(dy), z.wrapping_add(dz)];
                            let Some(list) = by_cell.get(&near) else { continue };
                            for other in list {
                                if !(changed.contains(&m) || changed.contains(&other.mesh)) {
                                    continue;
                                }
                                let [p, q] = other.points;
                                let d = (a.distance(q) + b.distance(p)).min(a.distance(p) + b.distance(q));
                                if d <= GATE_TOLERANCE {
                                    // Coincident, collapsed edges can otherwise manufacture a quadratic allocation.
                                    if candidates.len() >= 4_000_000 {
                                        return Err(Error::invalid_data("Too many overlapping NGP boundary edges"));
                                    }
                                    candidates.push((d, other.mesh, other.edge, m, e))
                                }
                            }
                        }
                    }
                }
            }
            boundary.push(Boundary { mesh: m, edge: e, points });
        }
        for edge in boundary {
            by_cell.entry(cell(edge.points[0])).or_default().push(edge);
        }
    }
    candidates.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut used = HashSet::new();
    let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (_, a, ea, b, eb) in candidates {
        if used.contains(&(a, ea)) || used.contains(&(b, eb)) {
            continue;
        }
        used.extend([(a, ea), (b, eb)]);
        groups.entry((a, b)).or_default().push((ea, eb));
    }
    let mut specs = Vec::new();
    for ((a, b), pairs) in groups {
        collect_runs(&ngp.meshes[a], a, b, pairs, &mut specs)
    }
    Ok(specs)
}

/// One gate per connected component of the matched edges. The first side determines both orders.
fn collect_runs(mesh: &Mesh, a: usize, b: usize, pairs: Vec<(usize, usize)>, specs: &mut Vec<Spec>) {
    let mut by_vertex: HashMap<i16, Vec<usize>> = HashMap::new();
    let mut opposite = HashMap::new();
    let vertices = |i: usize| [mesh.edges[i].vertex_a, mesh.edges[i].vertex_b];
    for (ea, eb) in pairs {
        opposite.insert(ea, eb);
        for v in vertices(ea) {
            by_vertex.entry(v).or_default().push(ea)
        }
    }
    let mut left: BTreeSet<_> = opposite.keys().copied().collect();
    while let Some(first) = left.pop_first() {
        let mut stack = vec![first];
        let mut run = BTreeSet::new();
        while let Some(i) = stack.pop() {
            run.insert(i);
            for v in vertices(i) {
                for &next in &by_vertex[&v] {
                    if left.remove(&next) {
                        stack.push(next)
                    }
                }
            }
        }
        let start =
            run.iter().find(|&&i| vertices(i).iter().any(|v| by_vertex[v].len() == 1)).copied().unwrap_or(first);
        let mut edges_a = Vec::with_capacity(run.len());
        let mut current = Some(start);
        while let Some(i) = current {
            run.remove(&i);
            edges_a.push(i);
            current = vertices(i).iter().flat_map(|v| by_vertex[v].iter()).filter(|j| run.contains(j)).min().copied();
        }
        edges_a.extend(run);
        let edges_b = edges_a.iter().map(|i| opposite[i]).collect();
        specs.push(Spec { a, b, edges_a, edges_b, position: None });
    }
}
