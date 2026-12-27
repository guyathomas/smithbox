//! Joining navmeshes: finds the edges of two navmeshes that lie along each other. [`plan`](mod@plan) does it for a map.
//!
//! How the game's connections are: they join border edges, without an opposite face, of navmeshes of the same set. The edges
//! run opposite ways. Two in three meet end to end within a millimetre, and the others along a part.

pub mod plan;

use std::collections::HashSet;

use indexmap::IndexMap;
use sb_hkgeom::nav::NavMesh;
use sb_io::{Matrix4x4, Result, Vector2, Vector3};

use crate::nav_model::mesh::{edge, edges_of};
use crate::nav_model::{max, min, NavMeshExt, NO_FACE};

/// How well two edges must fit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StitchParameters {
    /// How far apart they may be, seen from above
    pub max_separation: f32,
    pub max_step_height: f32,
    /// How long the part along each other must be
    pub min_overlap: f32,
    /// How straight against each other they must run: 1 is exactly opposite
    pub min_alignment: f32,
}

impl Default for StitchParameters {
    fn default() -> Self {
        Self { max_separation: 0.1, max_step_height: 0.5, min_overlap: 0.02, min_alignment: 0.98 }
    }
}

/// A navmesh in its place.
#[derive(Debug, Clone, Copy)]
pub struct StitchMesh<'a> {
    pub map_id: &'a str,
    pub name_id: i32,
    pub mesh: &'a NavMesh,
    /// How the mesh is turned, before it is moved
    pub turn: Option<Matrix4x4>,
    pub offset: Vector3,
}

impl StitchMesh<'_> {
    fn placed(&self, vertex: i32) -> Result<Vector3> {
        let at = self.mesh.vertex(vertex)?;
        Ok(self.turn.map_or(at, |turn| at.transform(&turn)) + self.offset)
    }

    fn placed_edge(&self, index: i32) -> Result<[Vector3; 2]> {
        let edge = edge(self.mesh, index)?;
        Ok([self.placed(edge.a)?, self.placed(edge.b)?])
    }
}

/// One side of two edges that meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StitchEnd<M> {
    pub map: M,
    pub name_id: i32,
    pub face: i32,
    pub edge: i32,
}

/// How two edges lie to each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeFit {
    /// 1 if they run exactly opposite ways, -1 if they run the same way
    pub alignment: f32,
    pub separation: f32,
    pub overlap: f32,
    pub step: f32,
}

impl EdgeFit {
    /// Of an edge from `a0` to `a1` and one from `b0` to `b1`.
    pub fn new([a0, a1]: [Vector3; 2], [b0, b1]: [Vector3; 2]) -> Self {
        let flat = |to: Vector3, from: Vector3| Vector2::new(to.x - from.x, to.z - from.z);
        let (da, db) = (flat(a1, a0), flat(b1, b0));
        let (la, lb) = (da.length(), db.length());
        let apart = Self { alignment: -1.0, separation: f32::MAX, overlap: 0.0, step: f32::MAX };
        if la < 1e-5 || lb < 1e-5 {
            return apart;
        }
        let ua = da / la;
        let alignment = -ua.dot(db / lb);
        // Along the line of the first
        let (t0, t1) = (flat(b0, a0).dot(ua), flat(b1, a0).dot(ua));
        let (low, high) = (max(0.0, min(t0, t1)), min(la, max(t0, t1)));
        let overlap = high - low;
        if overlap <= 0.0 {
            return Self { alignment, overlap, ..apart };
        }
        let normal = Vector2::new(-ua.y, ua.x);
        let (mut separation, mut step) = (0.0, 0.0);
        for t in [low, high] {
            let on_a = a0 + (a1 - a0) * (t / la);
            let on_b = b0 + (b1 - b0) * ((t - t0) / (t1 - t0));
            separation = max(separation, flat(on_b, on_a).dot(normal).abs());
            step = max(step, (on_b.y - on_a.y).abs());
        }
        Self { alignment, separation, overlap, step }
    }

    pub fn is_accepted(&self, parameters: &StitchParameters) -> bool {
        self.alignment >= parameters.min_alignment
            && self.separation <= parameters.max_separation
            && self.overlap >= parameters.min_overlap
            && self.step <= parameters.max_step_height
    }
}

/// How far two edges are from each other. [`f32::MAX`] if one isn't there.
pub fn gap(a: &StitchMesh, edge_a: i32, b: &StitchMesh, edge_b: i32) -> f32 {
    match (a.placed_edge(edge_a), b.placed_edge(edge_b)) {
        (Ok(a), Ok(b)) => segment_distance(a, b),
        _ => f32::MAX,
    }
}

/// The edges that fit each other, both ways, of every two navmeshes that the filter lets through.
pub fn find<'a>(
    meshes: &[StitchMesh<'a>],
    parameters: &StitchParameters,
    filter: impl Fn(&StitchMesh, &StitchMesh) -> bool,
) -> Result<Vec<[StitchEnd<&'a str>; 2]>> {
    const CELL: f32 = 4.0;
    struct Border {
        owner: usize,
        face: i32,
        edge: i32,
        line: [Vector3; 2],
    }
    let mut borders = Vec::new();
    for (owner, mesh) in meshes.iter().enumerate() {
        for (f, face) in mesh.mesh.faces.iter().enumerate() {
            for k in edges_of(face) {
                if edge(mesh.mesh, k)?.opposite_face == NO_FACE {
                    borders.push(Border { owner, face: f as i32, edge: k, line: mesh.placed_edge(k)? });
                }
            }
        }
    }

    // By the squares they are in, in the order the squares are first met
    let mut squares: IndexMap<_, Vec<usize>> = IndexMap::new();
    for (i, Border { line: [a, b], .. }) in borders.iter().enumerate() {
        let squares_of = |a: f32, b: f32| {
            let square = |at: f32| (at / CELL).floor() as i32;
            square(min(a, b) - parameters.max_separation)..=square(max(a, b) + parameters.max_separation)
        };
        for x in squares_of(a.x, b.x) {
            for z in squares_of(a.z, b.z) {
                squares.entry((x, z)).or_default().push(i);
            }
        }
    }

    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for square in squares.values() {
        for (n, &i) in square.iter().enumerate() {
            for &j in &square[n + 1..] {
                let (a, b) = (&borders[i], &borders[j]);
                let owners = [a, b].map(|border| &meshes[border.owner]);
                if a.owner == b.owner || !filter(owners[0], owners[1]) || !seen.insert((i, j)) {
                    continue;
                }
                if EdgeFit::new(a.line, b.line).is_accepted(parameters) {
                    let end = |border: &Border| {
                        let owner = &meshes[border.owner];
                        StitchEnd { map: owner.map_id, name_id: owner.name_id, face: border.face, edge: border.edge }
                    };
                    let (a, b) = (end(a), end(b));
                    found.extend([[a, b], [b, a]]);
                }
            }
        }
    }
    Ok(found)
}

/// The distance of two lines.
pub fn segment_distance([p0, p1]: [Vector3; 2], [q0, q1]: [Vector3; 2]) -> f32 {
    const TINY: f32 = 1e-10;
    let (d1, d2, r) = (p1 - p0, q1 - q0, p0 - q0);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let (s, t) = if a < TINY && e < TINY {
        return r.length();
    } else if a < TINY {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e < TINY {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denominator = a * e - b * b;
            let s = if denominator > TINY { ((b * f - c * e) / denominator).clamp(0.0, 1.0) } else { 0.0 };
            let t = (b * s + f) / e;
            if t < 0.0 {
                ((-c / a).clamp(0.0, 1.0), 0.0)
            } else if t > 1.0 {
                (((b - c) / a).clamp(0.0, 1.0), 1.0)
            } else {
                (s, t)
            }
        }
    };
    (p0 + d1 * s).distance(q0 + d2 * t)
}
