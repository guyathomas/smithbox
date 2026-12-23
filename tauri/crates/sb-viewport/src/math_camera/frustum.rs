use sb_io::numerics::Plane;
use sb_io::Matrix4x4;

use super::BoundingBox;

/// The space that a view and projection matrix shows. C#: `Veldrid.Utilities.BoundingFrustum`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frustum {
    planes: [Plane; 6],
}

impl Frustum {
    pub fn new(view_projection: &Matrix4x4) -> Self {
        let columns = view_projection.transpose();
        let [x, y, z, w] = columns.rows();
        let planes = [w + x, w - x, w + y, w - y, z, w - z];
        Self { planes: planes.map(|p| Plane::new(p.xyz(), p.w).normalize()) }
    }

    /// Whether any of the box may be seen. C#: `Contains` isn't `Disjoint`. A box near a corner can be outside and
    /// still count, and a box that is NaN always counts.
    pub fn shows(&self, bounds: &BoundingBox) -> bool {
        let (min, max) = (bounds.min, bounds.max);
        !self.planes.iter().any(|plane| {
            let mut nearest = min;
            if plane.normal.x >= 0.0 {
                nearest.x = max.x;
            }
            if plane.normal.y >= 0.0 {
                nearest.y = max.y;
            }
            if plane.normal.z >= 0.0 {
                nearest.z = max.z;
            }
            plane.dot_coordinate(nearest) < 0.0
        })
    }
}
