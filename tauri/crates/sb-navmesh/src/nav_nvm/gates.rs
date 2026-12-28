//! A gate is a connected component of flagged triangles. Edges store the entire component at each end.

use std::collections::HashSet;

use indexmap::{IndexMap, IndexSet};
use sb_io::{Error, Result, Vector3};
use sb_nav::nvm::triangle_flags::GATE;
use sb_nav::{Mcg, Mcp, Nvm};

use super::edit::{add_edge, position};
use super::{boxes, centre, edges, neighbours, with_connections_of, with_flags, NvmMap};

fn gates(map: &NvmMap, room: usize) -> Result<Vec<(usize, Vector3)>> {
    let Some(nvm) = map.nvm(room) else { return Ok(Vec::new()) };
    let world = &map.rooms[room].part.world;
    nvm.triangles
        .iter()
        .enumerate()
        .filter(|(_, t)| t.flags & GATE != 0)
        .map(|(i, _)| Ok((i, centre(nvm, i)?.transform(world))))
        .collect()
}

pub fn gate_triangles_near(map: &NvmMap, room: usize, point: Vector3, within: f32) -> Result<Vec<i32>> {
    let Some(nvm) = map.nvm(room) else { return Ok(Vec::new()) };
    let mut best = None;
    let mut distance = within;
    for (i, centre) in gates(map, room)? {
        let d = centre.distance(point);
        if d <= distance {
            distance = d;
            best = Some(i);
        }
    }
    let Some(first) = best else { return Ok(Vec::new()) };
    let mut stack = vec![first];
    let mut seen = HashSet::from([first]);
    while let Some(t) = stack.pop() {
        for n in neighbours(&nvm.triangles[t]).map(|i| i as usize) {
            if nvm.triangles.get(n).is_some_and(|t| t.flags & GATE != 0) && seen.insert(n) {
                stack.push(n);
            }
        }
    }
    let mut indices: Vec<_> = seen.into_iter().map(|i| i as i32).collect();
    indices.sort_unstable();
    Ok(indices)
}

pub fn open_edges(map: &NvmMap, room: usize) -> Vec<(usize, Vector3, Vector3)> {
    let mut result = Vec::new();
    let Some(nvm) = map.nvm(room) else { return result };
    let world = &map.rooms[room].part.world;
    for (i, t) in nvm.triangles.iter().enumerate() {
        for (other, (a, b)) in neighbours(t).into_iter().zip(edges(t)) {
            if other >= 0 {
                continue;
            }
            if let (Some(a), Some(b)) = (nvm.vertices.get(a as usize), nvm.vertices.get(b as usize)) {
                result.push((i, a.transform(world), b.transform(world)));
            }
        }
    }
    result
}

/// Paint both sides of every shared boundary. Shared files are only copied once even when placed several times.
pub fn mark_gates(map: &NvmMap, room: usize, tolerance: f32) -> Result<(IndexMap<String, Nvm>, usize)> {
    if !tolerance.is_finite() || tolerance < 0. {
        return Err(Error::invalid_data("Invalid NVM gate tolerance"));
    }
    let mut result = IndexMap::new();
    let Some(nvm) = map.nvm(room) else { return Ok((result, 0)) };
    let Some(file) = map.rooms[room].file.as_deref() else { return Ok((result, 0)) };
    let mine = open_edges(map, room);
    let bounds = |i: usize, nvm: &Nvm| {
        boxes::placed(nvm.root_box.min_value_corner, nvm.root_box.max_value_corner, &map.rooms[i].part.world)
    };
    let (lo, hi) = bounds(room, nvm);
    let mut flags: IndexMap<&str, IndexSet<usize>> = IndexMap::new();
    for (i, other) in map.rooms.iter().enumerate() {
        if i == room {
            continue;
        }
        let (Some(nvm), Some(name)) = (map.nvm(i), other.file.as_deref()) else { continue };
        let (min, max) = bounds(i, nvm);
        if lo.x > max.x + tolerance
            || min.x > hi.x + tolerance
            || lo.z > max.z + tolerance
            || min.z > hi.z + tolerance
            || lo.y > max.y + tolerance
            || min.y > hi.y + tolerance
        {
            continue;
        }
        let theirs = open_edges(map, i);
        for &(t, a, b) in &mine {
            for &(u, c, d) in &theirs {
                if (a.distance(c) <= tolerance && b.distance(d) <= tolerance)
                    || (a.distance(d) <= tolerance && b.distance(c) <= tolerance)
                {
                    flags.entry(file).or_default().insert(t);
                    flags.entry(name).or_default().insert(u);
                }
            }
        }
    }
    let mut marked = 0;
    for (name, triangles) in flags {
        let nvm = &map.files[name];
        let changes: Vec<_> = triangles
            .into_iter()
            .filter_map(|t| {
                let flags = nvm.triangles[t].flags;
                (flags & GATE == 0).then_some((t, flags | GATE))
            })
            .collect();
        if !changes.is_empty() {
            marked += changes.len();
            result.insert(name.to_owned(), with_flags(nvm, changes)?);
        }
    }
    Ok((result, marked))
}

pub fn with_edge_gates_found(map: &NvmMap, mcg: &Mcg, room: usize) -> Result<Mcg> {
    let mut copy = mcg.clone();
    if let Some(index) = map.mcp_index(room) {
        for e in copy.edges.iter_mut().filter(|e| e.mcp_room_index as usize == index) {
            let gates = |i| gate_triangles_near(map, room, position(mcg, i as usize)?, 2.);
            e.unk_indices_a = gates(e.node_index_a)?;
            e.unk_indices_b = gates(e.node_index_b)?;
        }
    }
    Ok(copy)
}

pub fn nodes_on_gates(map: &NvmMap, room: usize, within: f32) -> Result<Vec<usize>> {
    let Some(mcg) = &map.mcg else { return Ok(Vec::new()) };
    let gates = gates(map, room)?;
    Ok(mcg
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, node)| gates.iter().any(|(_, g)| g.distance(node.position) <= within).then_some(i))
        .collect())
}

pub fn with_room_linked(map: &NvmMap, room: usize, within: f32) -> Result<(Option<Mcp>, Option<Mcg>, usize)> {
    let (Some(mcp), Some(mut mcg), Some(index)) = (&map.mcp, map.mcg.clone(), map.mcp_index(room)) else {
        return Ok((map.mcp.clone(), map.mcg.clone(), 0));
    };
    let nodes = nodes_on_gates(map, room, within)?;
    let mut added = 0;
    let pairs: HashSet<_> = mcg
        .edges
        .iter()
        .filter(|e| e.mcp_room_index as usize == index)
        .map(|e| (e.node_index_a.min(e.node_index_b) as usize, e.node_index_a.max(e.node_index_b) as usize))
        .collect();
    for (i, &a) in nodes.iter().enumerate() {
        for &b in &nodes[i + 1..] {
            if !pairs.contains(&(a, b)) {
                let cost = mcg.nodes[a].position.distance(mcg.nodes[b].position);
                add_edge(map, &mut mcg, a, b, index, cost)?;
                added += 1;
            }
        }
    }
    Ok((Some(with_connections_of(mcp, &mcg, index)), Some(mcg), added))
}
