//! ER and Nightreign place many of the assets of an open world map on its parent tile.
//! Move them by the grid offset, independent of how the views placed the maps.

use sb_io::Vector3;
use sb_navmesh::nav_model::{packed_map_id, profile::is_open_world};

#[derive(Clone, Copy)]
pub struct Tile([u8; 4]);
impl Tile {
    pub fn small(id: &str) -> Option<Self> {
        let coordinates = packed_map_id(id)?.to_be_bytes();
        (id.len() == 12 && is_open_world(id) && coordinates[3] % 10 == 0).then_some(Self(coordinates))
    }
    /// True for a parent/ancestor, false for an adjacent tile.
    pub fn related(self, other: &str) -> Option<bool> {
        let [area, x, z, version] = self.0;
        let [a, ox, oz, v] = packed_map_id(other)?.to_be_bytes();
        if a != area || v / 10 != version / 10 || other.len() != 12 || !is_open_world(other) {
            return None;
        }
        match v % 10 {
            0 if (x, z) != (ox, oz) && x.abs_diff(ox) <= 1 && z.abs_diff(oz) <= 1 => Some(false),
            1 if (x / 2, z / 2) == (ox, oz) => Some(true),
            2 if (x / 4, z / 4) == (ox, oz) => Some(true),
            _ => None,
        }
    }
}

pub struct Clip {
    min: Vector3,
    max: Vector3,
}

impl Clip {
    pub fn of(points: &[Vector3]) -> Self {
        let Some((&first, rest)) = points.split_first() else {
            return Self { min: Vector3::new(-128., 0., -128.), max: Vector3::new(128., 0., 128.) };
        };
        let mut bounds = Self { min: first, max: first };
        for &point in rest {
            bounds.min = bounds.min.min(point);
            bounds.max = bounds.max.max(point);
        }
        bounds
    }

    /// Clip only across X and Z. Preserve winding and interpolate height at each new corner.
    pub fn triangles(&self, points: &[Vector3]) -> Vec<Vector3> {
        let mut output = Vec::new();
        let mut poly = Vec::with_capacity(9);
        let mut next = Vec::with_capacity(9);
        let Self { min, max } = *self;
        for &[a, b, c] in points.as_chunks::<3>().0 {
            let lo = a.min(b).min(c);
            let hi = a.max(b).max(c);
            if hi.x < min.x || lo.x > max.x || hi.z < min.z || lo.z > max.z {
                continue;
            }
            if lo.x >= min.x && hi.x <= max.x && lo.z >= min.z && hi.z <= max.z {
                output.extend([a, b, c]);
                continue;
            }
            poly.clear();
            poly.extend([a, b, c]);
            for (x, limit, sign) in [(true, min.x, 1.), (true, max.x, -1.), (false, min.z, 1.), (false, max.z, -1.)] {
                let distance = |v: Vector3| sign * ((if x { v.x } else { v.z }) - limit);
                next.clear();
                for i in 0..poly.len() {
                    let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
                    let (dp, dq) = (distance(p), distance(q));
                    if dp >= 0. {
                        next.push(p)
                    }
                    if (dp >= 0.) != (dq >= 0.) {
                        next.push(p.lerp(q, dp / (dp - dq)))
                    }
                }
                std::mem::swap(&mut poly, &mut next);
                if poly.len() < 3 {
                    break;
                }
            }
            if poly.len() >= 3 {
                for pair in poly[1..].windows(2) {
                    output.extend([poly[0], pair[0], pair[1]])
                }
            }
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_and_ancestor_tiles_require_same_area_and_version() {
        let tile = Tile::small("m60_41_50_10").unwrap();
        assert_eq!(tile.related("m60_42_49_10"), Some(false));
        assert_eq!(tile.related("m60_20_25_11"), Some(true));
        assert_eq!(tile.related("m60_10_12_12"), Some(true));
        for different in ["m60_41_50_10", "m60_41_48_10", "m60_20_25_01", "m61_42_49_10", "m60_10_12_13"] {
            assert_eq!(tile.related(different), None);
        }
        assert!(Tile::small("m10_00_00_00").is_none());
    }

    #[test]
    fn neighbouring_geometry_clips_height_and_winding() {
        let clip = Clip::of(&[Vector3::ZERO, Vector3::new(1., 0., 1.)]);
        let a = Vector3::new(-1., 0., 0.);
        let b = Vector3::new(1., 2., 0.);
        let c = Vector3::new(1., 4., 1.);
        let p = Vector3::new(0., 1., 0.);
        let q = Vector3::new(0., 2., 0.5);
        assert_eq!(clip.triangles(&[a, b, c, p, b, c, a, a, a]), [p, b, c, p, c, q, p, b, c]);
    }
}
