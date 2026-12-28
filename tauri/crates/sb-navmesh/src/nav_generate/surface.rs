//! Collision height and segment queries in X/Z. Keep input order when two floors are the same distance away.

use sb_io::Vector3;
use std::collections::HashMap;

const CELL: f32 = 4.;
const EXTRA_CELLS: u64 = 1 << 20;

struct Wide {
    index: usize,
    x0: i32,
    x1: i32,
    z0: i32,
    z1: i32,
}

#[derive(Default)]
pub(super) struct Grid<const SIZE: i32 = 4> {
    cells: HashMap<(i32, i32), Vec<usize>>,
    wide: Vec<Wide>,
    extra_cells: u64,
}

fn cell(v: f32) -> i32 {
    (v / CELL).floor() as i32
}
fn cells(x0: i32, x1: i32, z0: i32, z1: i32) -> u64 {
    (u64::from(x1.abs_diff(x0)) + 1).saturating_mul(u64::from(z1.abs_diff(z0)) + 1)
}

impl<const SIZE: i32> Grid<SIZE> {
    pub fn insert(&mut self, i: usize, lo: Vector3, hi: Vector3) {
        let cell = |v: f32| (v / SIZE as f32).floor() as i32;
        let (x0, x1, z0, z1) = (cell(lo.x), cell(hi.x), cell(lo.z), cell(hi.z));
        // Give each triangle four cells for ordinary corner overlaps. Bound the remaining replication
        // across the whole grid so many long diagonals cannot multiply the allocation without limit.
        let count = cells(x0, x1, z0, z1);
        let extra = count.saturating_sub(4);
        if count > 16384 || extra > EXTRA_CELLS - self.extra_cells {
            self.wide.push(Wide { index: i, x0, x1, z0, z1 });
            return;
        }
        self.extra_cells += extra;
        for x in x0..=x1 {
            for z in z0..=z1 {
                self.cells.entry((x, z)).or_default().push(i)
            }
        }
    }

    pub fn at(&self, x: f32, z: f32) -> impl Iterator<Item = usize> + '_ {
        let cell = |v: f32| (v / SIZE as f32).floor() as i32;
        self.at_cell(cell(x), cell(z))
    }

    // Indices are inserted in ascending order. Merge in that order so tied height and proximity tests
    // see exactly the same faces whether the grid replicated them or kept a single broad entry.
    fn at_cell(&self, x: i32, z: i32) -> impl Iterator<Item = usize> + '_ {
        let mut local = self.cells.get(&(x, z)).into_iter().flatten().copied().peekable();
        let mut broad = self
            .wide
            .iter()
            .filter(move |w| x >= w.x0 && x <= w.x1 && z >= w.z0 && z <= w.z1)
            .map(|w| w.index)
            .peekable();
        std::iter::from_fn(move || match (local.peek(), broad.peek()) {
            (Some(a), Some(b)) if a > b => broad.next(),
            (Some(_), _) => local.next(),
            _ => broad.next(),
        })
    }

    pub fn near(&self, p: Vector3, range: f32) -> impl Iterator<Item = usize> + '_ {
        let cell = |v: f32| (v / SIZE as f32).floor() as i32;
        let (x0, x1, z0, z1) = (cell(p.x - range), cell(p.x + range), cell(p.z - range), cell(p.z + range));
        (x0..=x1).flat_map(move |x| (z0..=z1).flat_map(move |z| self.at_cell(x, z)))
    }
}

pub(super) struct Surface<'a> {
    triangles: &'a [[Vector3; 3]],
    grid: Grid,
}

impl<'a> Surface<'a> {
    pub fn new(vertices: &'a [Vector3]) -> Self {
        let triangles = vertices.as_chunks::<3>().0;
        let mut grid = Grid::default();
        for (i, &[a, b, c]) in triangles.iter().enumerate() {
            let n = (b - a).cross(c - a);
            if n.length_squared() < 1e-12 || n.y.abs() / n.length() < 0.1 {
                continue;
            }
            grid.insert(i, a.min(b.min(c)), a.max(b.max(c)));
        }
        Self { triangles, grid }
    }

    pub fn nearest(&self, p: Vector3, range: f32) -> Option<f32> {
        let mut best = None;
        let mut distance = f32::MAX;
        let mut previous = usize::MAX;
        for i in self.grid.at(p.x, p.z) {
            let Some(y) = height_at(self.triangles[i], p, 1e-3) else { continue };
            let d = (y - p.y).abs();
            if d <= range && (d < distance || (d == distance && i < previous)) {
                best = Some(y);
                distance = d;
                previous = i;
            }
        }
        best
    }

    pub fn snap(&self, mut p: Vector3, range: f32) -> Vector3 {
        if let Some(y) = self.nearest(p, range) {
            p.y = y
        }
        p
    }
}

pub(super) fn height_at([a, b, c]: [Vector3; 3], p: Vector3, tolerance: f32) -> Option<f32> {
    let d = (b.z - c.z) * (a.x - c.x) + (c.x - b.x) * (a.z - c.z);
    if d.abs() < 1e-9 {
        return None;
    }
    let u = ((b.z - c.z) * (p.x - c.x) + (c.x - b.x) * (p.z - c.z)) / d;
    let v = ((c.z - a.z) * (p.x - c.x) + (a.x - c.x) * (p.z - c.z)) / d;
    let w = 1. - u - v;
    if u < -tolerance || v < -tolerance || w < -tolerance {
        None
    } else {
        Some(u * a.y + v * b.y + w * c.y)
    }
}

/// Vertical collision triangles are not floors but must still block links.
pub(super) struct Solids<'a> {
    triangles: &'a [[Vector3; 3]],
    grid: Grid,
    seen: Vec<u32>,
    stamp: u32,
}

impl<'a> Solids<'a> {
    pub fn new(vertices: &'a [Vector3]) -> Self {
        let triangles = vertices.as_chunks::<3>().0;
        let mut grid = Grid::default();
        for (i, &[a, b, c]) in triangles.iter().enumerate() {
            grid.insert(i, a.min(b.min(c)), a.max(b.max(c)));
        }
        Self { triangles, grid, seen: vec![0; triangles.len()], stamp: 0 }
    }

    pub fn hits(&mut self, p: Vector3, q: Vector3) -> bool {
        let (lo, hi) = (p.min(q), p.max(q));
        let (x0, x1, z0, z1) = (cell(lo.x), cell(hi.x), cell(lo.z), cell(hi.z));
        let dir = q - p;
        if cells(x0, x1, z0, z1) > 16384 {
            return self.triangles.iter().any(|&t| segment(t, p, dir));
        }
        if self.grid.wide.iter().any(|w| segment(self.triangles[w.index], p, dir)) {
            return true;
        }
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            self.seen.fill(0);
            self.stamp = 1
        }
        for x in x0..=x1 {
            for z in z0..=z1 {
                let Some(indices) = self.grid.cells.get(&(x, z)) else { continue };
                for &i in indices {
                    if self.seen[i] == self.stamp {
                        continue;
                    }
                    self.seen[i] = self.stamp;
                    if segment(self.triangles[i], p, dir) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

fn segment([a, b, c]: [Vector3; 3], p: Vector3, dir: Vector3) -> bool {
    let (e1, e2) = (b - a, c - a);
    let h = dir.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-9 {
        return false;
    }
    let inv = 1. / det;
    let s = p - a;
    let u = s.dot(h) * inv;
    if !(0. ..=1.).contains(&u) {
        return false;
    }
    let qv = s.cross(e1);
    let v = dir.dot(qv) * inv;
    v >= 0. && u + v <= 1. && (0. ..=1.).contains(&(e2.dot(qv) * inv))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broad_rectangles_respect_a_cumulative_budget_and_keep_query_order() {
        let mut grid = Grid::<4> { extra_cells: EXTRA_CELLS - 1, ..Default::default() };
        grid.insert(0, Vector3::ZERO, Vector3::UNIT_X);
        grid.insert(1, Vector3::ZERO, Vector3::splat(508.));
        grid.insert(2, Vector3::ZERO, Vector3::UNIT_X);
        grid.insert(3, Vector3::splat(-508.), Vector3::ZERO);
        assert_eq!(grid.wide.len(), 2);
        assert_eq!(grid.cells.len(), 1);
        assert_eq!(grid.at(0., 0.).collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert_eq!(grid.at(17., 20.).collect::<Vec<_>>(), [1]);
        assert_eq!(grid.at(-5., -4.).collect::<Vec<_>>(), [3]);
        assert_eq!(grid.at(20., -5.).count(), 0);
        assert_eq!(grid.near(Vector3::ZERO, 1.5).collect::<Vec<_>>(), [3, 3, 3, 0, 1, 2, 3]);
    }
}
