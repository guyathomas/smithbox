//! Sample outward from open edges. A jump can be used both ways. A fall records the drop in decimetres.

use super::{
    surface::{Grid, Solids},
    triangles::xz,
    Polygon,
};
use crate::nav_model::{
    mesh::{edge, edges_of},
    queue::PriorityQueue,
    NavGenParameters, NavMeshExt, NO_FACE,
};
use crate::nav_rules::{
    bounds,
    user_edges::{UserLink, DEFAULT_CLEARANCE},
};
use sb_hkgeom::nav::NavMesh;
use sb_io::{Error, Result, Vector2, Vector3};
use std::collections::{HashMap, HashSet};

const INSET: f32 = 0.4;
const STEP: f32 = 0.2;
const MAX_LINKS: usize = 6;
pub const JUMP_DATA: i32 = 0x2;
pub fn fall_data(drop: f32) -> i32 {
    0x4 | (((drop * 10. + 1e-3).floor() as i32).clamp(0, 0xff) << 8)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinkSet {
    pub links: Vec<UserLink>,
    pub jumps: usize,
    pub falls: usize,
}

struct Faces {
    grid: Grid<2>,
    centres: Vec<Vector3>,
    polygons: Vec<Polygon>,
}

impl Faces {
    fn new(mesh: &NavMesh) -> Result<Self> {
        let mut grid = Grid::<2>::default();
        let mut centres = Vec::with_capacity(mesh.faces.len());
        let mut polygons = Vec::with_capacity(mesh.faces.len());
        for f in 0..mesh.faces.len() {
            let polygon = mesh.face_corners(f)?;
            if polygon.len() < 3 || polygon.iter().any(|&v| !super::finite(v)) {
                return Err(Error::invalid_data("Invalid navigation face in link generator"));
            }
            let (lo, hi) = bounds(polygon.iter().copied());
            grid.insert(f, lo, hi);
            centres.push(polygon.iter().copied().fold(Vector3::ZERO, |s, v| s + v) / polygon.len() as f32);
            polygons.push(polygon);
        }
        Ok(Self { grid, centres, polygons })
    }

    fn height(&self, f: usize, q: Vector3) -> Option<f32> {
        let corners = &self.polygons[f];
        let a = corners[0];
        for pair in corners[1..].windows(2) {
            let (b, c) = (pair[0], pair[1]);
            let d = (b.z - c.z) * (a.x - c.x) + (c.x - b.x) * (a.z - c.z);
            if d.abs() < 1e-9 {
                continue;
            }
            let u = ((b.z - c.z) * (q.x - c.x) + (c.x - b.x) * (q.z - c.z)) / d;
            let v = ((c.z - a.z) * (q.x - c.x) + (a.x - c.x) * (q.z - c.z)) / d;
            if u < -1e-4 || v < -1e-4 || u + v > 1. + 1e-4 {
                continue;
            }
            return Some(u * a.y + v * b.y + (1. - u - v) * c.y);
        }
        None
    }

    fn highest(&self, q: Vector3, except: usize, top: f32, bottom: f32) -> Option<(usize, f32)> {
        let mut best = None;
        for f in self.grid.at(q.x, q.z) {
            if f == except {
                continue;
            }
            let Some(y) = self.height(f, q) else { continue };
            if y > top || y < bottom {
                continue;
            }
            if best.is_none_or(|(i, h)| y > h || (y == h && f < i)) {
                best = Some((f, y))
            }
        }
        best
    }

    fn inside(&self, f: usize, on_edge: Vector3) -> Vector3 {
        let delta = self.centres[f] - on_edge;
        let flat = xz(delta).length();
        let mut point = if flat > 1e-4 { on_edge + delta * (INSET / flat).min(1.) } else { on_edge };
        if let Some(y) = self.height(f, point) {
            point.y = y
        }
        point
    }

    /// Avoid linking nearby points already connected by a short walk through ordinary faces.
    fn short_walk(
        &self,
        mesh: &NavMesh,
        from: usize,
        to: usize,
        straight: f32,
        known: &mut HashMap<(usize, usize), bool>,
    ) -> Result<bool> {
        let pair = (from.min(to), from.max(to));
        if let Some(&reached) = known.get(&pair) {
            return Ok(reached);
        }
        let limit = straight * 3. + 4.;
        let mut best = HashMap::from([(from, 0.)]);
        let mut queue = PriorityQueue::new();
        queue.push(from, 0.);
        while let Some((f, cost)) = queue.pop() {
            if f == to {
                known.insert(pair, true);
                return Ok(true);
            }
            if cost > best[&f] {
                continue;
            }
            for e in edges_of(&mesh.faces[f]) {
                let opposite = edge(mesh, e)?.opposite_face;
                let next = (opposite & 0x3fffff) as usize;
                if opposite == NO_FACE || next >= mesh.faces.len() {
                    continue;
                }
                let c = cost + self.centres[f].distance(self.centres[next]);
                if c > limit || best.get(&next).is_some_and(|&old| old <= c) {
                    continue;
                }
                best.insert(next, c);
                queue.push(next, c);
            }
        }
        known.insert(pair, false);
        Ok(false)
    }
}

fn clear(solids: &mut Solids, start: Vector3, end: Vector3, height: f32) -> bool {
    let up = Vector3::new(0., height, 0.);
    let corner = if end.y > start.y { Vector3 { y: end.y, ..start } } else { Vector3 { y: start.y, ..end } };
    !solids.hits(start + up, corner + up) && !solids.hits(corner + up, end + up)
}

/// `solids` includes both the collision and the unexpanded blocker triangles.
pub fn find(mesh: &NavMesh, solids: &[Vector3], p: &NavGenParameters) -> Result<LinkSet> {
    let mut result = LinkSet::default();
    if mesh.faces.is_empty() || p.link_reach <= 0. || (p.jump_height <= 0. && p.fall_height <= p.max_climb) {
        return Ok(result);
    }
    if ![p.link_reach, p.jump_height, p.fall_height, p.agent_height, p.max_climb].into_iter().all(f32::is_finite)
        || p.link_reach + STEP <= p.link_reach
    {
        return Err(Error::invalid_data("Invalid navigation link parameters"));
    }
    let faces = Faces::new(mesh)?;
    let mut collision = Solids::new(solids);
    let mut links_of = vec![0; mesh.faces.len()];
    let mut made = HashSet::new();
    let mut known = HashMap::new();
    let jump_height = p.jump_height.max(0.);
    let min_drop = jump_height.max(p.max_climb);
    let overhead = min_drop + p.agent_height;
    let heights = [p.agent_height * 0.5, p.agent_height * 0.9];
    for (f, face) in mesh.faces.iter().enumerate() {
        let centre = faces.centres[f];
        for e in edges_of(face) {
            let edge = edge(mesh, e)?;
            if edge.opposite_face != NO_FACE {
                continue;
            }
            let (a, b) = (mesh.vertex(edge.a)?, mesh.vertex(edge.b)?);
            let along = xz(b - a);
            let length = along.length();
            if length < 0.1 {
                continue;
            }
            let mut outward = Vector2::new(along.y, -along.x).normalize();
            if outward.dot(xz((a + b) / 2. - centre)) < 0. {
                outward = -outward
            }
            let out = Vector3::new(outward.x, 0., outward.y);
            let samples = length.round_ties_even().max(1.) as usize;
            super::check_count(samples)?;
            for s in 0..samples {
                if links_of[f] >= MAX_LINKS {
                    break;
                }
                let on_edge = a.lerp(b, (s as f32 + 0.5) / samples as f32);
                let start = faces.inside(f, on_edge);
                let mut distance = STEP;
                while distance <= p.link_reach {
                    let q = on_edge + out * distance;
                    let next = distance + STEP;
                    if next <= distance {
                        return Err(Error::invalid_data("Navigation link search exceeds floating point precision"));
                    }
                    distance = next;
                    let Some((target, y)) =
                        faces.highest(q, f, start.y + overhead, start.y - p.fall_height.max(jump_height))
                    else {
                        continue;
                    };
                    let rise = y - start.y;
                    let jump = jump_height > 0. && rise.abs() <= jump_height;
                    let fall = !jump && -rise > min_drop && -rise <= p.fall_height;
                    if !jump && !fall {
                        break;
                    }
                    let sorted = (f.min(target), f.max(target));
                    let key = if jump { sorted } else { (f, target) };
                    if links_of[target] >= MAX_LINKS || made.contains(&key) || made.contains(&sorted) {
                        break;
                    }
                    let further = q + out * INSET;
                    let end = faces.height(target, further).map_or(Vector3 { y, ..q }, |y| Vector3 { y, ..further });
                    if faces.short_walk(mesh, f, target, start.distance(end), &mut known)? {
                        break;
                    }
                    if heights.into_iter().any(|h| !clear(&mut collision, start, end, h)) {
                        break;
                    }
                    result.links.push(UserLink {
                        from_face: f,
                        from_point: start,
                        to_face: target,
                        to_point: end,
                        bidirectional: jump,
                        edge_data: if jump { JUMP_DATA } else { fall_data(start.y - end.y) },
                        clearance: DEFAULT_CLEARANCE,
                    });
                    made.insert(key);
                    links_of[f] += 1;
                    links_of[target] += 1;
                    if jump {
                        result.jumps += 1
                    } else {
                        result.falls += 1
                    }
                    break;
                }
            }
        }
    }
    Ok(result)
}
