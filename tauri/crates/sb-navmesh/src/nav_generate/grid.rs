//! Finding triangles by where they are, seen from above.

use std::collections::HashMap;

use sb_io::Vector3;

use crate::nav_model::{max, min};

/// Three corners.
pub type Triangle = [Vector3; 3];

/// A grid seen from above, whose cells list what is over them.
pub(super) struct Cells {
    size: f32,
    lists: HashMap<[i32; 2], Vec<usize>>,
}

impl Cells {
    pub fn new(size: f32) -> Self {
        Self { size, lists: HashMap::new() }
    }

    /// The grid of the triangles that a condition allows.
    pub fn of_triangles(triangles: &[Triangle], size: f32, is_wanted: impl Fn(&Triangle) -> bool) -> Self {
        let mut cells = Self::new(size);
        for (i, triangle) in triangles.iter().enumerate().filter(|(_, triangle)| is_wanted(triangle)) {
            cells.add(triangle, i);
        }
        cells
    }

    fn cell(&self, at: f32) -> i32 {
        (at / self.size).floor() as i32
    }

    /// Adds an item to every cell that the box around its corners touches.
    pub fn add(&mut self, corners: &[Vector3], item: usize) {
        let bounds = |axis: fn(&Vector3) -> f32| {
            let values = || corners.iter().map(axis);
            [values().fold(f32::MAX, min), values().fold(f32::MIN, max)].map(|at| self.cell(at))
        };
        let ([x0, x1], [z0, z1]) = (bounds(|corner| corner.x), bounds(|corner| corner.z));
        for x in x0..=x1 {
            for z in z0..=z1 {
                self.lists.entry([x, z]).or_default().push(item);
            }
        }
    }

    pub fn at(&self, x: f32, z: f32) -> &[usize] {
        self.lists.get(&[self.cell(x), self.cell(z)]).map_or(&[], Vec::as_slice)
    }

    /// The items of every cell between two places. One that is in several comes as often.
    pub fn between(&self, [x0, x1]: [f32; 2], [z0, z1]: [f32; 2]) -> impl Iterator<Item = usize> + '_ {
        let (columns, rows) = (self.cell(x0)..=self.cell(x1), self.cell(z0)..=self.cell(z1));
        let cells = columns.flat_map(move |x| rows.clone().map(move |z| [x, z]));
        cells.filter_map(|cell| self.lists.get(&cell)).flatten().copied()
    }
}

/// How much of a triangle's first two corners a point has, seen from above. `None` if it is upright.
pub(super) fn weights([a, b, c]: Triangle, x: f32, z: f32) -> Option<[f32; 2]> {
    let area = (b.z - c.z) * (a.x - c.x) + (c.x - b.x) * (a.z - c.z);
    (area.abs() >= 1e-9).then(|| {
        [
            ((b.z - c.z) * (x - c.x) + (c.x - b.x) * (z - c.z)) / area,
            ((c.z - a.z) * (x - c.x) + (a.x - c.x) * (z - c.z)) / area,
        ]
    })
}

/// The height of a triangle over a place. `None` if that is farther beside it than a tolerance, as a part of its size.
pub(super) fn height_at(triangle: Triangle, x: f32, z: f32, tolerance: f32) -> Option<f32> {
    let [u, v] = weights(triangle, x, z)?;
    let w = 1.0 - u - v;
    let is_in = u >= -tolerance && v >= -tolerance && w >= -tolerance;
    is_in.then(|| u * triangle[0].y + v * triangle[1].y + w * triangle[2].y)
}

/// The heights of the collision that can be walked on.
pub struct Surface<'a> {
    triangles: &'a [Triangle],
    cells: Cells,
}

impl<'a> Surface<'a> {
    pub fn new(triangles: &'a [Triangle]) -> Self {
        // The height of a wall says nothing about the floor
        let is_floor = |&[a, b, c]: &Triangle| {
            let normal = (b - a).cross(c - a);
            normal.length_squared() >= 1e-12 && normal.y.abs() / normal.length() >= 0.1
        };
        Self { triangles, cells: Cells::of_triangles(triangles, 4.0, is_floor) }
    }

    /// The height over or under a point that is nearest to it, within a range.
    pub fn nearest(&self, point: Vector3, range: f32) -> Option<f32> {
        // A vertex on the edge of a triangle is on both sides of it
        let heights = self.cells.at(point.x, point.z).iter();
        let heights = heights.filter_map(|&i| height_at(self.triangles[i], point.x, point.z, 1e-3));
        let distance = |y: f32| (y - point.y).abs();
        heights.filter(|&y| distance(y) <= range).reduce(|best, y| if distance(y) < distance(best) { y } else { best })
    }

    /// The point at the height of the collision there, if that is within a range.
    pub fn drop_onto(&self, point: Vector3, range: f32) -> Vector3 {
        Vector3 { y: self.nearest(point, range).unwrap_or(point.y), ..point }
    }
}

/// Triangles that lines can be blocked by.
pub(super) struct Solids<'a> {
    triangles: &'a [Triangle],
    cells: Cells,
}

impl<'a> Solids<'a> {
    pub fn new(triangles: &'a [Triangle]) -> Self {
        Self { triangles, cells: Cells::of_triangles(triangles, 4.0, |_| true) }
    }

    /// Whether any triangle is between two points.
    pub fn block(&self, from: Vector3, to: Vector3) -> bool {
        let line = to - from;
        let mut near =
            self.cells.between([min(from.x, to.x), max(from.x, to.x)], [min(from.z, to.z), max(from.z, to.z)]);
        near.any(|i| {
            // Möller and Trumbore's test
            let [a, b, c] = self.triangles[i];
            let (first, second) = (b - a, c - a);
            let h = line.cross(second);
            let determinant = first.dot(h);
            if determinant.abs() < 1e-9 {
                return false;
            }
            let inverse = 1.0 / determinant;
            let s = from - a;
            let u = s.dot(h) * inverse;
            if !(0.0..=1.0).contains(&u) {
                return false;
            }
            let q = s.cross(first);
            let v = line.dot(q) * inverse;
            let t = second.dot(q) * inverse;
            v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&t)
        })
    }
}
