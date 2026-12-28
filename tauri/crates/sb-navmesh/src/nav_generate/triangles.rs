//! Triangulate the walkable faces, split long edges on both sides together, then improve the minimum corner angle.

use super::{check_count, surface::Surface, GenerateStats, Polygon};
use crate::nav_model::NavGenParameters;
use crate::nav_nvm::model::point_key;
use sb_io::{Result, Vector2, Vector3};
use std::collections::HashMap;

pub(super) fn xz(v: Vector3) -> Vector2 {
    Vector2::new(v.x, v.z)
}
pub(super) fn length(a: Vector3, b: Vector3) -> f32 {
    xz(b - a).length()
}
pub(super) fn cross(a: Vector3, b: Vector3, c: Vector3) -> f32 {
    xz(b - a).cross(xz(c - a))
}

fn angle(p: Vector3, q: Vector3, r: Vector3) -> f32 {
    let (u, w) = (xz(q - p), xz(r - p));
    let l = u.length() * w.length();
    if l < 1e-9 {
        0.
    } else {
        (u.dot(w) / l).clamp(-1., 1.).acos() * 180. / std::f32::consts::PI
    }
}
pub(super) fn min_angle([a, b, c]: [Vector3; 3]) -> f32 {
    angle(a, b, c).min(angle(b, c, a).min(angle(c, a, b)))
}

pub(super) fn improves([s, t, c, d]: [Vector3; 4], sign: f32, max_edge: f32) -> bool {
    let before = min_angle([s, t, c]).min(min_angle([t, s, d]));
    let after = min_angle([c, s, d]).min(min_angle([d, t, c]));
    after > before + 1. && cross(c, s, d) * sign >= 1e-4 && cross(d, t, c) * sign >= 1e-4 && length(c, d) <= max_edge
}

pub(super) struct Faces {
    pub points: Vec<Vector3>,
    pub faces: Vec<[usize; 3]>,
    pub signs: Vec<f32>,
}

impl Faces {
    /// A shared index gives both sides of every coincident edge the same ids.
    pub fn new(polygons: Vec<Polygon>) -> Self {
        let mut points = Vec::new();
        let mut faces = Vec::with_capacity(polygons.len());
        let mut index = HashMap::new();
        let mut signs = Vec::new();
        for polygon in polygons {
            let ids: Vec<_> = polygon
                .into_iter()
                .map(|q| {
                    *index.entry(point_key(q)).or_insert_with(|| {
                        points.push(q);
                        points.len() - 1
                    })
                })
                .collect();
            if ids.len() < 3 {
                continue;
            }
            let a = ids[0];
            for pair in ids[1..].windows(2) {
                let (b, c) = (pair[0], pair[1]);
                if a != b && b != c && c != a {
                    faces.push([a, b, c]);
                    let area = cross(points[a], points[b], points[c]);
                    signs.push(if area == 0. { 0. } else { area.signum() });
                }
            }
        }
        Self { points, faces, signs }
    }
}

pub(super) fn triangulate(polygons: Vec<Polygon>) -> Vec<Polygon> {
    let mut result = Vec::with_capacity(polygons.len());
    for p in polygons {
        if p.len() == 3 {
            result.push(p);
            continue;
        }
        if p.len() < 3 {
            continue;
        }
        for pair in p[1..].windows(2) {
            if cross(p[0], pair[0], pair[1]).abs() / 2. > 1e-6 {
                result.push(vec![p[0], pair[0], pair[1]]);
            }
        }
    }
    result
}

type Side = ([u32; 3], [u32; 3]);

fn side(a: Vector3, b: Vector3) -> Side {
    let (a, b) = (point_key(a), point_key(b));
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

fn subdivide(t: Polygon, splits: &HashMap<Side, Vector3>, out: &mut Vec<Polygon>) {
    let mids = [0, 1, 2].map(|i| splits.get(&side(t[i], t[(i + 1) % 3])).copied());
    match mids {
        [None, None, None] => out.push(t),
        [Some(a), Some(b), Some(c)] => {
            out.extend([vec![t[0], a, c], vec![a, t[1], b], vec![c, b, t[2]], vec![a, b, c]])
        }
        _ => {
            // Rotate the triangle onto the only split (or unsplit) side.
            let one = mids.iter().flatten().count() == 1;
            let k = mids.iter().position(|m| m.is_some() == one).unwrap();
            let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            if let Some(mid) = mids[k] {
                out.extend([vec![a, mid, c], vec![mid, b, c]]);
            } else {
                let (bc, ca) = (mids[(k + 1) % 3].unwrap(), mids[(k + 2) % 3].unwrap());
                out.push(vec![bc, c, ca]);
                if length(a, bc) <= length(b, ca) {
                    out.extend([vec![a, b, bc], vec![a, bc, ca]]);
                } else {
                    out.extend([vec![a, b, ca], vec![b, bc, ca]]);
                }
            }
        }
    }
}

pub(super) fn refine(
    polygons: Vec<Polygon>,
    surface: Option<&Surface>,
    p: &NavGenParameters,
    stats: &mut GenerateStats,
) -> Result<Vec<Polygon>> {
    let mut triangles = triangulate(polygons);
    if p.triangle_edge > 0. {
        let limit = p.triangle_edge.max(0.5);
        let range = p.max_climb + 2. * p.cell_height;
        for _ in 0..12 {
            let mut splits = HashMap::new();
            for triangle in &triangles {
                for i in 0..3 {
                    let (a, b) = (triangle[i], triangle[(i + 1) % 3]);
                    if length(a, b) <= limit {
                        continue;
                    }
                    splits.entry(side(a, b)).or_insert_with(|| {
                        let mut mid = (a + b) / 2.;
                        if let Some(y) = surface.and_then(|s| s.nearest(mid, range)) {
                            mid.y = y
                        }
                        mid
                    });
                }
            }
            if splits.is_empty() {
                break;
            }
            stats.refined_edges += splits.len();
            let mut next = Vec::with_capacity(triangles.len());
            for triangle in triangles {
                subdivide(triangle, &splits, &mut next);
                check_count(next.len())?;
            }
            triangles = next;
        }
    }
    Ok(flip(triangles, surface, p, stats))
}

fn sides(f: [usize; 3]) -> [(usize, usize); 3] {
    [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])]
}

pub(super) fn flip(
    triangles: Vec<Polygon>,
    surface: Option<&Surface>,
    p: &NavGenParameters,
    stats: &mut GenerateStats,
) -> Vec<Polygon> {
    let range = p.max_climb + 2. * p.cell_height;
    let error = p.contour_error.max(0.15);
    let max_edge = if p.triangle_edge > 0. { p.triangle_edge * 1.5 } else { f32::MAX };
    let fits = |q: Vector3| surface.is_none_or(|s| s.nearest(q, range).is_some_and(|y| (y - q.y).abs() <= error));
    let Faces { points, mut faces, mut signs } = Faces::new(triangles);
    let mut owner = HashMap::new();
    for (i, &f) in faces.iter().enumerate() {
        for key in sides(f) {
            owner.insert(key, i);
        }
    }
    for _ in 0..6 {
        let mut count = 0;
        for i in 0..faces.len() {
            for k in 0..3 {
                let g = faces[i];
                let (s, t, c) = (g[k], g[(k + 1) % 3], g[(k + 2) % 3]);
                let Some(&other) = owner.get(&(t, s)) else { continue };
                if other == i {
                    continue;
                }
                let h = faces[other];
                let Some(j) = h.iter().position(|&v| v == t) else { continue };
                if h[(j + 1) % 3] != s {
                    continue;
                }
                let d = h[(j + 2) % 3];
                if d == c || owner.contains_key(&(c, d)) || owner.contains_key(&(d, c)) {
                    continue;
                }
                let quad = [s, t, c, d].map(|v| points[v]);
                if !improves(quad, signs[i], max_edge) {
                    continue;
                }
                let [a, b, u, v] = quad;
                if !fits((u + v) / 2.) || !fits((u + a + v) / 3.) || !fits((v + b + u) / 3.) {
                    continue;
                }
                for f in [i, other] {
                    for key in sides(faces[f]) {
                        if owner.get(&key) == Some(&f) {
                            owner.remove(&key);
                        }
                    }
                }
                faces[i] = [c, s, d];
                faces[other] = [d, t, c];
                signs[other] = signs[i];
                for f in [i, other] {
                    for key in sides(faces[f]) {
                        owner.insert(key, f);
                    }
                }
                count += 1;
            }
        }
        if count == 0 {
            break;
        }
        stats.flipped_edges += count;
    }
    faces.into_iter().map(|f| f.map(|v| points[v]).to_vec()).collect()
}
