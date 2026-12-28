//! Links between the faces of a generated navmesh that characters jump or fall along.
//!
//! How those of the games are: a jump always goes both ways, and in navmeshes for humans less than 4.5 m up or down. A fall
//! goes one way, up to 15.8 m down, and the high byte of its data is the height in tenths of a metre. Both start and end 0.4 to
//! 1 m inside of their faces. Nothing about their shapes says what is a jump and what a fall, so here the height does.

use std::collections::{HashMap, HashSet};

use sb_hkgeom::nav::NavMesh;
use sb_io::{Result, Vector2, Vector3};

use super::grid::{weights, Cells, Solids, Triangle};
use crate::nav_model::mesh::{edge, edges_of};
use crate::nav_model::queue::PriorityQueue;
use crate::nav_model::{max, min, NavGenParameters, NavMeshExt, NO_FACE};
use crate::nav_rules::user_edges::{UserEdgeLink, DEFAULT_CLEARANCE};

/// The edge data of a jump.
pub const JUMP_DATA: i32 = 0x2;
/// A link starts at every so many metres of an edge.
const SPACING: f32 = 1.0;
/// How far inside of its faces a link starts and ends.
const INSET: f32 = 0.4;
/// How far apart the places are that are looked at for a landing.
const STEP: f32 = 0.2;
const MAX_LINKS_PER_FACE: usize = 6;

/// The edge data of a fall: its height is in it.
pub fn fall_data(drop: f32) -> i32 {
    0x4 | (((drop * 10.0 + 1e-3).floor() as i32).clamp(0, 0xFF) << 8)
}

/// The links of a navmesh that were found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FoundLinks {
    pub links: Vec<UserEdgeLink>,
    pub jumps: usize,
    pub falls: usize,
}

/// The faces of a navmesh by where they are.
struct Faces<'a> {
    mesh: &'a NavMesh,
    corners: Vec<Vec<Vector3>>,
    centres: Vec<Vector3>,
    cells: Cells,
}

impl<'a> Faces<'a> {
    fn new(mesh: &'a NavMesh) -> Result<Self> {
        let faces = 0..mesh.faces.len();
        let corners: Vec<_> = faces.clone().map(|f| mesh.face_corners(f)).collect::<Result<_>>()?;
        let mut cells = Cells::new(2.0);
        for (f, corners) in corners.iter().enumerate() {
            cells.add(corners, f);
        }
        let centres = faces.map(|f| mesh.face_centre(f)).collect::<Result<_>>()?;
        Ok(Self { mesh, corners, centres, cells })
    }

    /// The highest face over a place between two heights, other than one.
    fn highest(&self, x: f32, z: f32, except: usize, [bottom, top]: [f32; 2]) -> Option<(usize, f32)> {
        let faces = self.cells.at(x, z).iter().filter(|&&f| f != except);
        let heights = faces.filter_map(|&f| Some((f, self.height_in(f, x, z)?)));
        let heights = heights.filter(|&(_, y)| y <= top && y >= bottom);
        heights.reduce(|best, face| if face.1 > best.1 { face } else { best })
    }

    fn height_in(&self, face: usize, x: f32, z: f32) -> Option<f32> {
        const NEAR: f32 = 1e-4;
        let (&a, others) = self.corners[face].split_first()?;
        others.windows(2).find_map(|pair| {
            let [b, c] = [pair[0], pair[1]];
            let [u, v] = weights([a, b, c], x, z)?;
            let is_in = u >= -NEAR && v >= -NEAR && u + v <= 1.0 + NEAR;
            is_in.then_some(u * a.y + v * b.y + (1.0 - u - v) * c.y)
        })
    }

    /// A place inside of a face, near one on its edge.
    fn inside(&self, face: usize, on_edge: Vector3) -> Vector3 {
        let to_centre = self.centres[face] - on_edge;
        let distance = Vector2::new(to_centre.x, to_centre.z).length();
        let at = if distance > 1e-4 { on_edge + to_centre * min(1.0, INSET / distance) } else { on_edge };
        Vector3 { y: self.height_in(face, at.x, at.z).unwrap_or(at.y), ..at }
    }

    /// Whether the way on foot between two faces is not much longer than the straight one.
    fn is_short_walk(&self, from: usize, to: usize, straight: f32) -> Result<bool> {
        let limit = straight * 3.0 + 4.0;
        let mut best = HashMap::from([(from, 0.0)]);
        let mut queue = PriorityQueue::new();
        queue.push(from, 0.0);
        while let Some((face, cost)) = queue.pop() {
            if face == to {
                return Ok(true);
            }
            if cost > best[&face] {
                continue;
            }
            for e in edges_of(&self.mesh.faces[face]) {
                let opposite = edge(self.mesh, e)?.opposite_face;
                let next = (opposite & 0x3F_FFFF) as usize;
                if opposite == NO_FACE || next >= self.mesh.faces.len() {
                    continue;
                }
                let cost = cost + self.centres[face].distance(self.centres[next]);
                if cost > limit || best.get(&next).is_some_and(|&old| old <= cost) {
                    continue;
                }
                best.insert(next, cost);
                queue.push(next, cost);
            }
        }
        Ok(false)
    }
}

/// Whether nothing is in the way at a height: up or across first, whichever is higher, and then to the end.
fn is_clear(solids: &Solids, start: Vector3, end: Vector3, height: f32) -> bool {
    let up = Vector3::new(0.0, height, 0.0);
    let corner =
        if end.y > start.y { Vector3::new(start.x, end.y, start.z) } else { Vector3::new(end.x, start.y, end.z) };
    !solids.block(start + up, corner + up) && !solids.block(corner + up, end + up)
}

/// Looks for links from every edge without a neighbour to the first face that is out there.
pub fn find(mesh: &NavMesh, solids: &[Triangle], parameters: &NavGenParameters) -> Result<FoundLinks> {
    let mut found = FoundLinks::default();
    let p = parameters;
    if mesh.faces.is_empty() || p.link_reach <= 0.0 || (p.jump_height <= 0.0 && p.fall_height <= p.max_climb) {
        return Ok(found);
    }
    let faces = Faces::new(mesh)?;
    let solids = Solids::new(solids);
    let mut count = vec![0; mesh.faces.len()];
    let mut made = HashSet::new();
    let mut walks = HashMap::new();
    let key = |from: usize, to: usize, both: bool| if both && to < from { (to, from) } else { (from, to) };
    let jump_height = max(0.0, p.jump_height);
    let min_drop = max(jump_height, p.max_climb);
    // What is higher is overhead, as a bridge or a ceiling, and not in the way
    let overhead = min_drop + p.agent_height;
    let deepest = max(p.fall_height, jump_height);

    for (f, face) in mesh.faces.iter().enumerate() {
        for e in edges_of(face) {
            let edge = edge(mesh, e)?;
            if edge.opposite_face != NO_FACE {
                continue;
            }
            let (a, b) = (mesh.vertex(edge.a)?, mesh.vertex(edge.b)?);
            let along = Vector2::new(b.x - a.x, b.z - a.z);
            let length = along.length();
            if length < 0.1 {
                continue;
            }
            let mut outward = Vector2::new(along.y, -along.x).normalize();
            let (middle, centre) = ((a + b) / 2.0, faces.centres[f]);
            if outward.dot(Vector2::new(middle.x - centre.x, middle.z - centre.z)) < 0.0 {
                outward = -outward;
            }
            let outward = Vector3::new(outward.x, 0.0, outward.y);
            let samples = ((length / SPACING).round_ties_even() as i32).max(1);
            for sample in 0..samples {
                if count[f] >= MAX_LINKS_PER_FACE {
                    break;
                }
                let on_edge = a.lerp(b, (sample as f32 + 0.5) / samples as f32);
                let start = faces.inside(f, on_edge);
                let mut distance = STEP;
                let mut landing = None;
                while distance <= p.link_reach {
                    let at = on_edge + outward * distance;
                    landing =
                        faces.highest(at.x, at.z, f, [start.y - deepest, start.y + overhead]).map(|hit| (at, hit));
                    if landing.is_some() {
                        break;
                    }
                    distance += STEP;
                }
                let Some((at, (target, y))) = landing else { continue };
                let rise = y - start.y;
                let is_jump = jump_height > 0.0 && rise.abs() <= jump_height;
                let is_fall = !is_jump && -rise > min_drop && -rise <= p.fall_height;
                if (!is_jump && !is_fall)
                    || count[target] >= MAX_LINKS_PER_FACE
                    || made.contains(&key(f, target, is_jump))
                    || made.contains(&key(target, f, true))
                {
                    continue;
                }
                let further = at + outward * INSET;
                let end = match faces.height_in(target, further.x, further.z) {
                    Some(y) => Vector3 { y, ..further },
                    None => Vector3 { y, ..at },
                };
                let walk = match walks.get(&(f, target)) {
                    Some(&walk) => walk,
                    None => {
                        let walk = faces.is_short_walk(f, target, start.distance(end))?;
                        walks.extend([((f, target), walk), ((target, f), walk)]);
                        walk
                    }
                };
                if walk || ![0.5, 0.9].iter().all(|part| is_clear(&solids, start, end, p.agent_height * part)) {
                    continue;
                }
                found.links.push(UserEdgeLink {
                    from_face: f,
                    from: start,
                    to_face: target,
                    to: end,
                    is_bidirectional: is_jump,
                    edge_data: if is_jump { JUMP_DATA } else { fall_data(start.y - end.y) },
                    clearance: DEFAULT_CLEARANCE,
                });
                made.insert(key(f, target, is_jump));
                count[f] += 1;
                count[target] += 1;
                *if is_jump { &mut found.jumps } else { &mut found.falls } += 1;
            }
        }
    }
    Ok(found)
}
