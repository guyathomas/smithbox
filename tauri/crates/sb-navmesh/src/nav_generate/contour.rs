//! Restore mounds and dips inside a large Recast face. Split a shared edge just once, on both sides.
//! A missing sample or sudden step prevents the split from jumping to another floor.

use super::{check_count, geometry::area, surface::Surface, triangles::length, GenerateStats, Polygon};
use crate::nav_model::NavGenParameters;
use crate::nav_nvm::model::point_key;
use sb_io::{Result, Vector3};
use std::collections::HashMap;

fn pair(a: Vector3, b: Vector3) -> (Vector3, Vector3) {
    if a.x < b.x || (a.x == b.x && (a.z < b.z || (a.z == b.z && a.y <= b.y))) {
        (a, b)
    } else {
        (b, a)
    }
}

pub(super) fn run(
    mut polygons: Vec<Polygon>,
    surface: &Surface,
    p: &NavGenParameters,
    stats: &mut GenerateStats,
) -> Result<Vec<Polygon>> {
    let range = p.max_climb + 2. * p.cell_height;
    let min_split = p.contour_min_edge.max(0.05) * 2.;
    let off = |q: Vector3| surface.nearest(q, range).is_some_and(|y| (y - q.y).abs() > p.contour_error);
    let tan_max = (p.max_slope.clamp(1., 89.) * std::f32::consts::PI / 180.).tan();
    let walkable = |a: Vector3, b: Vector3| (b.y - a.y).abs() <= tan_max * length(a, b) + 1e-4;
    let continuous = |a: Vector3, b: Vector3| {
        let step = length(a, b) / 8.;
        let mut last = None;
        for i in 0..=8 {
            let Some(y) = surface.nearest(a.lerp(b, i as f32 / 8.), range) else { return false };
            if last.is_some_and(|l: f32| (y - l).abs() > tan_max * step + p.cell_height) {
                return false;
            }
            last = Some(y);
        }
        true
    };

    for _ in 0..8 {
        let mut split = HashMap::new();
        for face in &polygons {
            for k in 0..face.len() {
                let (a, b) = pair(face[k], face[(k + 1) % face.len()]);
                let key = (point_key(a), point_key(b));
                if split.contains_key(&key) || length(a, b) < min_split {
                    continue;
                }
                let mid = (a + b) / 2.;
                if !off(mid) {
                    continue;
                }
                let placed = surface.snap(mid, range);
                if walkable(a, placed) && walkable(placed, b) && continuous(a, b) {
                    split.insert(key, placed);
                }
            }
        }
        let mut count = 0;
        let mut next = Vec::with_capacity(polygons.len());
        for face in polygons {
            let centre = face.iter().copied().fold(Vector3::ZERO, |s, v| s + v) / face.len() as f32;
            let ground = surface.snap(centre, range);
            let interior = area(&face) >= min_split * min_split / 4. && off(centre);
            let reachable =
                face.iter().all(|&q| walkable(q, ground)) && (!interior || face.iter().all(|&q| continuous(q, centre)));
            let centre_off = interior && reachable;
            let mut outline = Vec::with_capacity(face.len() * 2);
            let mut last = 0;
            for k in 0..face.len() {
                outline.push(face[k]);
                let (a, b) = pair(face[k], face[(k + 1) % face.len()]);
                if let Some(&mid) = split.get(&(point_key(a), point_key(b))) {
                    outline.push(mid);
                    last = k;
                }
            }
            if outline.len() == face.len() && !centre_off {
                next.push(face);
                continue;
            }
            count += 1;
            if face.len() == 3 && outline.len() == 4 && !centre_off {
                let (a, b, c) = (face[last], face[(last + 1) % 3], face[(last + 2) % 3]);
                let mid = outline[last + 1];
                next.extend([vec![a, mid, c], vec![mid, b, c]]);
            } else {
                let hub = if reachable { ground } else { centre };
                for k in 0..outline.len() {
                    let t = [outline[k], outline[(k + 1) % outline.len()], hub];
                    if area(&t) > 1e-5 {
                        next.push(t.to_vec())
                    }
                }
            }
            check_count(next.len())?;
        }
        polygons = next;
        if count == 0 {
            break;
        }
        stats.contoured_faces += count;
    }
    Ok(polygons)
}
