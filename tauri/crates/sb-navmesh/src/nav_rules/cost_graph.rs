//! Bloodborne, DS3 and Sekiro keep a graph over clusters of touching faces beside the navmesh.

use std::collections::{BTreeSet, HashSet};

use sb_havok::{HavokDocument, ObjectId};
use sb_hkgeom::nav::{DirectedGraph, NavMesh};
use sb_io::{Error, Result, Vector3, Vector4};

use crate::nav_model::edit::cost_graphs;
use crate::nav_model::mesh::{edge, edges_of};
use crate::nav_model::queue::PriorityQueue;
use crate::nav_model::NavMeshExt;

pub const CLUSTER_FACES: usize = 16;

pub fn graph_of(document: &HavokDocument) -> Option<ObjectId> {
    cost_graphs(document).first().copied()
}

fn centre(mesh: &NavMesh, face: usize, vertices: Option<&[Vector3]>) -> Result<Vector3> {
    let Some(vertices) = vertices else { return mesh.face_centre(face) };
    let f = &mesh.faces[face];
    let mut sum = Vector3::ZERO;
    for k in edges_of(f) {
        let index = edge(mesh, k)?.a;
        sum += *vertices.get(index as usize).ok_or_else(|| Error::invalid_data("Missing original vertex"))?;
    }
    Ok(if f.num_edges > 0 { sum / f.num_edges as f32 } else { sum })
}

/// Each node belongs to the nearest face in its cluster.
pub fn node_faces(graph: &DirectedGraph, mesh: &NavMesh, vertices: Option<&[Vector3]>) -> Result<Vec<Option<usize>>> {
    let mut faces = vec![None; graph.nodes.len()];
    let mut best = vec![f32::MAX; graph.nodes.len()];
    for (f, face) in mesh.faces.iter().enumerate() {
        let c = face.cluster_index as usize;
        if c >= graph.nodes.len() || c >= graph.positions.len() {
            continue;
        }
        let d = centre(mesh, f, vertices)?.distance(graph.positions[c].xyz());
        if d < best[c] {
            best[c] = d;
            faces[c] = Some(f);
        }
    }
    Ok(faces)
}

/// Move nodes with their faces and preserve the detour factor of every affected edge.
pub fn follow_moved_vertices(graph: &mut DirectedGraph, mesh: &NavMesh, before: &[Vector3]) -> Result<()> {
    let old = graph.positions.clone();
    for (n, f) in node_faces(graph, mesh, Some(before))?.into_iter().enumerate() {
        let Some(f) = f else { continue };
        let next = mesh.face_centre(f)?;
        if next != centre(mesh, f, Some(before))? {
            graph.positions[n] = next.extend(old[n].w);
        }
    }
    for (n, node) in graph.nodes.iter().enumerate() {
        let range = node.start_edge_index as usize..node.start_edge_index.wrapping_add(node.num_edges) as usize;
        let edges = graph.edges.get_mut(range).ok_or_else(|| Error::invalid_data("Bad graph edge range"))?;
        for edge in edges {
            let t = edge.target as usize;
            if t >= old.len() {
                continue;
            }
            let old_n = *old.get(n).ok_or_else(|| Error::invalid_data("Missing graph position"))?;
            if old_n == graph.positions[n] && old[t] == graph.positions[t] {
                continue;
            }
            let was = old_n.xyz().distance(old[t].xyz());
            let now = graph.positions[n].xyz().distance(graph.positions[t].xyz());
            edge.cost = if was > 1e-4 { edge.cost * now / was } else { now };
        }
    }
    Ok(())
}

fn neighbours(mesh: &NavMesh, f: usize) -> Result<Vec<usize>> {
    let mut list = Vec::new();
    for k in edges_of(&mesh.faces[f]) {
        // The game uses only plain indices here, not packed section/face links.
        let opposite = edge(mesh, k)?.opposite_face as usize;
        if opposite < mesh.faces.len() {
            list.push(opposite)
        }
    }
    Ok(list)
}

/// Grow clusters from the first unassigned face. At equal distances the .NET quaternary heap decides priority.
pub fn rebuild(mesh: &mut NavMesh, cluster_faces: usize) -> Result<DirectedGraph> {
    let count = mesh.faces.len();
    let centres = (0..count).map(|f| mesh.face_centre(f)).collect::<Result<Vec<_>>>()?;
    let links = (0..count).map(|f| neighbours(mesh, f)).collect::<Result<Vec<_>>>()?;
    let mut cluster = vec![usize::MAX; count];
    let mut clusters = 0;
    for seed in 0..count {
        if cluster[seed] != usize::MAX {
            continue;
        }
        let id = clusters;
        clusters += 1;
        cluster[seed] = id;
        let mut members = 1;
        let mut frontier = PriorityQueue::new();
        for &n in &links[seed] {
            frontier.push(n, centres[n].distance(centres[seed]));
        }
        while members < cluster_faces {
            let Some((f, _)) = frontier.pop() else { break };
            if cluster[f] != usize::MAX {
                continue;
            }
            cluster[f] = id;
            members += 1;
            for &n in &links[f] {
                if cluster[n] == usize::MAX {
                    frontier.push(n, centres[n].distance(centres[seed]));
                }
            }
        }
    }
    if clusters > i16::MAX as usize + 1 {
        return Err(Error::invalid_data("Too many navigation clusters"));
    }
    let mut positions = vec![Vector4::ZERO; clusters];
    let mut sums = vec![Vector3::ZERO; clusters];
    let mut counts = vec![0usize; clusters];
    for (f, &c) in cluster.iter().enumerate() {
        mesh.faces[f].cluster_index = c as i16;
        sums[c] += centres[f];
        counts[c] += 1;
    }
    let mut best = vec![f32::MAX; clusters];
    let mut touching = vec![BTreeSet::new(); clusters];
    for (f, &c) in cluster.iter().enumerate() {
        let d = centres[f].distance(sums[c] / counts[c] as f32);
        if d < best[c] {
            best[c] = d;
            positions[c] = centres[f].extend(0.0);
        }
        for &n in &links[f] {
            if cluster[n] != c {
                touching[c].insert(cluster[n]);
            }
        }
    }
    let edges: Vec<_> = touching
        .into_iter()
        .enumerate()
        .map(|(c, targets)| {
            targets.into_iter().map(|t| (t as i32, positions[c].xyz().distance(positions[t].xyz()))).collect()
        })
        .collect();
    Ok(DirectedGraph::new(positions, &edges))
}

/// The specific validation failure, for the issue list shared with the C# editor.
pub fn check(graph: &DirectedGraph, mesh: &NavMesh) -> Result<Option<String>> {
    let nodes = graph.nodes.len();
    if mesh.faces.is_empty() {
        return Ok((nodes != 0).then(|| format!("{nodes} nodes for an empty mesh")));
    }
    let mut count = 0;
    for (f, face) in mesh.faces.iter().enumerate() {
        let c = face.cluster_index;
        if c as usize >= nodes {
            return Ok(Some(format!("face {f} is in cluster {c}, of {nodes} nodes")));
        }
        count = count.max(c as usize + 1);
    }
    if count != nodes {
        return Ok(Some(format!("{nodes} nodes for {count} clusters")));
    }
    let positions = graph.positions.len();
    if positions != nodes {
        return Ok(Some(format!("{positions} positions for {nodes} nodes")));
    }
    let mut touching = HashSet::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        for n in neighbours(mesh, f)? {
            let t = mesh.faces[n].cluster_index;
            if t != face.cluster_index {
                touching.insert((face.cluster_index as usize, t as usize));
            }
        }
    }
    let mut edges = HashSet::new();
    for (n, node) in graph.nodes.iter().enumerate() {
        let start = node.start_edge_index;
        let end = start.wrapping_add(node.num_edges);
        if start < 0 || end > graph.edges.len() as i32 {
            return Ok(Some(format!("node {n}'s edges are out of range")));
        }
        for k in start..end {
            edges.insert((n, graph.edges[k as usize].target as usize));
        }
    }
    Ok((edges != touching).then(|| {
        format!(
            "{} edges between clusters that don't touch, {} touching pairs without an edge",
            edges.difference(&touching).count(),
            touching.difference(&edges).count()
        )
    }))
}
