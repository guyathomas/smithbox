//! Project generated faces and seeds onto the original map without crossing overpasses or switching floors.

use super::super::{
    surface::{height_at, Grid},
    triangles::xz,
    Polygon,
};
use crate::nav_rules::bounds;
use sb_io::{Error, Result, Vector3};

pub(super) struct Collision<'a> {
    grid: Grid,
    triangles: &'a [[Vector3; 3]],
}

impl<'a> Collision<'a> {
    pub fn new(points: &'a [Vector3]) -> Self {
        let triangles = points.as_chunks::<3>().0;
        let mut grid = Grid::default();
        for (i, &[a, b, c]) in triangles.iter().enumerate() {
            grid.insert(i, a.min(b.min(c)), a.max(b.max(c)));
        }
        Self { grid, triangles }
    }

    pub fn below(&self, p: Vector3, range: f32, accept: impl Fn(usize) -> bool) -> Option<usize> {
        let mut best = None;
        let mut drop = f32::MAX;
        for i in self.grid.at(p.x, p.z).filter(|&i| accept(i)) {
            let Some(y) = height_at(self.triangles[i], p, 1e-4) else { continue };
            let d = p.y - y;
            if d > -0.5 && d < range && (d < drop || (d == drop && Some(i) < best)) {
                drop = d;
                best = Some(i);
            }
        }
        best
    }
}

#[derive(Default)]
pub(super) struct Faces {
    grid: Grid,
    polygons: Vec<Polygon>,
    pub centres: Vec<Vector3>,
}

fn inside(c: &[Vector3], p: Vector3) -> bool {
    let mut hit = false;
    for (i, &a) in c.iter().enumerate() {
        let b = c[(i + c.len() - 1) % c.len()];
        if (a.z > p.z) != (b.z > p.z) && p.x < (b.x - a.x) * (p.z - a.z) / (b.z - a.z) + a.x {
            hit = !hit
        }
    }
    hit
}

fn distance(c: &[Vector3], p: Vector3) -> f32 {
    if inside(c, p) {
        return 0.;
    }
    let q = xz(p);
    let mut best = f32::MAX;
    for (i, &a) in c.iter().enumerate() {
        let (a, b) = (xz(a), xz(c[(i + 1) % c.len()]));
        let ab = b - a;
        let t = ((q - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0., 1.);
        best = best.min(q.distance(a + ab * t));
    }
    best
}

fn average(c: &[Vector3]) -> f32 {
    (c.iter().map(|p| p.y as f64).sum::<f64>() / c.len() as f64) as f32
}

impl Faces {
    pub fn add(&mut self, c: Polygon) -> Result<()> {
        if c.len() < 3 || c.iter().any(|&p| !super::super::finite(p)) {
            return Err(Error::invalid_data("Malformed face in current navigation map"));
        }
        let (lo, hi) = bounds(c.iter().copied());
        self.grid.insert(self.polygons.len(), lo, hi);
        self.centres.push(c.iter().copied().fold(Vector3::ZERO, |s, v| s + v) / c.len() as f32);
        self.polygons.push(c);
        Ok(())
    }

    pub fn under(&self, p: Vector3, below: f32, above: f32) -> Option<usize> {
        let mut best = None;
        let mut distance = f32::MAX;
        for i in self.grid.at(p.x, p.z) {
            let c = &self.polygons[i];
            if !inside(c, p) {
                continue;
            }
            let y = c[1..]
                .windows(2)
                .find_map(|pair| height_at([c[0], pair[0], pair[1]], p, 1e-4))
                .unwrap_or_else(|| average(c));
            let d = p.y - y;
            if d < -above || d > below {
                continue;
            }
            if d.abs() < distance || (d.abs() == distance && Some(i) < best) {
                distance = d.abs();
                best = Some(i);
            }
        }
        best
    }

    pub fn nearest(&self, p: Vector3) -> Option<usize> {
        self.under(p + Vector3::new(0., 0.3, 0.), 1.5, 0.5).or_else(|| {
            let mut best = None;
            let mut closest = 1.5;
            for i in self.grid.near(p, 1.5) {
                let c = &self.polygons[i];
                if (average(c) - p.y).abs() > 1.5 {
                    continue;
                }
                let d = distance(c, p);
                if d < closest {
                    best = Some(i);
                    closest = d
                }
            }
            best
        })
    }

    /// Keep a well-placed endpoint. Otherwise project to the closest side and inset slightly toward the face centre.
    pub fn project(&self, f: usize, p: Vector3) -> Vector3 {
        let c = &self.polygons[f];
        if inside(c, p) {
            return p;
        }
        let mut best = c[0];
        let mut closest = f32::MAX;
        for (i, &a) in c.iter().enumerate() {
            let ab = c[(i + 1) % c.len()] - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0., 1.);
            let q = a + ab * t;
            let d = q.distance_squared(p);
            if d < closest {
                closest = d;
                best = q
            }
        }
        let inward = self.centres[f] - best;
        let length = inward.length();
        if length < 1e-4 {
            self.centres[f]
        } else {
            best + inward * (length * 0.5).min(0.3) / length
        }
    }
}
