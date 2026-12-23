use sb_io::{Matrix4x4, Vector3};

/// A box along the axes. C#: `Veldrid.Utilities.BoundingBox`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BoundingBox {
    pub min: Vector3,
    pub max: Vector3,
}

impl BoundingBox {
    pub const fn new(min: Vector3, max: Vector3) -> Self {
        Self { min, max }
    }

    /// `BoundingBoxHelper.GenerateBoundingBox`: `half` is the distance from the centre to the sides.
    pub fn around(center: Vector3, half: Vector3) -> Self {
        Self::new(center - half, center + half)
    }

    /// The box of all points. C#: `CreateFromVertices` and `CreateFromPoints`.
    ///
    /// As in C#, a point that isn't finite doesn't count, except the first one: it makes the whole box NaN, and a
    /// [`Frustum`](super::Frustum) then never leaves it out.
    pub fn from_points(points: impl IntoIterator<Item = Vector3>) -> Option<Self> {
        let point = |p: Vector3| {
            let finite = p.x.is_finite() && p.y.is_finite() && p.z.is_finite();
            // Adding 0 turns -0 into 0
            if finite {
                p + Vector3::ZERO
            } else {
                Vector3::splat(f32::NAN)
            }
        };
        let mut points = points.into_iter().map(point);
        let first = points.next()?;
        let mut bounds = Self::new(first, first);
        for p in points {
            if p.x < bounds.min.x {
                bounds.min.x = p.x;
            }
            if p.x > bounds.max.x {
                bounds.max.x = p.x;
            }
            if p.y < bounds.min.y {
                bounds.min.y = p.y;
            }
            if p.y > bounds.max.y {
                bounds.max.y = p.y;
            }
            if p.z < bounds.min.z {
                bounds.min.z = p.z;
            }
            if p.z > bounds.max.z {
                bounds.max.z = p.z;
            }
        }
        Some(bounds)
    }

    pub fn center(self) -> Vector3 {
        (self.max + self.min) / 2.0
    }

    pub fn size(self) -> Vector3 {
        self.max - self.min
    }

    pub fn volume(self) -> f32 {
        if self.min == self.max {
            return 0.0;
        }
        let size = self.size();
        size.x * size.y * size.z
    }

    /// The volume that both boxes have in common. C#: `GetOverlapingVolume`.
    pub fn overlap(self, other: Self) -> f32 {
        let common = (self.max.min(other.max) - self.min.max(other.min)).max(Vector3::ZERO);
        common.x * common.y * common.z
    }

    pub fn corners(self) -> [Vector3; 8] {
        let (a, b) = (self.min, self.max);
        [
            Vector3::new(a.x, a.y, b.z),
            Vector3::new(b.x, a.y, b.z),
            Vector3::new(a.x, b.y, b.z),
            Vector3::new(b.x, b.y, b.z),
            Vector3::new(a.x, a.y, a.z),
            Vector3::new(b.x, a.y, a.z),
            Vector3::new(a.x, b.y, a.z),
            Vector3::new(b.x, b.y, a.z),
        ]
    }

    /// The box around this box after it was moved, turned or scaled.
    pub fn transform(self, matrix: &Matrix4x4) -> Self {
        let [first, rest @ ..] = self.corners().map(|corner| corner.transform(matrix));
        rest.into_iter().fold(Self::new(first, first), |all, p| Self::new(all.min.min(p), all.max.max(p)))
    }

    /// The box around both.
    pub fn combine(self, other: Self) -> Self {
        Self::new(self.min.min(other.min), self.max.max(other.max))
    }

    /// Whether the boxes touch.
    pub fn intersects(self, other: Self) -> bool {
        !(self.max.x < other.min.x
            || self.min.x > other.max.x
            || self.max.y < other.min.y
            || self.min.y > other.max.y
            || self.max.z < other.min.z
            || self.min.z > other.max.z)
    }

    /// Whether the boxes are at most `gap` apart. C#: `StudioMath.BoundsIntersect`.
    pub fn is_near(self, other: Self, gap: f32) -> bool {
        near_on_axis(self.max.x, self.min.x, other.max.x, other.min.x, gap)
            && near_on_axis(self.max.y, self.min.y, other.max.y, other.min.y, gap)
            && near_on_axis(self.max.z, self.min.z, other.max.z, other.min.z, gap)
    }
}

/// `StudioMath.CheckAxisBounds`
fn near_on_axis(max0: f32, min0: f32, max1: f32, min1: f32, gap: f32) -> bool {
    // `EpsGreaterThanOrEqual`
    let reaches = |a: f32, b: f32| a > b || (b <= a + gap && b >= a - gap);
    (reaches(min1, min0) && reaches(max0, min1))
        || (reaches(max1, min0) && reaches(max0, max1))
        || (reaches(min0, min1) && reaches(max1, min0))
        || (reaches(max0, min1) && reaches(max1, max0))
}
