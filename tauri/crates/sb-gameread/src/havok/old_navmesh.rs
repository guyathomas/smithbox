use std::collections::HashSet;
use std::fmt::Display;

use crate::checker::without_end;
use crate::havok::SLOW_STEP;
use crate::reader::GameFileReader;
use crate::{GameFile, GameReadReport, ReadError};

const CRASH: &str = "The game doesn't check this and will likely crash.";

/// Navigation files from before Havok AI. Dark Souls: navmeshes (NVM), the graph over them (MCG) and the rooms (MCP). Dark
/// Souls II: all in one file (NGP). The games turn offsets into pointers and use indices as they are, with no checks.
///
/// - NVM: DS1R 140605010, 1406053E0, 140605550
/// - MCG: DS1R 1405FA250, 1405FA310
/// - MCP: DS1R 140604290, 140604350
/// - NGP: DS2 140BB0810
pub(crate) struct OldNavmeshGameReader;

impl GameFileReader for OldNavmeshGameReader {
    fn name(&self) -> &'static str {
        "OldNavmeshGameReader"
    }

    fn handles(&self, name: &str, _: GameFile) -> Result<bool, ReadError> {
        Ok([".nvm", ".mcg", ".mcp", ".ngp"].iter().any(|end| without_end(name, end).is_some()))
    }

    fn check(&self, name: &str, file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
        let is = |end| without_end(name, end).is_some();
        if is(".ngp") {
            match &report.game.nav {
                Some(own) if own.graph > 0 => check_graph(file, report, own.graph),
                _ => Ok(()),
            }
        } else if !report.game.first_generation {
            Ok(())
        } else if is(".nvm") {
            check_navmesh(file, report)
        } else if is(".mcg") {
            check_node_graph(file, report)
        } else {
            check_rooms(file, report)
        }
    }
}

/// Whether a list is in the file.
fn has_list(
    file: GameFile,
    report: &mut GameReadReport,
    rule: &'static str,
    offset: i64,
    count: i64,
    size: i64,
    what: impl Display,
) -> bool {
    if count == 0 || count > 0 && file.has(offset, count * size) {
        return true;
    }
    report.fatal(rule, offset, format!("The {what} are not in the file. {CRASH}"));
    false
}

/// What the numbers of a list count, and how many of them the file has.
#[derive(Clone, Copy)]
struct Limit(i64, &'static str);

/// A list of numbers, each below a limit.
fn check_indices(
    file: GameFile,
    report: &mut GameReadReport,
    rule: &'static str,
    offset: i64,
    count: i64,
    Limit(limit, of): Limit,
    what: impl Display,
) -> Result<(), ReadError> {
    if !has_list(file, report, rule, offset, count, 4, &what) {
        return Ok(());
    }
    for i in 0..count {
        let at = offset + i * 4;
        if i64::from(file.u32(at)?) >= limit {
            let index = file.i32(at)?;
            report.fatal(rule, at, format!("The {what} include {index}, but the file has {limit} {of}. {CRASH}"));
            break;
        }
    }
    Ok(())
}

fn check_navmesh(file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
    if !file.has(0, 0x80) || file.u32(0)? != 1 {
        let message = if file.has(0, 4) && file.u32(0)? == 0x01000000 {
            "The navmesh is in the byte order of the consoles."
        } else {
            "This is not a navmesh of this game."
        };
        report.fatal("NVM-Format", 0, format!("{message} {CRASH}"));
        return Ok(());
    }

    let (vertices, vertex_at) = (i64::from(file.u32(4)?), i64::from(file.u32(8)?));
    let (triangles, triangle_at) = (i64::from(file.u32(0xC)?), i64::from(file.u32(0x10)?));
    if !has_list(file, report, "NVM-Data", vertex_at, vertices, 0xC, "vertices")
        || !has_list(file, report, "NVM-Data", triangle_at, triangles, 0x1C, "triangles")
    {
        return Ok(());
    }

    for i in 0..triangles {
        let at = triangle_at + i * 0x1C;
        for corner in 0..3 {
            let vertex = at + corner * 4;
            if i64::from(file.u32(vertex)?) >= vertices {
                let vertex = file.i32(vertex)?;
                report.fatal(
                    "NVM-Index",
                    at,
                    format!("Triangle {i} uses vertex {vertex}, but the navmesh has {vertices}. {CRASH}"),
                );
            }
            let next = i64::from(file.i32(at + 0xC + corner * 4)?);
            if next < -1 || next >= triangles {
                report.fatal(
                    "NVM-Index",
                    at + 0xC,
                    format!("Triangle {i} lies next to triangle {next}, but the navmesh has {triangles}. {CRASH}"),
                );
            }
        }
    }

    let root = file.u32(0x14)?;
    if root != 0 {
        check_boxes(file, report, root, triangles)?;
    }

    let (entities, entity_at) = (i64::from(file.u32(0x1C)?), i64::from(file.u32(0x20)?));
    if !has_list(file, report, "NVM-Data", entity_at, entities, 0x10, "event entities") {
        return Ok(());
    }
    for i in 0..entities {
        let at = entity_at + i * 0x10;
        let (id, list, count) = (file.i32(at)?, file.u32(at + 4)?, file.u32(at + 8)?);
        let what = format_args!("triangles of entity {id}");
        check_indices(file, report, "NVM-Index", list.into(), count.into(), Limit(triangles, "triangles"), what)?;
    }
    Ok(())
}

/// The tree of boxes, which 140605550 and 140605620 go through with recursion.
fn check_boxes(file: GameFile, report: &mut GameReadReport, root: u32, triangles: i64) -> Result<(), ReadError> {
    let mut seen = HashSet::new();
    let mut open = vec![root];

    while let Some(offset) = open.pop() {
        let at = i64::from(offset);
        if !file.has(at, 0x40) {
            report.fatal("NVM-Data", 0x14, format!("A box of the navmesh is not in the file. {CRASH}"));
            return Ok(());
        }
        if !seen.insert(offset) {
            report.fatal(
                "NVM-Boxes",
                at,
                "A box of the navmesh is inside itself or in two others. The game would change its offsets twice and crash.",
            );
            return Ok(());
        }

        let (list, count) = (file.u32(at + 0x1C)?, file.u32(at + 0xC)?);
        let limit = Limit(triangles, "triangles");
        check_indices(file, report, "NVM-Index", list.into(), count.into(), limit, "triangles of a box")?;

        for i in 0..4 {
            let child = file.u32(at + 0x20 + i * 4)?;
            if child != 0 {
                open.push(child);
            }
        }
    }
    Ok(())
}

fn check_node_graph(file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
    if !file.has(0, 0x20) || file.u32(0)? != 1 {
        report.fatal(
            "MCG-Format",
            0,
            "This is not a navigation graph of this game. The game would leave its offsets as they are, and crash.",
        );
        return Ok(());
    }

    let (nodes, node_at) = (i64::from(file.u32(8)?), i64::from(file.u32(0xC)?));
    let (edges, edge_at) = (i64::from(file.u32(0x10)?), i64::from(file.u32(0x14)?));
    if !has_list(file, report, "MCG-Data", node_at, nodes, 0x20, "nodes")
        || !has_list(file, report, "MCG-Data", edge_at, edges, 0x24, "edges")
    {
        return Ok(());
    }

    for i in 0..nodes {
        let at = node_at + i * 0x20;
        let count = i64::from(file.u32(at)?);
        let (next_nodes, node_edges) = (file.u32(at + 0x10)?.into(), file.u32(at + 0x14)?.into());
        let what = format_args!("nodes next to node {i}");
        check_indices(file, report, "MCG-Index", next_nodes, count, Limit(nodes, "nodes"), what)?;
        let what = format_args!("edges of node {i}");
        check_indices(file, report, "MCG-Index", node_edges, count, Limit(edges, "edges"), what)?;
    }

    for i in 0..edges {
        let at = edge_at + i * 0x24;
        if i64::from(file.u32(at)?) >= nodes || i64::from(file.u32(at + 0xC)?) >= nodes {
            let (from, to) = (file.i32(at)?, file.i32(at + 0xC)?);
            report.fatal(
                "MCG-Index",
                at,
                format!("Edge {i} goes from node {from} to {to}, but the graph has {nodes}. {CRASH}"),
            );
        }
        // Numbers of triangles in the navmesh of the room, which is another file
        for list in [at + 4, at + 0x10] {
            let (count, offset) = (file.u32(list)?.into(), file.u32(list + 4)?.into());
            has_list(file, report, "MCG-Data", offset, count, 4, format_args!("triangles of edge {i}"));
        }
    }
    Ok(())
}

fn check_rooms(file: GameFile, report: &mut GameReadReport) -> Result<(), ReadError> {
    if !file.has(0, 0x10) || file.u32(0)? != 2 {
        report.fatal(
            "MCP-Format",
            0,
            "This is not a list of navigation rooms of this game. The game would leave its offsets as they are, and crash.",
        );
        return Ok(());
    }

    let (rooms, room_at) = (i64::from(file.u32(8)?), i64::from(file.u32(0xC)?));
    if !has_list(file, report, "MCP-Data", room_at, rooms, 0x28, "rooms") {
        return Ok(());
    }
    for i in 0..rooms {
        let at = room_at + i * 0x28;
        let (list, count) = (file.u32(at + 0xC)?.into(), file.u32(at + 8)?.into());
        let what = format_args!("rooms next to room {i}");
        check_indices(file, report, "MCP-Index", list, count, Limit(rooms, "rooms"), what)?;
    }
    Ok(())
}

/// An NGP. The offsets of version 2 (Scholar) have 64 bits, those of version 1 have 32.
#[derive(Clone, Copy)]
struct Graph<'a> {
    file: GameFile<'a>,
    is_wide: bool,
}

impl Graph<'_> {
    fn offset_size(self) -> i64 {
        if self.is_wide {
            8
        } else {
            4
        }
    }

    /// The offset at this place in a list of them.
    fn offset(self, list: i64, index: i64) -> Result<i64, ReadError> {
        let at = list + index * self.offset_size();
        if self.is_wide {
            self.file.i64(at)
        } else {
            self.file.u32(at).map(i64::from)
        }
    }
}

fn check_graph(file: GameFile, report: &mut GameReadReport, version: u32) -> Result<(), ReadError> {
    let graph = Graph { file, is_wide: version == 2 };
    let mesh_header = if graph.is_wide { 0x70 } else { 0x4C };
    let mesh_at = 0x20 + 4 * graph.offset_size();

    if !file.has(0, mesh_at) || !file.starts_with(b"NVG2") || u32::from(file.u16(4)?) != version {
        report.fatal(
            "NGP-Format",
            0,
            format!(
                "This is not a navigation file of this game, which takes version {version}. The game would leave its \
                 offsets as they are, and crash."
            ),
        );
        return Ok(());
    }

    let mut counts = [0; 5];
    for (count, at) in counts.iter_mut().zip((8..).step_by(4)) {
        *count = i64::from(file.i32(at)?);
    }
    let [meshes, gates, links, edges, order] = counts;
    let (gate_at, link_at) = (graph.offset(0x20, 0)?, graph.offset(0x20, 1)?);
    let (edge_at, order_at) = (graph.offset(0x20, 2)?, graph.offset(0x20, 3)?);
    if !has_list(file, report, "NGP-Data", mesh_at, meshes, graph.offset_size(), "meshes")
        || !has_list(file, report, "NGP-Data", gate_at, gates, 0x24, "gates")
        || !has_list(file, report, "NGP-Data", link_at, links, 0xC, "links")
        || !has_list(file, report, "NGP-Data", edge_at, edges, 4, "gate edges")
        || !has_list(file, report, "NGP-Data", order_at, order, 2, "gate numbers")
    {
        return Ok(());
    }

    for i in 0..gates {
        let at = gate_at + i * 0x24;
        let count = i64::from(file.i32(at + 0x10)?);
        let (link_count, first_link) = (i64::from(file.i16(at + 0x20)?), i64::from(file.i16(at + 0x22)?));

        if i64::from(file.i16(at + 0x14)?) + count > edges || i64::from(file.i16(at + 0x16)?) + count > edges {
            report.fatal("NGP-Index", at + 0x10, format!("Gate {i} uses edges the file doesn't have. {CRASH}"));
        }
        if link_count > 0 && (first_link < 0 || first_link + link_count > links) {
            report.fatal("NGP-Index", at + 0x20, format!("Gate {i} uses links the file doesn't have. {CRASH}"));
        }
    }

    for i in 0..links {
        let at = link_at + i * 0xC + 4;
        if i64::from(file.u32(at)?) >= gates {
            let gate = file.i32(at)?;
            report.fatal("NGP-Index", at, format!("Link {i} goes to gate {gate}, but the file has {gates}. {CRASH}"));
        }
    }

    for i in 0..order {
        let at = order_at + i * 2;
        if i64::from(file.u16(at)?) >= gates {
            let gate = file.i16(at)?;
            report.fatal("NGP-Index", at, format!("A mesh uses gate {gate}, but the file has {gates}. {CRASH}"));
        }
    }

    for i in 0..meshes {
        let at = graph.offset(mesh_at, i)?;
        if has_list(file, report, "NGP-Data", at, 1, mesh_header, format_args!("values of mesh {i}")) {
            check_mesh(graph, report, i, at, order)?;
        }
    }
    Ok(())
}

/// Where an edge has no neighbour.
const NOTHING: u16 = 0x7FFF;

fn check_mesh(graph: Graph, report: &mut GameReadReport, mesh: i64, at: i64, order: i64) -> Result<(), ReadError> {
    let file = graph.file;
    let count_at = at + if graph.is_wide { 0x28 } else { 0x24 };
    let vertices = i64::from(file.i32(count_at)?);
    let (faces, edges) = (i64::from(file.i16(count_at + 4)?), i64::from(file.i16(count_at + 6)?));
    let (gates, first_gate) = (i64::from(file.i16(count_at + 8)?), i64::from(file.i16(count_at + 0xA)?));

    // Counted from the start of the file
    let parts = at + if graph.is_wide { 0x40 } else { 0x34 };
    let (vertex_at, flag_at, face_at) = (graph.offset(parts, 0)?, graph.offset(parts, 1)?, graph.offset(parts, 2)?);
    let (edge_at, tree_at, tree_list) = (graph.offset(parts, 3)?, graph.offset(parts, 4)?, graph.offset(parts, 5)?);

    if !has_list(file, report, "NGP-Data", vertex_at, vertices, 0xC, format_args!("vertices of mesh {mesh}"))
        || !has_list(file, report, "NGP-Data", flag_at, faces, 4, format_args!("flags of mesh {mesh}"))
        || !has_list(file, report, "NGP-Data", face_at, faces, 0xC, format_args!("faces of mesh {mesh}"))
        || !has_list(file, report, "NGP-Data", edge_at, edges, 0x10, format_args!("edges of mesh {mesh}"))
    {
        return Ok(());
    }

    if gates > 0 && (first_gate < 0 || first_gate + gates > order) {
        report.fatal("NGP-Index", count_at + 8, format!("Mesh {mesh} uses gates the file doesn't have. {CRASH}"));
    }

    // The lowest bit of a reference to an edge isn't part of its number
    let is_vertex = |at| file.u16(at).map(|vertex| i64::from(vertex) < vertices);
    let is_edge = |at| file.u16(at).map(|edge| i64::from(edge >> 1) < edges);
    let is_face = |at| file.u16(at).map(|face| i64::from(face) < faces);

    for i in 0..faces {
        let face = face_at + i * 0xC;
        for corner in 0..3 {
            if !is_vertex(face + corner * 2)? || !is_edge(face + 6 + corner * 2)? {
                file.count(SLOW_STEP)?;
                report.fatal(
                    "NGP-Index",
                    face,
                    format!("Face {i} of mesh {mesh} uses a vertex or an edge the mesh doesn't have. {CRASH}"),
                );
                break;
            }
        }
    }

    for i in 0..edges {
        let edge = edge_at + i * 0x10;
        let mut is_fine = is_vertex(edge)? && is_vertex(edge + 2)?;
        for at in [4, 6, 8, 0xA].map(|field| edge + field) {
            is_fine &= file.u16(at)? == NOTHING || is_edge(at)?;
        }
        for at in [0xC, 0xE].map(|field| edge + field) {
            is_fine &= file.u16(at)? == NOTHING || is_face(at)?;
        }
        if !is_fine {
            file.count(SLOW_STEP)?;
            report.fatal(
                "NGP-Index",
                edge,
                format!("Edge {i} of mesh {mesh} uses a vertex, an edge or a face the mesh doesn't have. {CRASH}"),
            );
        }
    }

    if faces > 0 {
        check_tree(file, report, mesh, tree_at, tree_list, faces)?;
    }
    Ok(())
}

fn check_tree(
    file: GameFile,
    report: &mut GameReadReport,
    mesh: i64,
    nodes: i64,
    list: i64,
    faces: i64,
) -> Result<(), ReadError> {
    let mut seen = HashSet::new();
    let mut open = vec![0_i16];

    while let Some(node) = open.pop() {
        let at = nodes.wrapping_add(i64::from(node) * 0xC);
        if !file.has(at, 0xC) || !seen.insert(node) {
            report.fatal(
                "NGP-Tree",
                nodes,
                format!("The search tree of mesh {mesh} is broken. The game would search without end or crash."),
            );
            return Ok(());
        }

        let count = i64::from(file.i16(at + 8)?);
        if count == 0 {
            let (left, right) = (file.i16(at + 4)?, file.i16(at + 6)?);
            open.extend([left, right].into_iter().filter(|child| *child >= 0));
            continue;
        }

        let first = list.wrapping_add(i64::from(file.u16(at + 0xA)?) * 2);
        let what = format_args!("faces in the search tree of mesh {mesh}");
        if !has_list(file, report, "NGP-Tree", first, count, 2, what) {
            return Ok(());
        }
        for face_at in (0..count).map(|i| first + i * 2) {
            if i64::from(file.u16(face_at)?) >= faces {
                let face = file.i16(face_at)?;
                report.fatal(
                    "NGP-Tree",
                    face_at,
                    format!("The search tree of mesh {mesh} names face {face}, but the mesh has {faces}. {CRASH}"),
                );
                return Ok(());
            }
        }
    }
    Ok(())
}
