//! Report corrupt references in file order. A damaged triangle must not prevent checking the graph.

use std::collections::BTreeSet;

use sb_io::{Vector2, Vector3};
use sb_nav::nvm::triangle_flags::GATE;
use sb_nav::Nvm;

use super::{boxes, centre, corners, edges, indices, neighbours, NvmMap};
use crate::nav_model::{legacy_issue as add, NavIssue};

pub fn validate(map: &NvmMap) -> Vec<NavIssue> {
    let mut issues = Vec::new();
    let file = format!("{}.nvmbnd", map.map_id);
    for (room, r) in map.rooms.iter().enumerate() {
        if map.nvm(room).is_none() {
            add!(issues, Error, NvmPartFileMissing, file, Some(room), None, r.part.name, r.part.model);
        }
    }
    for (name, nvm) in &map.files {
        let room = map.rooms.iter().position(|r| r.file.as_ref() == Some(name));
        validate_nvm(name, nvm, room, &mut issues);
    }
    validate_mcp(map, &mut issues);
    validate_mcg(map, &mut issues);
    for issue in &mut issues {
        issue.map_id = Some(map.map_id.clone());
    }
    issues
}

fn validate_nvm(name: &str, nvm: &Nvm, room: Option<usize>, issues: &mut Vec<NavIssue>) {
    let file = format!("{name}.nvm");
    let vertices = nvm.vertices.len();
    let count = nvm.triangles.len();
    let mut valid_indices = true;
    for (i, t) in nvm.triangles.iter().enumerate() {
        if indices(t).iter().any(|&v| v as usize >= vertices) {
            let text = indices(t).map(|v| v.to_string()).join(", ");
            add!(issues, Error, NvmVertexRange, file, room, Some(i), i, text, vertices);
            valid_indices = false;
            continue;
        }
        for (n, (a, b)) in neighbours(t).into_iter().zip(edges(t)) {
            if n < 0 {
                continue;
            }
            let Some(other) = nvm.triangles.get(n as usize) else {
                add!(issues, Error, NvmNeighbourRange, file, room, Some(i), i, n, count);
                continue;
            };
            if !indices(other).contains(&a) || !indices(other).contains(&b) {
                add!(issues, Warning, NvmNeighbourNotShared, file, room, Some(i), i, n);
            }
            if !neighbours(other).contains(&(i as i32)) {
                add!(issues, Error, NvmNeighbourOneWay, file, room, Some(i), i, n);
            }
        }
    }
    let min = nvm.root_box.min_value_corner - Vector3::splat(1e-3);
    let max = nvm.root_box.max_value_corner + Vector3::splat(1e-3);
    let outside = nvm
        .vertices
        .iter()
        .filter(|v| v.x < min.x || v.y < min.y || v.z < min.z || v.x > max.x || v.y > max.y || v.z > max.z)
        .count();
    if outside > 0 {
        add!(issues, Error, NvmVertexOutsideRoot, file, room, None, outside);
    }
    if valid_indices {
        let mut found = vec![false; count];
        let mut extra = 0;
        let xz = |v: Vector3| Vector2::new(v.x, v.z);
        for leaf in boxes::leaves(&nvm.root_box) {
            for &t in &leaf.triangle_indices {
                let Ok(triangle) = corners(nvm, t as usize) else {
                    extra += 1;
                    continue;
                };
                found[t as usize] = true;
                if !boxes::touches(triangle.map(xz), xz(leaf.min_value_corner), xz(leaf.max_value_corner)) {
                    extra += 1;
                }
            }
        }
        if let Some(first) = found.iter().position(|&b| !b) {
            let missing = found.iter().filter(|&&b| !b).count();
            add!(issues, Error, NvmTriangleNotInTree, file, room, Some(first), missing);
        }
        if extra > 0 {
            add!(issues, Warning, NvmTreeExtraTriangle, file, room, None, extra);
        }
    }
    for e in &nvm.entities {
        let bad = e.triangle_indices.iter().filter(|&&t| t as usize >= count).count();
        if bad > 0 {
            add!(issues, Error, NvmEntityTriangleRange, file, room, None, e.entity_id, bad)
        }
    }
}

fn validate_mcp(map: &NvmMap, issues: &mut Vec<NavIssue>) {
    let file = format!("{}.mcp", map.map_id);
    let Some(mcp) = &map.mcp else {
        add!(issues, Warning, McpMissing, file, None, None);
        return;
    };
    let own = mcp.rooms.iter().filter(|r| r.map_id == map.map_uid).count();
    if own != map.rooms.len() {
        add!(issues, Error, McpRoomCount, file, None, None, own, map.rooms.len());
    }
    for (i, room) in mcp.rooms.iter().enumerate() {
        for &c in &room.connected_room_indices {
            let Some(other) = mcp.rooms.get(c as usize) else {
                add!(issues, Error, McpConnectionRange, file, None, None, i, c);
                continue;
            };
            if !other.connected_room_indices.contains(&(i as i32)) {
                add!(issues, Error, McpConnectionAsymmetric, file, None, None, i, c);
            }
        }
        let Some(r) = map.room_of_mcp(i) else { continue };
        let Some(nvm) = map.nvm(r) else { continue };
        let part = &map.rooms[r].part;
        let (lo, hi) = boxes::placed(nvm.root_box.min_value_corner, nvm.root_box.max_value_corner, &part.world);
        let min = room.bounding_box_min;
        let max = room.bounding_box_max;
        let fits = (lo.x - min.x).abs() < 0.1
            && (hi.x - max.x).abs() < 0.1
            && (lo.z - min.z).abs() < 0.1
            && (hi.z - max.z).abs() < 0.1
            && (-0.1..=3.).contains(&(lo.y - min.y))
            && (-0.1..=3.).contains(&(max.y - hi.y));
        if !fits {
            add!(issues, Warning, McpRoomBox, file, Some(r), None, i, part.name)
        }
    }
}

fn validate_mcg(map: &NvmMap, issues: &mut Vec<NavIssue>) {
    let file = format!("{}.mcg", map.map_id);
    let Some(mcg) = &map.mcg else {
        add!(issues, Warning, McgMissing, file, None, None);
        return;
    };
    let rooms = map.mcp.as_ref().map_or(i32::MAX as usize, |m| m.rooms.len());
    let mut own = BTreeSet::new();
    for (i, e) in mcg.edges.iter().enumerate() {
        let (a, b) = (e.node_index_a, e.node_index_b);
        let (Some(first), Some(last)) = (mcg.nodes.get(a as usize), mcg.nodes.get(b as usize)) else {
            add!(issues, Error, McgEdgeNodeRange, file, None, None, i, a, b);
            continue;
        };
        if e.map_id == map.map_uid {
            own.extend([a, b])
        }
        let room = e.mcp_room_index as usize;
        if room >= rooms {
            add!(issues, Error, McgEdgeRoomRange, file, None, None, format!("{a}-{b}"), e.mcp_room_index);
            continue;
        }
        if !first.connected_edge_indices.contains(&(i as i32)) || !last.connected_edge_indices.contains(&(i as i32)) {
            add!(issues, Error, McgNodeEdgeMismatch, file, None, None, format!("{a}-{b}"));
        }
        let Some(r) = map.room_of_mcp(room) else { continue };
        if let Some(nvm) = map.nvm(r) {
            if e.unk_indices_a.iter().chain(&e.unk_indices_b).any(|&t| t as usize >= nvm.triangles.len()) {
                add!(
                    issues,
                    Error,
                    McgEdgeTriangleRange,
                    file,
                    Some(r),
                    None,
                    format!("{a}-{b}"),
                    map.rooms[r].part.name
                );
            }
        }
    }
    for (n, node) in mcg.nodes.iter().enumerate() {
        let matches = node.connected_node_indices.len() == node.connected_edge_indices.len()
            && node.connected_edge_indices.iter().zip(&node.connected_node_indices).all(|(&edge, &other)| {
                mcg.edges.get(edge as usize).is_some_and(|e| {
                    (e.node_index_a == n as i32 && e.node_index_b == other)
                        || (e.node_index_b == n as i32 && e.node_index_a == other)
                })
            });
        if !matches {
            add!(issues, Error, McgNodeEdgeMismatch, file, None, None, format!("node {n}"))
        }
    }
    let mut gates = Vec::new();
    for (i, room) in map.rooms.iter().enumerate() {
        let Some(nvm) = map.nvm(i) else { continue };
        for (t, tri) in nvm.triangles.iter().enumerate() {
            if tri.flags & GATE != 0 {
                if let Ok(p) = centre(nvm, t) {
                    gates.push(p.transform(&room.part.world))
                }
            }
        }
    }
    for n in own {
        let position = mcg.nodes[n as usize].position;
        let nearest = gates.iter().map(|p| p.distance(position)).fold(f32::MAX, f32::min);
        if nearest > 5. {
            let text = if nearest == f32::MAX { "-".to_owned() } else { format!("{nearest:.1}") };
            add!(issues, Warning, McgNodeOffGate, file, None, None, n, text);
        }
    }
}
