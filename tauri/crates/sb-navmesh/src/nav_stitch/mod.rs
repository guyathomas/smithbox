//! Join boundary edges of different meshes where the two walkable surfaces overlap.
//! The NVA stores both directions, while each NVC stores just the direction of its name.

mod plan;
pub use plan::*;

use std::collections::HashSet;

use indexmap::IndexMap;
use sb_hkgeom::nav::NavMesh;
use sb_io::{Error, Matrix4x4, Result, Vector2, Vector3};

use crate::nav_model::mesh::{edge, edges_of};
use crate::nav_model::{max, min, NavMeshExt, NO_FACE};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parameters {
    pub max_separation: f32,
    pub max_step_height: f32,
    pub min_overlap: f32,
    pub min_alignment: f32,
}

impl Default for Parameters {
    fn default() -> Self {
        Self { max_separation: 0.1, max_step_height: 0.5, min_overlap: 0.02, min_alignment: 0.98 }
    }
}

impl Parameters {
    pub fn accepts(&self, fit: &EdgeFit) -> bool {
        fit.alignment >= self.min_alignment
            && fit.separation <= self.max_separation
            && fit.overlap >= self.min_overlap
            && fit.step <= self.max_step_height
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Placed<'a> {
    pub name_id: i32,
    pub mesh: &'a NavMesh,
    pub offset: Vector3,
    pub map_id: &'a str,
    pub turn: Option<Matrix4x4>,
}

impl Placed<'_> {
    pub fn placed(&self, index: i32) -> Result<Vector3> {
        let p = self.mesh.vertex(index)?;
        Ok(self.turn.as_ref().map_or(p, |m| p.transform(m)) + self.offset)
    }

    fn segment(&self, k: i32) -> Result<[Vector3; 2]> {
        let e = edge(self.mesh, k)?;
        Ok([self.placed(e.a)?, self.placed(e.b)?])
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Pair {
    pub map_a: String,
    pub name_a: i32,
    pub face_a: i32,
    pub edge_a: i32,
    pub map_b: String,
    pub name_b: i32,
    pub face_b: i32,
    pub edge_b: i32,
}

impl Pair {
    pub fn reversed(&self) -> Self {
        Self {
            map_a: self.map_b.clone(),
            name_a: self.name_b,
            face_a: self.face_b,
            edge_a: self.edge_b,
            map_b: self.map_a.clone(),
            name_b: self.name_a,
            face_b: self.face_a,
            edge_b: self.edge_a,
        }
    }

    fn keys(&self) -> ((&str, i32, i32), (&str, i32, i32)) {
        ((&self.map_a, self.name_a, self.edge_a), (&self.map_b, self.name_b, self.edge_b))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeFit {
    pub alignment: f32,
    pub separation: f32,
    pub overlap: f32,
    pub step: f32,
}

/// Project B onto the horizontal line of A and compare both ends of the overlapping interval.
pub fn fit(a0: Vector3, a1: Vector3, b0: Vector3, b1: Vector3) -> EdgeFit {
    let xz = |p: Vector3| Vector2::new(p.x, p.z);
    let (da, db) = (xz(a1 - a0), xz(b1 - b0));
    let (la, lb) = (da.length(), db.length());
    let mut result = EdgeFit { alignment: -1., separation: f32::MAX, overlap: 0., step: f32::MAX };
    if la < 1e-5 || lb < 1e-5 {
        return result;
    }
    let ua = da / la;
    result.alignment = -ua.dot(db / lb);
    let (t0, t1) = (xz(b0 - a0).dot(ua), xz(b1 - a0).dot(ua));
    let lo = max(0., min(t0, t1));
    let hi = min(la, max(t0, t1));
    result.overlap = hi - lo;
    if result.overlap <= 0. {
        return result;
    }
    let normal = Vector2::new(-ua.y, ua.x);
    result.separation = 0.;
    result.step = 0.;
    for t in [lo, hi] {
        let a = a0 + (a1 - a0) * (t / la);
        let b = b0 + (b1 - b0) * ((t - t0) / (t1 - t0));
        result.separation = max(result.separation, xz(b - a).dot(normal).abs());
        result.step = max(result.step, (b.y - a.y).abs());
    }
    result
}

pub fn gap(a: &Placed, edge_a: i32, b: &Placed, edge_b: i32) -> Result<f32> {
    if edge_a as usize >= a.mesh.edges.len() || edge_b as usize >= b.mesh.edges.len() {
        return Ok(f32::MAX);
    }
    let [a0, a1] = a.segment(edge_a)?;
    let [b0, b1] = b.segment(edge_b)?;
    Ok(segment_distance(a0, a1, b0, b1))
}

pub fn segment_distance(p0: Vector3, p1: Vector3, q0: Vector3, q1: Vector3) -> f32 {
    let (d1, d2, r) = (p1 - p0, q1 - q0, p0 - q0);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let clamp = |x: f32| x.clamp(0., 1.);
    if a < 1e-10 && e < 1e-10 {
        return r.length();
    }
    let (s, t) = if a < 1e-10 {
        (0., clamp(f / e))
    } else {
        let c = d1.dot(r);
        if e < 1e-10 {
            (clamp(-c / a), 0.)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let s = if denom > 1e-10 { clamp((b * f - c * e) / denom) } else { 0. };
            let t = (b * s + f) / e;
            if t < 0. {
                (clamp(-c / a), 0.)
            } else if t > 1. {
                (clamp((b - c) / a), 1.)
            } else {
                (s, t)
            }
        }
    };
    (p0 + d1 * s).distance(q0 + d2 * t)
}

struct Boundary {
    owner: usize,
    face: i32,
    edge: i32,
    a: Vector3,
    b: Vector3,
}

/// Insertion order of grid cells is significant. A candidate found twice uses the first occurrence, and both
/// directions use the fit measured in that direction.
pub fn find_with_fit(
    meshes: &[Placed],
    parameters: &Parameters,
    filter: impl Fn(&Placed, &Placed) -> bool,
) -> Result<Vec<(Pair, EdgeFit)>> {
    const CELL: f32 = 4.;
    let mut edges = Vec::new();
    let mut grid = IndexMap::<(i32, i32), Vec<usize>>::new();
    let pad = parameters.max_separation;
    for (owner, m) in meshes.iter().enumerate() {
        for (f, face) in m.mesh.faces.iter().enumerate() {
            for k in edges_of(face) {
                if edge(m.mesh, k)?.opposite_face != NO_FACE {
                    continue;
                }
                let [a, b] = m.segment(k)?;
                let index = edges.len();
                edges.push(Boundary { owner, face: f as i32, edge: k, a, b });
                let cell = |v: f32| (v / CELL).floor() as i32;
                let (x0, x1) = (cell(min(a.x, b.x) - pad), cell(max(a.x, b.x) + pad));
                let (z0, z1) = (cell(min(a.z, b.z) - pad), cell(max(a.z, b.z) + pad));
                if (x0.abs_diff(x1) as u64 + 1).saturating_mul(z0.abs_diff(z1) as u64 + 1) > 1_000_000 {
                    return Err(Error::invalid_data("Navigation edge too large to stitch"));
                }
                for x in x0..=x1 {
                    for z in z0..=z1 {
                        grid.entry((x, z)).or_default().push(index);
                    }
                }
            }
        }
    }
    let mut found = HashSet::new();
    let mut result = Vec::new();
    for list in grid.values() {
        for (i, &left) in list.iter().enumerate() {
            let a = &edges[left];
            for &right in &list[i + 1..] {
                let b = &edges[right];
                if a.owner == b.owner {
                    continue;
                }
                let (x, y) = (&meshes[a.owner], &meshes[b.owner]);
                if !filter(x, y) || !found.insert((left, right)) {
                    continue;
                }
                let fit = fit(a.a, a.b, b.a, b.b);
                if fit.overlap <= 0. || fit.separation > pad {
                    continue;
                }
                let pair = Pair {
                    map_a: x.map_id.to_owned(),
                    name_a: x.name_id,
                    face_a: a.face,
                    edge_a: a.edge,
                    map_b: y.map_id.to_owned(),
                    name_b: y.name_id,
                    face_b: b.face,
                    edge_b: b.edge,
                };
                let reverse = pair.reversed();
                result.push((pair, fit));
                result.push((reverse, fit));
            }
        }
    }
    Ok(result)
}

pub fn find(
    meshes: &[Placed],
    parameters: &Parameters,
    filter: impl Fn(&Placed, &Placed) -> bool,
) -> Result<Vec<Pair>> {
    Ok(find_with_fit(meshes, parameters, filter)?
        .into_iter()
        .filter(|(_, fit)| parameters.accepts(fit))
        .map(|(pair, _)| pair)
        .collect())
}
