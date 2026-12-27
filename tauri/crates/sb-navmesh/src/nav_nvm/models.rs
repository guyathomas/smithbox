//! Models and rooms of a map as a whole: an NVM from polygons, its name, its room in the MCP and the MCG, the gates where
//! two NVMs meet, and the nodes of the graph.
//!
//! As in the games' files, triangles are wound to face up, the binder is sorted by name with IDs in a row, and two rooms
//! with a node in common are connected in the MCP, in order.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use sb_containers::binder::{BinderFile, Bnd3, FileFlags};
use sb_containers::{write_file, DcxType};
use sb_io::{Matrix4x4, Result, Vector3};
use sb_nav::mcg::Node;
use sb_nav::mcp::Room;
use sb_nav::nvm::{triangle_flags, Triangle};
use sb_nav::{Mcg, Mcp, Nvm};

use super::edit::{add_edge, gate_triangles_near, remove_edge};
use super::geometry::{centre, edges_of, is_gate, neighbours_mut, neighbours_of, placed_box, room_box};
use super::{boxes, NvmMap, NvmRoom};
use crate::nav_model::reader::file_stem;

/// Makes an NVM from polygons that share corners at the same places. Triangles without an area are left out.
pub fn from_polygons(polygons: &[Vec<Vector3>], big_endian: bool, padding: f32) -> Nvm {
    let mut nvm = Nvm { big_endian, ..Nvm::default() };
    let mut known = HashMap::new();
    for polygon in polygons {
        let mut vertex = |&at: &Vector3| {
            // 0 and -0 are the same place
            let key = [at.x, at.y, at.z].map(|value| (value + 0.0).to_bits());
            *known.entry(key).or_insert_with(|| {
                nvm.vertices.push(at);
                nvm.vertices.len() as i32 - 1
            })
        };
        let all: Vec<_> = polygon.iter().filter(|_| polygon.len() >= 3).map(&mut vertex).collect();
        let next = all.iter().cycle().skip(1);
        let corners: Vec<_> = all.iter().zip(next).filter(|(a, b)| a != b).map(|(&a, _)| a).collect();
        if corners.len() < 3 {
            continue;
        }
        for pair in corners[1..].windows(2) {
            let [a, b, c] = [corners[0], pair[0], pair[1]].map(|v| nvm.vertices[v as usize]);
            let normal = (b - a).cross(c - a);
            if normal.length_squared() < 1e-12 {
                continue;
            }
            let (b, c) = if normal.y < 0.0 { (pair[1], pair[0]) } else { (pair[0], pair[1]) };
            nvm.triangles.push(Triangle {
                vertex_index1: corners[0],
                vertex_index2: b,
                vertex_index3: c,
                edge_index1: -1,
                edge_index2: -1,
                edge_index3: -1,
                obstacle_count: 0,
                flags: 0,
            });
        }
    }
    link_neighbours(&mut nvm);
    boxes::rebuild(&mut nvm, padding);
    nvm
}

/// Turns triangles, each three corners in a row, the other way round if more of their area faces down than up.
pub fn facing_up(triangles: &mut [Vector3]) {
    let (mut up, mut down) = (0.0, 0.0);
    for t in triangles.as_chunks::<3>().0 {
        let y = (t[1] - t[0]).cross(t[2] - t[0]).y;
        if y > 0.0 {
            up += y;
        } else {
            down -= y;
        }
    }
    if down > up {
        triangles.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
    }
}

/// Which triangle is across each edge. An edge of three triangles or more joins none of them.
pub fn link_neighbours(nvm: &mut Nvm) {
    let mut by_edge = HashMap::<_, Vec<_>>::new();
    for (t, triangle) in nvm.triangles.iter().enumerate() {
        for (slot, [a, b]) in edges_of(triangle).into_iter().enumerate() {
            by_edge.entry((a.min(b), a.max(b))).or_default().push((t, slot));
        }
    }
    for triangle in &mut nvm.triangles {
        neighbours_mut(triangle).into_iter().for_each(|neighbour| *neighbour = -1);
    }
    for sides in by_edge.values() {
        if let &[(t, slot), (u, other_slot)] = sides.as_slice() {
            *neighbours_mut(&mut nvm.triangles[t])[slot] = u as i32;
            *neighbours_mut(&mut nvm.triangles[u])[other_slot] = t as i32;
        }
    }
}

/// Writes changed files of the map into its binder. Added ones come after the others, or where their name belongs in a
/// binder sorted by name.
pub fn update_binder(
    binder: &mut Bnd3,
    map: &NvmMap,
    edited: &[String],
    added: &[String],
    removed: &[String],
) -> Result<()> {
    let has = |names: &[String], name: &str| names.iter().any(|other| other.eq_ignore_ascii_case(name));
    let full = |file: &BinderFile| file.name.clone().unwrap_or_default();
    let key = |file: &BinderFile| full(file).to_uppercase();
    let data =
        |name: &str| map.file_named(name).map(|file| write_file(&*map.files[file].nvm, DcxType::None)).transpose();

    let files = &mut binder.files;
    let first_id = files.iter().map(|file| file.id).min().unwrap_or(0);
    let is_sorted = files.is_sorted_by_key(key);
    let (flags, folder) = match files.first() {
        Some(file) => {
            let name = full(file);
            (file.flags, name[..name.rfind(['\\', '/']).map_or(0, |i| i + 1)].to_owned())
        }
        None => (FileFlags::FLAG1, map.profile.binder_folder(&map.map_id)),
    };

    files.retain(|file| !has(removed, file_stem(&full(file))));
    for file in files.iter_mut() {
        let name = full(file);
        let name = file_stem(&name);
        if has(edited, name) && !has(added, name) {
            if let Some(data) = data(name)? {
                file.bytes = data;
            }
        }
    }
    for name in added {
        if files.iter().any(|file| file_stem(&full(file)).eq_ignore_ascii_case(name)) {
            continue;
        }
        if let Some(data) = data(name)? {
            files.push(BinderFile::new(flags, -1, Some(format!("{folder}{name}.nvm")), data));
        }
    }
    if added.is_empty() && removed.is_empty() {
        return Ok(());
    }
    if is_sorted {
        files.sort_by_cached_key(key);
    }
    for (id, file) in (first_id..).zip(files) {
        file.id = id;
    }
    Ok(())
}

/// The names of a new model and its file: the number after the highest one, or the lowest free one if there is none after
/// it. `taken` are models that the map's parts don't use. `None` if all are taken or the map's ID isn't mAA_BB_….
pub fn new_names(map: &NvmMap, taken: &[String]) -> Option<(String, String)> {
    let mut parts = map.map_id.get(1..)?.split('_');
    let (area, block) = (parts.next()?, parts.next()?.parse::<i32>().ok()?);
    let models = map.rooms.iter().map(|room| &room.model_name);
    let known: Vec<_> = models.chain(taken).chain(map.files.iter().map(|file| &file.name)).collect();
    let number = |name: &&String| {
        let digits = name.strip_prefix(['n', 'N'])?.get(..4)?;
        digits.bytes().all(|c| c.is_ascii_digit()).then(|| digits.parse::<i32>().ok())?
    };
    let first = known.iter().filter_map(number).max().map_or(0, |highest| highest + 1);
    (first..=9999).chain(0..first).find_map(|n| {
        let model = format!("n{n:04}B{block}");
        let file = if map.profile.big_endian { model.clone() } else { format!("{model}A{area}") };
        let is_free = known.iter().all(|name| !name.eq_ignore_ascii_case(&model)) && map.file_named(&file).is_none();
        is_free.then_some((model, file))
    })
}

/// Makes a room in the MCP for a part that comes after the map's others. Rooms of other maps move up, in the MCG too.
pub fn add_room(map: &mut NvmMap, nvm: &Nvm, world: &Matrix4x4) {
    let Some(mcp) = &mut map.mcp else { return };
    let at = mcp.rooms.iter().rposition(|room| room.map_id == map.map_uid).map_or(0, |last| last + 1);
    for index in mcp.rooms.iter_mut().flat_map(|room| &mut room.connected_room_indices) {
        *index += i32::from(*index >= at as i32);
    }
    let here = world.translation();
    let (low, high) = if nvm.vertices.is_empty() { (here, here) } else { room_box(nvm, world, 1.0, 1.0) };
    let room = Room {
        map_id: map.map_uid,
        local_index: map.rooms.len() as i32,
        bounding_box_min: low,
        bounding_box_max: high,
        connected_room_indices: Vec::new(),
    };
    mcp.rooms.insert(at, room);
    for edge in map.mcg.iter_mut().flat_map(|mcg| &mut mcg.edges) {
        edge.mcp_room_index += i32::from(edge.mcp_room_index >= at as i32);
    }
}

/// Removes a room from the MCP, and its edges from the MCG. Later rooms move down.
pub fn remove_room(map: &mut NvmMap, room: usize) {
    let (Some(at), Some(mcp)) = (map.mcp_room_of(room).filter(|_| room < map.rooms.len()), &mut map.mcp) else {
        return;
    };
    mcp.rooms.remove(at);
    let at = at as i32;
    for other in &mut mcp.rooms {
        let is_later = other.map_id == map.map_uid && other.local_index > room as i32;
        other.local_index -= i32::from(is_later);
        other.connected_room_indices.retain(|&index| index != at);
        other.connected_room_indices.iter_mut().for_each(|index| *index -= i32::from(*index > at));
    }
    let Some(mcg) = &mut map.mcg else { return };
    remove_edges(mcg, |edge| edge.mcp_room_index == at);
    mcg.edges.iter_mut().for_each(|edge| edge.mcp_room_index -= i32::from(edge.mcp_room_index > at));
}

fn remove_edges(mcg: &mut Mcg, is_removed: impl Fn(&sb_nav::mcg::Edge) -> bool) {
    for edge in (0..mcg.edges.len()).rev() {
        if is_removed(&mcg.edges[edge]) {
            remove_edge(mcg, edge);
        }
    }
}

/// The edges of a room without a triangle across them: the triangle, and the ends in the world.
pub fn open_edges(room: &NvmRoom, nvm: &Nvm) -> Vec<(usize, [Vector3; 2])> {
    let place = |v: i32| Some(nvm.vertices.get(usize::try_from(v).ok()?)?.transform(&room.world));
    let open = nvm.triangles.iter().enumerate().flat_map(|(t, triangle)| {
        let edges = edges_of(triangle).into_iter().zip(neighbours_of(triangle));
        edges.filter(|&(_, neighbour)| neighbour < 0).map(move |(edge, _)| (t, edge))
    });
    open.filter_map(|(t, [a, b])| Some((t, [place(a)?, place(b)?]))).collect()
}

/// Marks the triangles of a room, and of the rooms beside it, whose open edges are at the same place as gates. Returns how
/// many weren't gates before.
pub fn mark_gates(map: &mut NvmMap, room: usize, tolerance: f32) -> usize {
    let Some(nvm) = map.nvm(room) else { return 0 };
    let this = &map.rooms[room];
    let mine = open_edges(this, nvm);
    let (low, high) = placed_box(nvm, &this.world);
    let mut found = BTreeSet::new();
    for (i, other, nvm) in map.meshes().filter(|&(i, ..)| i != room) {
        let (other_low, other_high) = placed_box(nvm, &other.world);
        let is_apart = |axis: fn(Vector3) -> f32| {
            axis(low) > axis(other_high) + tolerance || axis(other_low) > axis(high) + tolerance
        };
        if is_apart(|v| v.x) || is_apart(|v| v.z) || is_apart(|v| v.y) {
            continue;
        }
        let theirs = open_edges(other, nvm);
        let is_near = |a: Vector3, b: Vector3| a.distance(b) <= tolerance;
        for &(t, [a, b]) in &mine {
            for &(u, [c, d]) in &theirs {
                if (is_near(a, c) && is_near(b, d)) || (is_near(a, d) && is_near(b, c)) {
                    found.extend([(this.file, t), (map.rooms[i].file, u)]);
                }
            }
        }
    }
    let mut marked = 0;
    for (file, triangle) in found {
        let Some(file) = file.map(|file| &mut map.files[file].nvm) else { continue };
        if !is_gate(&file.triangles[triangle]) {
            Arc::make_mut(file).triangles[triangle].flags |= triangle_flags::GATE;
            marked += 1;
        }
    }
    marked
}

/// Finds the gate triangles at the ends of all edges through a room again, after its NVM is another one.
pub fn find_edge_gates(map: &mut NvmMap, room: usize) {
    let (Some(index), Some(mcg)) = (map.mcp_room_of(room), &map.mcg) else { return };
    let gates = |node: i32| {
        let node = usize::try_from(node).ok().and_then(|node| mcg.nodes.get(node));
        node.map_or_else(Vec::new, |node| gate_triangles_near(map, room, node.position))
    };
    let edges = mcg.edges.iter().enumerate().filter(|(_, edge)| edge.mcp_room_index == index as i32);
    let found: Vec<_> = edges.map(|(e, edge)| (e, gates(edge.node_index_a), gates(edge.node_index_b))).collect();
    let Some(mcg) = &mut map.mcg else { return };
    for (e, a, b) in found {
        (mcg.edges[e].unk_indices_a, mcg.edges[e].unk_indices_b) = (a, b);
    }
}

/// Adds a node without edges.
pub fn add_node(mcg: &mut Mcg, position: Vector3) {
    mcg.nodes.push(Node { position, unk18: -1, unk1c: 0, ..Node::default() });
}

/// Removes a node with its edges. Later nodes move down.
pub fn remove_node(mcg: &mut Mcg, node: usize) {
    let index = node as i32;
    remove_edges(mcg, |edge| edge.node_index_a == index || edge.node_index_b == index);
    mcg.nodes.remove(node);
    let edges = mcg.edges.iter_mut().flat_map(|edge| [&mut edge.node_index_a, &mut edge.node_index_b]);
    let nodes = mcg.nodes.iter_mut();
    let named = nodes.flat_map(|node| node.connected_node_indices.iter_mut().chain([&mut node.unk18]));
    edges.chain(named).for_each(|other| *other -= i32::from(*other > index));
}

/// The nodes near the gate triangles of a room.
pub fn nodes_on_gates(map: &NvmMap, room: usize, within: f32) -> Vec<usize> {
    let (Some(mcg), Some(nvm)) = (&map.mcg, map.nvm(room)) else { return Vec::new() };
    let world = &map.rooms[room].world;
    let gates = nvm.triangles.iter().filter(|t| is_gate(t));
    let gates: Vec<_> = gates.filter_map(|t| Some(centre(t, &nvm.vertices)?.transform(world))).collect();
    let is_near = |node: &Node| gates.iter().any(|gate| gate.distance(node.position) <= within);
    mcg.nodes.iter().enumerate().filter(|(_, node)| is_near(node)).map(|(n, _)| n).collect()
}

/// Joins every two nodes near the gates of a room through it, where they aren't yet, at the cost of their distance, and
/// connects the room to others in the MCP. Returns how many edges were added.
pub fn link_room(map: &mut NvmMap, room: usize, within: f32) -> usize {
    let Some(index) = map.mcp_room_of(room).filter(|_| map.mcg.is_some()) else { return 0 };
    let nodes = nodes_on_gates(map, room, within);
    let mut added = 0;
    for (i, &a) in nodes.iter().enumerate() {
        for &b in &nodes[i + 1..] {
            let Some(mcg) = &map.mcg else { continue };
            let ends = [a as i32, b as i32];
            let is_same = |edge: &sb_nav::mcg::Edge| {
                let between = [edge.node_index_a, edge.node_index_b];
                edge.mcp_room_index == index as i32 && (between == ends || between == [ends[1], ends[0]])
            };
            if !mcg.edges.iter().any(is_same) {
                let cost = mcg.nodes[a].position.distance(mcg.nodes[b].position);
                add_edge(map, [a, b], index, cost);
                added += 1;
            }
        }
    }
    if let (Some(mcp), Some(mcg)) = (&mut map.mcp, &map.mcg) {
        connect_room(mcp, mcg, index);
    }
    added
}

/// Connects a room of the MCP, both ways, to every other one that has an edge at one of its nodes.
pub fn connect_room(mcp: &mut Mcp, mcg: &Mcg, room: usize) {
    if room >= mcp.rooms.len() {
        return;
    }
    let ends = |edge: &sb_nav::mcg::Edge| [edge.node_index_a, edge.node_index_b];
    let index = room as i32;
    let nodes: BTreeSet<_> = mcg.edges.iter().filter(|edge| edge.mcp_room_index == index).flat_map(ends).collect();
    let beside = mcg.edges.iter().filter(|edge| ends(edge).iter().any(|node| nodes.contains(node)));
    let others = beside.filter_map(|edge| usize::try_from(edge.mcp_room_index).ok());
    let others: BTreeSet<_> = others.filter(|&other| other != room && other < mcp.rooms.len()).collect();
    for other in others {
        let (has, is_known) = (
            mcp.rooms[room].connected_room_indices.contains(&(other as i32)),
            mcp.rooms[other].connected_room_indices.contains(&index),
        );
        if has && is_known {
            continue;
        }
        for (from, to, is_there) in [(room, other, has), (other, room, is_known)] {
            let connected = &mut mcp.rooms[from].connected_room_indices;
            if !is_there {
                connected.push(to as i32);
            }
            connected.sort_unstable();
        }
    }
}
