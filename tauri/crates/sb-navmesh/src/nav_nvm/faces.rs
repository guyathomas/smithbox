//! Adding, removing and moving the triangles of an NVM.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use sb_io::Vector3;
use sb_nav::nvm::{triangle_flags, Triangle};
use sb_nav::Nvm;

use super::geometry::{corners, edges_of, neighbours_mut, neighbours_of, root_padding, vertices_of};
use super::{boxes, NvmMap};
use crate::nav_model::overlay::pick_triangle;
use crate::nav_model::EditResult;
use crate::nav_rules::face_add::{has_equal_corners, refused, FaceCorner, MIN_AREA};
use crate::nav_rules::face_remove::moved_face;
use crate::nav_rules::moving::{MovingVertices, VertexHit};

/// The vertices of a room's NVM while they are being moved.
#[derive(Debug, Clone)]
pub struct NvmVertexFile {
    pub room: usize,
    nvm: Arc<Nvm>,
    pub vertices: MovingVertices,
}

impl NvmVertexFile {
    /// `None` for a room without a file.
    pub fn new(map: &NvmMap, room: usize) -> Option<Self> {
        let place = map.rooms.get(room)?;
        let nvm = map.files[place.file?].nvm.clone();
        let vertices = MovingVertices::new(nvm.vertices.clone(), &place.world);
        Some(Self { room, nvm, vertices })
    }

    /// The first triangle on a ray in the world.
    pub fn ray_cast(&self, origin: Vector3, direction: Vector3) -> Option<VertexHit> {
        let (world, inverse) = self.vertices.placement();
        let triangles = self.nvm.triangles.iter().map(|t| corners(t, self.vertices.now()));
        let hit = pick_triangle(triangles, world, inverse, origin, direction)?;
        Some(VertexHit { face: hit.face, distance: hit.distance, point: hit.point })
    }

    /// The corner of a triangle that is nearest to a point in the world.
    pub fn nearest_corner(&self, triangle: usize, point: Vector3) -> Option<usize> {
        let corners = vertices_of(self.nvm.triangles.get(triangle)?).into_iter().map(usize::try_from);
        self.vertices.nearest(corners.flatten().filter(|&v| v < self.nvm.vertices.len()), point)
    }
}

/// What adding a triangle did. The triangle is the last one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddedTriangle {
    /// How many edges it shares with others
    pub joined: usize,
    pub new_vertices: usize,
    /// The triangle that its flags are from
    pub data_from: Option<usize>,
}

/// What removing a triangle did. Later ones have moved down, see [`moved_face`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovedTriangle {
    pub vertices_removed: usize,
    /// How many edges of others are open now
    pub opened: usize,
}

/// Adds a triangle. It joins those with an open edge between the same vertices, has the flags of the first but isn't a
/// gate, and faces the same way, or else up.
pub fn add(nvm: &mut Nvm, corners: &[FaceCorner; 3]) -> EditResult<AddedTriangle> {
    let mut points = [Vector3::ZERO; 3];
    for (point, corner) in points.iter_mut().zip(corners) {
        *point = match *corner {
            FaceCorner::Existing(vertex) => *nvm.vertices.get(vertex).ok_or(refused::VERTEX)?,
            FaceCorner::New(point) => point,
        };
    }
    let normal = (points[1] - points[0]).cross(points[2] - points[0]);
    if has_equal_corners(corners, &points) || normal.y.abs() / 2.0 < MIN_AREA {
        return Err(refused::DEGENERATE);
    }

    let key = |[a, b]: [i32; 2]| (a.min(b), a.max(b));
    let mut on_edge = HashMap::<_, Vec<_>>::new();
    for (t, triangle) in nvm.triangles.iter().enumerate() {
        for (slot, edge) in edges_of(triangle).into_iter().enumerate() {
            on_edge.entry(key(edge)).or_default().push((t, slot));
        }
    }

    let mut new_vertices = 0;
    let vertices = corners.map(|corner| {
        corner.existing().unwrap_or_else(|| {
            new_vertices += 1;
            nvm.vertices.len() + new_vertices - 1
        }) as i32
    });
    let mut order = if normal.y > 0.0 { [0, 1, 2] } else { [0, 2, 1] };
    let edge = |k: usize| [vertices[order[k]], vertices[order[(k + 1) % 3]]];
    let mut single = (0..3).filter_map(|k| Some((edge(k), on_edge.get(&key(edge(k)))?)));
    if let Some((edge, sides)) = single.find(|(_, sides)| sides.len() == 1) {
        // Two triangles that face the same way have their shared edge in opposite directions
        let other = vertices_of(&nvm.triangles[sides[0].0]);
        if (0..3).any(|k| [other[k], other[(k + 1) % 3]] == edge) {
            order.swap(1, 2);
        }
    }

    let [a, b, c] = order.map(|k| vertices[k]);
    let mut triangle = Triangle {
        vertex_index1: a,
        vertex_index2: b,
        vertex_index3: c,
        edge_index1: -1,
        edge_index2: -1,
        edge_index3: -1,
        obstacle_count: 0,
        flags: 0,
    };
    let mut joins = Vec::new();
    for (mine, edge) in edges_of(&triangle).into_iter().enumerate() {
        match on_edge.get(&key(edge)).map(Vec::as_slice) {
            None => (),
            Some(&[(other, slot)]) if neighbours_of(&nvm.triangles[other])[slot] < 0 => joins.push((mine, other, slot)),
            Some(_) => return Err(refused::EDGE_TAKEN),
        }
    }

    let padding = root_padding(nvm);
    let index = nvm.triangles.len() as i32;
    for &(mine, other, slot) in &joins {
        *neighbours_mut(&mut triangle)[mine] = other as i32;
        *neighbours_mut(&mut nvm.triangles[other])[slot] = index;
    }
    let data_from = joins.first().map(|&(_, other, _)| other);
    triangle.flags = data_from.map_or(0, |other| nvm.triangles[other].flags & !triangle_flags::GATE);
    nvm.triangles.push(triangle);
    let new = corners.iter().zip(points).filter(|(corner, _)| corner.existing().is_none());
    nvm.vertices.extend(new.map(|(_, point)| point));
    boxes::rebuild(nvm, padding);
    Ok(AddedTriangle { joined: joins.len(), new_vertices, data_from })
}

/// Removes a triangle from the file of a room, with the vertices that only it had. The edges of the MCG through all rooms
/// with this file follow. The only gate triangle at an end of an edge can't be removed.
pub fn remove(map: &mut NvmMap, room: usize, triangle: usize) -> EditResult<RemovedTriangle> {
    let file = map.rooms.get(room).and_then(|room| room.file).ok_or(refused::FILE)?;
    let nvm = &map.files[file].nvm;
    let corners = vertices_of(nvm.triangles.get(triangle).ok_or(refused::FACE)?);
    if nvm.triangles.len() <= 1 {
        return Err(refused::LAST);
    }

    let index = triangle as i32;
    let edges = map.mcg.iter().flat_map(|mcg| &mcg.edges).enumerate();
    let is_through = |edge: &sb_nav::mcg::Edge| {
        map.room_of_mcp(edge.mcp_room_index).is_some_and(|room| map.rooms[room].file == Some(file))
    };
    let edges: Vec<_> = edges.filter(|(_, edge)| is_through(edge)).collect();
    let is_only = |gate: &[i32]| !gate.is_empty() && gate.iter().all(|&t| t == index);
    if edges.iter().any(|(_, edge)| is_only(&edge.unk_indices_a) || is_only(&edge.unk_indices_b)) {
        return Err(refused::MCG);
    }
    let edges: Vec<_> = edges.into_iter().map(|(e, _)| e).collect();
    let remap = |triangles: &mut Vec<i32>| {
        triangles.retain(|&t| t != index);
        triangles.iter_mut().for_each(|t| *t = moved_face(triangle, *t));
    };
    if let Some(mcg) = &mut map.mcg {
        for e in edges {
            remap(&mut mcg.edges[e].unk_indices_a);
            remap(&mut mcg.edges[e].unk_indices_b);
        }
    }

    let nvm = Arc::make_mut(&mut map.files[file].nvm);
    let padding = root_padding(nvm);
    nvm.triangles.remove(triangle);
    let mut opened = 0;
    for neighbour in nvm.triangles.iter_mut().flat_map(neighbours_mut).filter(|neighbour| **neighbour >= 0) {
        opened += usize::from(*neighbour == index);
        *neighbour = moved_face(triangle, *neighbour);
    }
    for entity in &mut nvm.entities {
        remap(&mut entity.triangle_indices);
    }
    let used: HashSet<_> = nvm.triangles.iter().flat_map(vertices_of).collect();
    let unused: BTreeSet<_> = corners.into_iter().filter(|v| !used.contains(v)).collect();
    for &vertex in unused.iter().rev() {
        if usize::try_from(vertex).is_ok_and(|v| v < nvm.vertices.len()) {
            nvm.vertices.remove(vertex as usize);
        }
        for t in &mut nvm.triangles {
            for v in [&mut t.vertex_index1, &mut t.vertex_index2, &mut t.vertex_index3] {
                *v -= i32::from(*v > vertex);
            }
        }
    }
    boxes::rebuild(nvm, padding);
    Ok(RemovedTriangle { vertices_removed: unused.len(), opened })
}
