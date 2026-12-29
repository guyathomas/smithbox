use std::collections::{BTreeSet, HashMap, HashSet};

use sb_nav::{
    nvm::{triangle_flags::GATE, Triangle},
    Mcg, Nvm,
};

use crate::nav_model::{EditError, EditResult};
use crate::nav_nvm::{boxes, edges, indices, model::set_neighbour, neighbours, NvmMap};

use super::{points, Change, Corner, BAD_FACE, BAD_FILE, BAD_VERTEX, DEGENERATE, EDGE_TAKEN, LAST_FACE, MIN_AREA};

fn key(a: i32, b: i32) -> (i32, i32) {
    (a.min(b), a.max(b))
}

/// Unlike Havok, NVM meshes can have either winding. Orient the new triangle opposite the first shared edge.
pub fn add_nvm(nvm: &Nvm, corners: [Corner; 3]) -> EditResult<(Nvm, Change)> {
    let [a, b, c] = points(&corners, |i| nvm.vertices.get(i).copied())?;
    let normal = (b - a).cross(c - a);
    if !normal.y.is_finite() || normal.y.abs() / 2. < MIN_AREA {
        return Err(DEGENERATE);
    }
    let mut on_edge = HashMap::<_, Vec<_>>::new();
    for (i, t) in nvm.triangles.iter().enumerate() {
        for (slot, (a, b)) in edges(t).into_iter().enumerate() {
            on_edge.entry(key(a, b)).or_default().push((i, slot));
        }
    }
    let mut order = if normal.y > 0. { [0, 1, 2] } else { [0, 2, 1] };
    for k in 0..3 {
        let (Corner::Existing(a), Corner::Existing(b)) = (corners[order[k]], corners[order[(k + 1) % 3]]) else {
            continue;
        };
        let Some(&[(other, _)]) = on_edge.get(&key(a as i32, b as i32)).map(Vec::as_slice) else { continue };
        let v = indices(&nvm.triangles[other]);
        if (0..3).any(|i| v[i] == a as i32 && v[(i + 1) % 3] == b as i32) {
            order.swap(1, 2)
        }
        break;
    }

    let mut copy = nvm.clone();
    let mut change = Change { face: nvm.triangles.len(), ..Default::default() };
    let vertex = corners.map(|corner| match corner {
        Corner::Existing(v) => v as i32,
        Corner::New(p) => {
            let index = copy.vertices.len();
            copy.vertices.push(p);
            change.new_vertices += 1;
            index as i32
        }
    });
    let [a, b, c] = order.map(|i| vertex[i]);
    let mut triangle = Triangle {
        vertex_index1: a,
        vertex_index2: b,
        vertex_index3: c,
        edge_index1: -1,
        edge_index2: -1,
        edge_index3: -1,
        ..Default::default()
    };
    for (slot, (a, b)) in edges(&triangle).into_iter().enumerate() {
        let Some(list) = on_edge.get(&key(a, b)) else { continue };
        let &[(other, s)] = list.as_slice() else { return Err(EDGE_TAKEN) };
        let adjacent = &mut copy.triangles[other];
        if neighbours(adjacent)[s] >= 0 {
            return Err(EDGE_TAKEN);
        }
        set_neighbour(adjacent, s, change.face as i32);
        set_neighbour(&mut triangle, slot, other as i32);
        change.joined += 1;
        if change.data_from.is_none() {
            change.data_from = Some(other);
            triangle.flags = adjacent.flags & !GATE;
        }
    }
    copy.triangles.push(triangle);
    boxes::rebuild_boxes(&mut copy, boxes::root_padding(nvm))?;
    Ok((copy, change))
}

/// Removing a triangle can affect every room using the file. Never orphan a gate mentioned by an MCG edge.
pub fn remove_nvm(map: &NvmMap, room: usize, face: usize) -> EditResult<(Nvm, Option<Mcg>, Change)> {
    let nvm = map.nvm(room).ok_or(BAD_FILE)?;
    let removed = indices(nvm.triangles.get(face).ok_or(BAD_FACE)?);
    if nvm.triangles.len() <= 1 {
        return Err(LAST_FACE);
    }
    let mut change = Change { face, removed_face: true, ..Default::default() };
    let mut graph = map.mcg.clone();
    let remap = |list: &mut Vec<i32>| {
        list.retain_mut(|t| {
            *t = change.face_map(*t);
            *t >= 0
        });
    };
    if let Some(graph) = &mut graph {
        let mut affected: Vec<_> = graph
            .edges
            .iter_mut()
            .filter(|e| {
                map.room_of_mcp(e.mcp_room_index as usize).is_some_and(|i| map.rooms[i].file == map.rooms[room].file)
            })
            .collect();
        if affected.iter().any(|e| e.unk_indices_a.iter().chain(&e.unk_indices_b).any(|&i| i >= face as i32)) {
            for e in &mut affected {
                for list in [&mut e.unk_indices_a, &mut e.unk_indices_b] {
                    if !list.is_empty() && list.iter().all(|&i| i == face as i32) {
                        return Err(EditError::Refused("MAP_Navigation_Face_Error_Mcg"));
                    }
                    remap(list);
                }
            }
        }
    }
    let mut copy = nvm.clone();
    copy.triangles.remove(face);
    for entity in &mut copy.entities {
        remap(&mut entity.triangle_indices)
    }
    for t in &mut copy.triangles {
        for (slot, n) in neighbours(t).into_iter().enumerate() {
            if n == face as i32 {
                change.opened += 1
            }
            set_neighbour(t, slot, change.face_map(n));
        }
    }
    let used: HashSet<_> = copy.triangles.iter().flat_map(indices).collect();
    let dropped: BTreeSet<_> = removed.into_iter().filter(|v| !used.contains(v)).collect();
    change.vertices_removed = dropped.len();
    for v in dropped.into_iter().rev() {
        if v as usize >= copy.vertices.len() {
            return Err(BAD_VERTEX);
        }
        copy.vertices.remove(v as usize);
        for t in &mut copy.triangles {
            for i in [&mut t.vertex_index1, &mut t.vertex_index2, &mut t.vertex_index3] {
                *i -= i32::from(*i > v)
            }
        }
    }
    boxes::rebuild_boxes(&mut copy, boxes::root_padding(nvm))?;
    Ok((copy, graph, change))
}
