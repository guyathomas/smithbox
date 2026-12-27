//! The cost graph that each navmesh file of DS3, BB and SDT has beside its mesh, for long paths.
//!
//! In all of the game's files each face names its cluster, of about 15 faces, and the graph has one node for each. A node is
//! exactly at the centre of one of its faces, mostly the one nearest to the middle of them all. There is an edge each way
//! between every two clusters that touch, whose cost is the same both ways and a little more than the distance.

use std::collections::{BTreeSet, HashSet};

use sb_havok::HavokDocument;
use sb_hkgeom::nav::{DirectedGraph, NavMesh};
use sb_io::{Result, Vector3};

use crate::nav_model::edit::cost_graphs;
use crate::nav_model::mesh::{edge, edges_of};
use crate::nav_model::queue::PriorityQueue;
use crate::nav_model::{NavMeshExt, NO_FACE};

/// How many faces a rebuilt cluster has at most, as in SDT.
pub const CLUSTER_FACES: usize = 16;

/// The graph of a file, if its game has them.
pub fn of(document: &HavokDocument) -> Result<Option<DirectedGraph>> {
    cost_graphs(document).first().map(|&id| DirectedGraph::read(&document.objects, id)).transpose()
}

/// For each node the face of its cluster that it is at. `None` for a node without faces.
pub fn node_faces(graph: &DirectedGraph, mesh: &NavMesh) -> Result<Vec<Option<usize>>> {
    let mut best = vec![(None, f32::MAX); graph.nodes.len()];
    for (f, face) in mesh.faces.iter().enumerate() {
        let Ok(cluster) = usize::try_from(face.cluster_index) else { continue };
        let (Some(best), Some(position)) = (best.get_mut(cluster), graph.positions.get(cluster)) else { continue };
        let distance = mesh.face_centre(f)?.distance(position.xyz());
        if distance < best.1 {
            *best = (Some(f), distance);
        }
    }
    Ok(best.into_iter().map(|(face, _)| face).collect())
}

/// Moves the nodes with their faces after vertices moved, and scales the costs of their edges. `before` is the mesh as it
/// was, with the same faces.
pub fn follow_moved_vertices(graph: &mut DirectedGraph, mesh: &NavMesh, before: &NavMesh) -> Result<()> {
    let old = graph.positions.clone();
    for (n, face) in node_faces(graph, before)?.into_iter().enumerate() {
        let Some(face) = face else { continue };
        let centre = mesh.face_centre(face)?;
        if centre != before.face_centre(face)? {
            graph.positions[n] = centre.extend(old[n].w);
        }
    }
    let DirectedGraph { positions, nodes, edges } = graph;
    for (n, node) in nodes.iter().enumerate() {
        for e in node.start_edge_index..node.start_edge_index.saturating_add(node.num_edges) {
            let edge = usize::try_from(e).ok().and_then(|e| edges.get_mut(e));
            let edge = edge.ok_or_else(|| sb_io::Error::invalid_data(format!("The cost graph has no edge {e}.")))?;
            let t = edge.target as usize;
            if t >= old.len() || n >= old.len() || (positions[n] == old[n] && positions[t] == old[t]) {
                continue;
            }
            let was = old[n].xyz().distance(old[t].xyz());
            let now = positions[n].xyz().distance(positions[t].xyz());
            edge.cost = if was > 1e-4 { edge.cost * now / was } else { now };
        }
    }
    Ok(())
}

/// Makes new clusters of a mesh, grown from the lowest face without one to the nearest faces, and their graph.
pub fn rebuild(mesh: &mut NavMesh, cluster_faces: usize) -> Result<DirectedGraph> {
    let centres = (0..mesh.faces.len()).map(|f| mesh.face_centre(f)).collect::<Result<Vec<_>>>()?;
    let neighbours = (0..mesh.faces.len()).map(|f| neighbours(mesh, f)).collect::<Result<Vec<_>>>()?;
    let mut cluster: Vec<Option<usize>> = vec![None; centres.len()];
    let mut count = 0;
    for seed in 0..centres.len() {
        if cluster[seed].is_some() {
            continue;
        }
        let id = Some(count);
        count += 1;
        cluster[seed] = id;
        let mut members = 1;
        let mut frontier = PriorityQueue::new();
        for &n in &neighbours[seed] {
            frontier.push(n, centres[n].distance(centres[seed]));
        }
        while members < cluster_faces {
            let Some((f, _)) = frontier.pop() else { break };
            if cluster[f].is_some() {
                continue;
            }
            cluster[f] = id;
            members += 1;
            for &n in neighbours[f].iter().filter(|&&n| cluster[n].is_none()) {
                frontier.push(n, centres[n].distance(centres[seed]));
            }
        }
    }
    let cluster: Vec<_> = cluster.into_iter().flatten().collect();
    for (face, &cluster) in mesh.faces.iter_mut().zip(&cluster) {
        face.cluster_index = cluster as i16;
    }

    let mut middles = vec![(Vector3::ZERO, 0); count];
    for (&c, &centre) in cluster.iter().zip(&centres) {
        middles[c].0 += centre;
        middles[c].1 += 1;
    }
    let mut positions = vec![(Vector3::ZERO, f32::MAX); count];
    for (&c, &centre) in cluster.iter().zip(&centres) {
        let distance = centre.distance(middles[c].0 / middles[c].1 as f32);
        if distance < positions[c].1 {
            positions[c] = (centre, distance);
        }
    }

    let mut touching = vec![BTreeSet::new(); count];
    for (f, neighbours) in neighbours.iter().enumerate() {
        touching[cluster[f]].extend(neighbours.iter().map(|&n| cluster[n]).filter(|&other| other != cluster[f]));
    }
    let edges: Vec<Vec<_>> = (touching.iter().enumerate())
        .map(|(c, others)| others.iter().map(|&t| (t as i32, positions[c].0.distance(positions[t].0))).collect())
        .collect();
    Ok(DirectedGraph::new(positions.into_iter().map(|(at, _)| at.extend(0.0)).collect(), &edges))
}

/// The faces of the mesh beside a face, once for each edge.
fn neighbours(mesh: &NavMesh, face: usize) -> Result<Vec<usize>> {
    let mut result = Vec::new();
    for k in edges_of(&mesh.faces[face]) {
        let other = edge(mesh, k)?.opposite_face;
        if other != NO_FACE && (other as usize) < mesh.faces.len() {
            result.push(other as usize);
        }
    }
    Ok(result)
}

/// What doesn't fit between a graph and its mesh, for a person that reports it.
pub fn check(graph: &DirectedGraph, mesh: &NavMesh) -> Result<Option<String>> {
    let count = graph.nodes.len();
    if mesh.faces.is_empty() {
        return Ok((count != 0).then(|| format!("{count} nodes for an empty mesh")));
    }
    let mut clusters = 0;
    for (f, face) in mesh.faces.iter().enumerate() {
        let c = i64::from(face.cluster_index);
        if !(0..count as i64).contains(&c) {
            return Ok(Some(format!("face {f} is in cluster {c}, of {count} nodes")));
        }
        clusters = clusters.max(c + 1);
    }
    if clusters != count as i64 {
        return Ok(Some(format!("{count} nodes for {clusters} clusters")));
    }
    if graph.positions.len() != count {
        return Ok(Some(format!("{} positions for {count} nodes", graph.positions.len())));
    }

    let mut touching = HashSet::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        let others = neighbours(mesh, f)?.into_iter().map(|n| i32::from(mesh.faces[n].cluster_index));
        let own = i32::from(face.cluster_index);
        touching.extend(others.filter(|&other| other != own).map(|other| (own, other)));
    }
    let mut edges = HashSet::new();
    for (n, node) in graph.nodes.iter().enumerate() {
        let (start, end) =
            (i64::from(node.start_edge_index), i64::from(node.start_edge_index) + i64::from(node.num_edges));
        if start < 0 || end > graph.edges.len() as i64 {
            return Ok(Some(format!("node {n}'s edges are out of range")));
        }
        edges.extend((start..end).map(|e| (n as i32, graph.edges[e as usize].target as i32)));
    }
    let (extra, missing) = (edges.difference(&touching).count(), touching.difference(&edges).count());
    Ok((extra + missing > 0)
        .then(|| format!("{extra} edges between clusters that don't touch, {missing} touching pairs without an edge")))
}
