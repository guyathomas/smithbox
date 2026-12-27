//! Checks a map's NVM files, MCP and MCG against what the games' files hold.

use std::collections::BTreeSet;

use sb_io::Vector3;
use sb_nav::{Mcg, Nvm};

use super::edit::is_beside;
use super::geometry::{centre, edges_of, is_gate, neighbours_of, placed_box, vertices_of};
use super::overlay::ends_of;
use super::{boxes, NvmMap};
use crate::nav_model::NavIssueCode::*;
use crate::nav_model::NavIssueSeverity::{Error, Warning};
use crate::nav_model::{NavIssue, NavIssueCode, NavIssueSeverity};

macro_rules! args {
    ($($arg:expr),* $(,)?) => { vec![$($arg.to_string()),*] };
}

/// The issues of one file.
struct Checker<'a> {
    map: &'a NvmMap,
    file: String,
    room: Option<usize>,
    issues: Vec<NavIssue>,
}

pub fn validate(map: &NvmMap) -> Vec<NavIssue> {
    let mut checker = Checker { map, file: format!("{}.nvmbnd", map.map_id), room: None, issues: Vec::new() };
    for (r, room) in map.rooms.iter().enumerate().filter(|(_, room)| room.file.is_none()) {
        checker.room = Some(r);
        checker.add(Error, NvmPartFileMissing, args![room.part_name, room.model_name]);
    }
    for (f, file) in map.files.iter().enumerate() {
        checker.room = map.rooms.iter().position(|room| room.file == Some(f));
        checker.file = format!("{}.nvm", file.name);
        checker.nvm(&file.nvm);
    }
    checker.room = None;
    checker.file = format!("{}.mcp", map.map_id);
    checker.mcp();
    checker.file = format!("{}.mcg", map.map_id);
    checker.mcg();
    checker.issues
}

impl Checker<'_> {
    fn add(&mut self, severity: NavIssueSeverity, code: NavIssueCode, args: Vec<String>) -> &mut NavIssue {
        let issue = NavIssue::new(severity, code, &self.file, args);
        self.issues.push(NavIssue { map_id: Some(self.map.map_id.clone()), room: self.room, ..issue });
        self.issues.last_mut().unwrap()
    }

    fn nvm(&mut self, nvm: &Nvm) {
        let (vertices, count) = (nvm.vertices.len(), nvm.triangles.len());
        let mut are_vertices_there = true;
        for (t, triangle) in nvm.triangles.iter().enumerate() {
            let corners = vertices_of(triangle);
            if corners.iter().any(|&v| usize::try_from(v).map_or(true, |v| v >= vertices)) {
                let [a, b, c] = corners;
                self.add(Error, NvmVertexRange, args![t, format!("{a}, {b}, {c}"), vertices]).face = Some(t);
                are_vertices_there = false;
                continue;
            }
            for (n, edge) in neighbours_of(triangle).into_iter().zip(edges_of(triangle)) {
                let Ok(neighbour) = usize::try_from(n) else { continue };
                let Some(other) = nvm.triangles.get(neighbour) else {
                    self.add(Error, NvmNeighbourRange, args![t, n, count]).face = Some(t);
                    continue;
                };
                if !edge.iter().all(|v| vertices_of(other).contains(v)) {
                    self.add(Warning, NvmNeighbourNotShared, args![t, n]).face = Some(t);
                }
                if !neighbours_of(other).contains(&(t as i32)) {
                    self.add(Error, NvmNeighbourOneWay, args![t, n]).face = Some(t);
                }
            }
        }
        let margin = Vector3::splat(1e-3);
        let (low, high) = (nvm.root_box.min_value_corner - margin, nvm.root_box.max_value_corner + margin);
        let is_outside =
            |v: &&Vector3| v.x < low.x || v.y < low.y || v.z < low.z || v.x > high.x || v.y > high.y || v.z > high.z;
        let outside = nvm.vertices.iter().filter(is_outside).count();
        if outside > 0 {
            self.add(Error, NvmVertexOutsideRoot, args![outside]);
        }
        if are_vertices_there {
            self.boxes(nvm);
        }
        for entity in &nvm.entities {
            let is_missing = |&&t: &&i32| usize::try_from(t).map_or(true, |t| t >= count);
            let missing = entity.triangle_indices.iter().filter(is_missing).count();
            if missing > 0 {
                self.add(Error, NvmEntityTriangleRange, args![entity.entity_id, missing]);
            }
        }
    }

    /// Every triangle is in a box, and only in those it touches.
    fn boxes(&mut self, nvm: &Nvm) {
        let mut is_in_box = vec![false; nvm.triangles.len()];
        let mut extra = 0;
        for leaf in boxes::leaves(&nvm.root_box) {
            for &t in &leaf.triangle_indices {
                let Some(t) = usize::try_from(t).ok().filter(|&t| t < is_in_box.len()) else {
                    extra += 1;
                    continue;
                };
                is_in_box[t] = true;
                extra += usize::from(!boxes::touches(nvm, t, leaf.min_value_corner, leaf.max_value_corner));
            }
        }
        if let Some(first) = is_in_box.iter().position(|is_in| !is_in) {
            let missing = is_in_box.iter().filter(|&&is_in| !is_in).count();
            self.add(Error, NvmTriangleNotInTree, args![missing]).face = Some(first);
        }
        if extra > 0 {
            self.add(Warning, NvmTreeExtraTriangle, args![extra]);
        }
    }

    fn mcp(&mut self) {
        let map = self.map;
        let Some(mcp) = &map.mcp else {
            self.add(Warning, McpMissing, Vec::new());
            return;
        };
        let own = mcp.rooms.iter().filter(|room| room.map_id == map.map_uid).count();
        if own != map.rooms.len() {
            self.add(Error, McpRoomCount, args![own, map.rooms.len()]);
        }
        for (i, room) in mcp.rooms.iter().enumerate() {
            for &c in &room.connected_room_indices {
                match usize::try_from(c).ok().and_then(|c| mcp.rooms.get(c)) {
                    None => self.add(Error, McpConnectionRange, args![i, c]),
                    Some(other) if !other.connected_room_indices.contains(&(i as i32)) => {
                        self.add(Error, McpConnectionAsymmetric, args![i, c])
                    }
                    Some(_) => continue,
                };
            }
            let part = map.room_of_mcp(i as i32);
            let Some((part, nvm)) = part.and_then(|part| Some((part, map.nvm(part)?))) else { continue };
            let (low, high) = placed_box(nvm, &map.rooms[part].world);
            let (room_low, room_high) = (room.bounding_box_min, room.bounding_box_max);
            let is_space = |space: f32| (-0.1..=3.0).contains(&space);
            let fits = is_beside((low, high), (room_low, room_high))
                && is_space(low.y - room_low.y)
                && is_space(room_high.y - high.y);
            if !fits {
                self.add(Warning, McpRoomBox, args![i, map.rooms[part].part_name]).room = Some(part);
            }
        }
    }

    fn mcg(&mut self) {
        let map = self.map;
        let Some(mcg) = &map.mcg else {
            self.add(Warning, McgMissing, Vec::new());
            return;
        };
        let rooms = map.mcp.as_ref().map_or(i32::MAX as usize, |mcp| mcp.rooms.len());
        for (e, edge) in mcg.edges.iter().enumerate() {
            let Some([a, b]) = ends_of(mcg, edge) else {
                self.add(Error, McgEdgeNodeRange, args![e, edge.node_index_a, edge.node_index_b]);
                continue;
            };
            // An edge is named by its nodes, so that its issues stay the same ones when another edge is removed
            let name = format!("{a}-{b}");
            if usize::try_from(edge.mcp_room_index).map_or(true, |room| room >= rooms) {
                self.add(Error, McgEdgeRoomRange, args![name, edge.mcp_room_index]);
                continue;
            }
            if [a, b].iter().any(|&node| !mcg.nodes[node].connected_edge_indices.contains(&(e as i32))) {
                self.add(Error, McgNodeEdgeMismatch, args![name]);
            }
            let room = map.room_of_mcp(edge.mcp_room_index);
            let Some((room, nvm)) = room.and_then(|room| Some((room, map.nvm(room)?))) else { continue };
            let mut triangles = edge.unk_indices_a.iter().chain(&edge.unk_indices_b);
            if triangles.any(|&t| usize::try_from(t).map_or(true, |t| t >= nvm.triangles.len())) {
                let args = args![name, map.rooms[room].part_name];
                self.add(Error, McgEdgeTriangleRange, args).room = Some(room);
            }
        }
        for (n, node) in mcg.nodes.iter().enumerate() {
            let (nodes, edges) = (&node.connected_node_indices, &node.connected_edge_indices);
            let is_between = |(&other, &e): (&i32, &i32)| {
                let edge = usize::try_from(e).ok().and_then(|e| mcg.edges.get(e));
                let n = n as i32;
                edge.map(|edge| [edge.node_index_a, edge.node_index_b])
                    .is_some_and(|ends| ends == [n, other] || ends == [other, n])
            };
            if nodes.len() != edges.len() || !nodes.iter().zip(edges).all(is_between) {
                self.add(Error, McgNodeEdgeMismatch, args![format!("node {n}")]);
            }
        }
        self.nodes_on_gates(mcg);
    }

    /// The nodes of the map's edges are on gates.
    fn nodes_on_gates(&mut self, mcg: &Mcg) {
        let mut gates = Vec::new();
        for (_, room, nvm) in self.map.meshes() {
            let centres = nvm.triangles.iter().filter(|t| is_gate(t)).filter_map(|t| centre(t, &nvm.vertices));
            gates.extend(centres.map(|centre| centre.transform(&room.world)));
        }
        let own = mcg.edges.iter().filter(|edge| edge.map_id == self.map.map_uid);
        let own: BTreeSet<_> = own.filter_map(|edge| ends_of(mcg, edge)).flatten().collect();
        for n in own {
            let at = mcg.nodes[n].position;
            let nearest = gates.iter().map(|gate| gate.distance(at)).reduce(f32::min);
            if nearest.is_none_or(|distance| distance > 5.0) {
                self.add(Warning, McgNodeOffGate, args![n, nearest.map_or("-".to_owned(), one_decimal)]);
            }
        }
    }
}

/// A number above 1 with one decimal: rounded to seven digits first, and then half up, as in the C#.
fn one_decimal(value: f32) -> String {
    let text = format!("{value:.6e}");
    let Some((digits, power)) = text.split_once('e') else { return text };
    let digits: u64 = digits.replace('.', "").parse().unwrap_or(0);
    let power: usize = power.parse().unwrap_or(0);
    if power > 5 {
        return format!("{digits}{}.0", "0".repeat(power - 6));
    }
    let unit = 10u64.pow(5 - power as u32);
    let tenths = (digits + unit / 2) / unit;
    format!("{}.{}", tenths / 10, tenths % 10)
}

#[cfg(test)]
mod tests {
    use super::one_decimal;

    #[test]
    fn decimals() {
        for (value, text) in [
            (5.25, "5.3"),
            (5.349_999, "5.3"),
            (12.04, "12.0"),
            (99.95, "100.0"),
            (123_456.7, "123456.7"),
            (1_234_567.0, "1234567.0"),
            (123_456_789.0, "123456800.0"),
        ] {
            assert_eq!(one_decimal(value), text);
        }
    }
}
