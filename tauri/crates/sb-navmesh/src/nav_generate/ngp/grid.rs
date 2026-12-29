//! DS2 uses triangle containment rather than polygon crossings, so a seed exactly on a side belongs to a face.

use super::super::{surface::Grid, triangles::cross};
use sb_io::Vector3;

#[derive(Default)]
pub struct FaceGrid {
    cells: Grid,
    faces: Vec<(usize, usize, [Vector3; 3])>,
}

impl FaceGrid {
    pub fn add(&mut self, mesh: usize, face: usize, [a, b, c]: [Vector3; 3]) {
        self.cells.insert(self.faces.len(), a.min(b.min(c)), a.max(b.max(c)));
        self.faces.push((mesh, face, [a, b, c]));
    }

    /// Return the mesh, face and interpolated height of the closest floor within the vertical window.
    pub fn at(&self, p: Vector3, below: f32, above: f32) -> Option<(usize, usize, f32)> {
        let mut best = None;
        let mut distance = f32::MAX;
        let mut previous = usize::MAX;
        for i in self.cells.at(p.x, p.z) {
            let (m, f, [a, b, c]) = self.faces[i];
            let d = cross(a, b, c);
            if d.abs() < 1e-9 {
                continue;
            }
            let u = cross(b, c, p) / d;
            let v = cross(c, a, p) / d;
            let w = 1. - u - v;
            if u < -1e-4 || v < -1e-4 || w < -1e-4 {
                continue;
            }
            let y = u * a.y + v * b.y + w * c.y;
            if y < p.y - below || y > p.y + above {
                continue;
            }
            let delta = (y - p.y).abs();
            if delta < distance || (delta == distance && i < previous) {
                best = Some((m, f, y));
                distance = delta;
                previous = i;
            }
        }
        best
    }
}
