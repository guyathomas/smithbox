use std::f32::consts::{FRAC_PI_2, PI};

use sb_io::Vector3;
use sb_viewport::BoundingBox;

/// The points of a marker. It is drawn in one colour, so they are all there is.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub kind: ShapeKind,
    /// Two for each line, three for each triangle
    pub points: Vec<Vector3>,
    /// Where it is when the camera looks for it, which is larger than a small marker, so that there is something around it
    pub framing: BoundingBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    Lines,
    /// Seen from both sides
    Triangles,
    /// Triangles on which the shader draws a grid, see [`DebugMaterial`](crate::basic_shaders::DebugMaterial)
    Grid,
}

/// Which part of a capsule. One of any size is two domes and a tube between them, and a sphere is only the domes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapsulePart {
    /// Over y = 0, with a radius of 1
    Dome,
    /// From y = 0 to 1, with a radius of 1
    Tube,
}

/// From the surface of a sphere outwards. The lengths are in radii of the sphere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arrow {
    pub direction: Vector3,
    /// From the middle of the sphere
    pub length: f32,
    pub head: f32,
}

const ONE_AROUND: BoundingBox = BoundingBox::new(Vector3::splat(-1.0), Vector3::splat(1.0));

// The corners of a box: 1 is right, 2 up, 4 in front
const FACES: [[usize; 4]; 6] = [[6, 2, 3, 7], [4, 5, 1, 0], [4, 6, 7, 5], [1, 3, 2, 0], [0, 2, 6, 4], [5, 7, 3, 1]];

fn corners(min: Vector3, max: Vector3) -> [Vector3; 8] {
    let pick = |corner: usize, bit: usize, min: f32, max: f32| if corner & bit == 0 { min } else { max };
    std::array::from_fn(|corner| {
        Vector3::new(pick(corner, 1, min.x, max.x), pick(corner, 2, min.y, max.y), pick(corner, 4, min.z, max.z))
    })
}

/// Of a circle around y with a radius of 1
fn on_circle(number: usize, sides: usize) -> (f32, f32) {
    let (sin, cos) = (number as f32 / sides as f32 * PI * 2.0).sin_cos();
    (cos, sin)
}

/// The circles of a sphere from bottom to top, without its ends
fn sphere_rings(radius: f32, rings: usize, sides: usize) -> Vec<Vec<Vector3>> {
    let ring = |ring: usize| {
        let (height, width) = ((ring + 1) as f32 / (rings + 1) as f32 * PI - FRAC_PI_2).sin_cos();
        let point = |side| {
            let (x, z) = on_circle(side, sides);
            Vector3::new(x * width, height, z * width) * radius
        };
        (0..sides).map(point).collect()
    };
    (0..rings).map(ring).collect()
}

fn capsule_rings(part: CapsulePart) -> Vec<Vec<Vector3>> {
    const SIDES: usize = 16;
    const DOME_RINGS: usize = 5;
    let ring = |height: f32, width: f32| {
        let point = |side| {
            let (x, z) = on_circle(side, SIDES);
            Vector3::new(x * width, height, z * width)
        };
        (0..SIDES).map(point).collect()
    };
    match part {
        CapsulePart::Tube => [0.0, 1.0].map(|height| ring(height, 1.0)).into(),
        CapsulePart::Dome => {
            let angles = (0..=DOME_RINGS).map(|ring| ring as f32 / DOME_RINGS as f32 * FRAC_PI_2);
            angles.map(|angle| ring(angle.sin(), angle.cos())).collect()
        }
    }
}

/// Each point of a ring with the next one, and the last with the first
fn around<T: Copy>(ring: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    ring.iter().copied().zip(ring.iter().copied().cycle().skip(1))
}

impl Shape {
    fn empty(kind: ShapeKind) -> Self {
        // As in the C#, there is nothing to frame of a surface. It is drawn with lines, which have it.
        let framing = if kind == ShapeKind::Lines { ONE_AROUND } else { BoundingBox::default() };
        Self { kind, points: Vec::new(), framing }
    }

    /// Lines in one go, for overlays with many
    pub fn lines(lines: impl IntoIterator<Item = [Vector3; 2]>) -> Self {
        Self { points: lines.into_iter().flatten().collect(), ..Self::empty(ShapeKind::Lines) }.framed()
    }

    /// Triangles in one go, for overlays with many
    pub fn triangles(triangles: impl IntoIterator<Item = [Vector3; 3]>) -> Self {
        Self { points: triangles.into_iter().flatten().collect(), ..Self::empty(ShapeKind::Triangles) }.framed()
    }

    /// The edges of a box
    pub fn wire_box(min: Vector3, max: Vector3) -> Self {
        let corners = corners(min, max);
        let mut shape = Self::empty(ShapeKind::Lines);
        for (from, bit) in (0..8).flat_map(|from| [1, 2, 4].map(|bit| (from, bit))) {
            if from & bit == 0 {
                shape.line(corners[from], corners[from | bit]);
            }
        }
        shape
    }

    pub fn solid_box(min: Vector3, max: Vector3) -> Self {
        let mut shape = Self::empty(ShapeKind::Triangles);
        shape.add_box(min, max);
        shape
    }

    /// Circles around y, `rings` of them, and arcs from pole to pole, one for each of the `sides`. With 1 and 4 it is a diamond.
    pub fn wire_sphere(radius: f32, rings: usize, sides: usize) -> Self {
        let points = sphere_rings(radius, rings, sides);
        let mut shape = Self::empty(ShapeKind::Lines);
        let (Some(first), Some(last)) = (points.first(), points.last()) else { return shape };
        first.iter().for_each(|point| shape.line(*point, -Vector3::UNIT_Y * radius));
        last.iter().for_each(|point| shape.line(*point, Vector3::UNIT_Y * radius));
        shape.net(&points);
        shape
    }

    pub fn solid_sphere(radius: f32, rings: usize, sides: usize) -> Self {
        let mut shape = Self::empty(ShapeKind::Triangles);
        shape.add_sphere(Vector3::ZERO, radius, rings, sides);
        shape
    }

    /// With arrows that say how it is turned
    pub fn sphere_with_arrows(radius: f32, rings: usize, sides: usize, arrows: &[Arrow]) -> Self {
        let mut shape = Self::wire_sphere(radius, rings, sides);
        for arrow in arrows {
            let direction = arrow.direction.normalize();
            let tip = direction * (radius * arrow.length);
            let head = radius * arrow.head;
            let base = tip - direction * head;
            // Two directions square to the arrow, for the corners of its head
            let helper = if direction.y.abs() < 0.9 { Vector3::UNIT_Y } else { Vector3::UNIT_X };
            let side = direction.cross(helper).normalize() * head * 0.5;
            let other = direction.cross(side).normalize() * head * 0.5;
            shape.line(direction * radius, tip);
            for (corner, next) in around(&[base + side, base + other, base - side, base - other]) {
                shape.line(tip, corner);
                shape.line(corner, next);
            }
        }
        shape
    }

    /// From y = 0 to 1, with a radius of 1
    pub fn wire_cylinder(sides: usize) -> Self {
        let mut shape = Self::empty(ShapeKind::Lines);
        shape.net(&Self::cylinder_ends(sides));
        shape
    }

    /// From y = 0 to 1, with a radius of 1
    pub fn solid_cylinder(sides: usize) -> Self {
        let ends = Self::cylinder_ends(sides);
        let mut shape = Self::empty(ShapeKind::Triangles);
        for (end, middle) in ends.iter().zip([Vector3::ZERO, Vector3::UNIT_Y]) {
            around(end).for_each(|(point, next)| shape.triangle(middle, point, next));
        }
        for ((bottom, next_bottom), (top, next_top)) in around(&ends[0]).zip(around(&ends[1])) {
            shape.quad(top, bottom, next_bottom, next_top);
        }
        shape
    }

    fn cylinder_ends(sides: usize) -> [Vec<Vector3>; 2] {
        [0.0, 1.0].map(|y| {
            let point = |side| {
                let (x, z) = on_circle(side, sides);
                Vector3::new(x, y, z)
            };
            (0..sides).map(point).collect()
        })
    }

    pub fn wire_capsule(part: CapsulePart) -> Self {
        let mut shape = Self::empty(ShapeKind::Lines);
        shape.net(&capsule_rings(part));
        Self { framing: BoundingBox::new(Vector3::new(-1.0, 0.0, -1.0), Vector3::ONE), ..shape }
    }

    pub fn solid_capsule(part: CapsulePart) -> Self {
        let mut shape = Self::empty(ShapeKind::Triangles);
        for rings in capsule_rings(part).windows(2) {
            for ((low, next_low), (high, next_high)) in around(&rings[0]).zip(around(&rings[1])) {
                shape.quad(low, high, next_high, next_low);
            }
        }
        Self { framing: BoundingBox::new(Vector3::new(-1.0, 0.0, -1.0), Vector3::ONE), ..shape }
    }

    /// What a light shines on: its tip is where the light is, and its base is at z = 1 with a radius of 1
    pub fn light_cone() -> Self {
        const SIDES: usize = 24;
        const SPOKES: usize = 8;
        let ring = |z: f32| {
            let point = |side| {
                let (x, y) = on_circle(side, SIDES);
                Vector3::new(x * z, y * z, z)
            };
            (0..SIDES).map(point).collect::<Vec<_>>()
        };
        let base = ring(1.0);
        let mut shape = Self::empty(ShapeKind::Lines);
        around(&base).chain(around(&ring(0.5))).for_each(|(point, next)| shape.line(point, next));
        base.iter().step_by(SIDES / SPOKES).for_each(|point| shape.line(Vector3::ZERO, *point));
        shape.line(Vector3::ZERO, Vector3::UNIT_Z);
        shape
    }

    /// A trunk on y = 0, and a crown on it
    pub fn tree(trunk_height: f32, trunk_width: f32, crown_radius: f32) -> Self {
        let half = trunk_width / 2.0;
        let mut shape = Self::empty(ShapeKind::Triangles);
        shape.add_box(Vector3::new(-half, 0.0, -half), Vector3::new(half, trunk_height, half));
        shape.add_sphere(Vector3::new(0.0, trunk_height + crown_radius, 0.0), crown_radius, 11, 12);
        shape
    }

    /// From -1 to 1 in x and z
    pub fn grid() -> Self {
        let mut shape = Self::empty(ShapeKind::Grid);
        let corner = |x, z| Vector3::new(x, 0.0, z);
        shape.quad(corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0));
        shape
    }

    /// Around all of its points
    pub fn bounds(&self) -> BoundingBox {
        BoundingBox::from_points(self.points.iter().copied()).unwrap_or_default()
    }

    fn framed(self) -> Self {
        Self { framing: self.bounds(), ..self }
    }

    fn line(&mut self, from: Vector3, to: Vector3) {
        self.points.extend([from, to]);
    }

    fn triangle(&mut self, a: Vector3, b: Vector3, c: Vector3) {
        self.points.extend([a, b, c]);
    }

    fn quad(&mut self, a: Vector3, b: Vector3, c: Vector3, d: Vector3) {
        self.triangle(a, b, c);
        self.triangle(a, c, d);
    }

    /// Lines along rings, and from each to the next
    fn net(&mut self, rings: &[Vec<Vector3>]) {
        rings.iter().flat_map(|ring| around(ring)).for_each(|(point, next)| self.line(point, next));
        for pair in rings.windows(2) {
            pair[0].iter().zip(&pair[1]).for_each(|(low, high)| self.line(*low, *high));
        }
    }

    fn add_box(&mut self, min: Vector3, max: Vector3) {
        let corners = corners(min, max);
        for face in FACES {
            let [a, b, c, d] = face.map(|corner| corners[corner]);
            self.quad(a, b, c, d);
        }
    }

    fn add_sphere(&mut self, middle: Vector3, radius: f32, rings: usize, sides: usize) {
        let start = self.points.len();
        let points = sphere_rings(radius, rings, sides);
        let (Some(first), Some(last)) = (points.first(), points.last()) else { return };
        around(first).for_each(|(point, next)| self.triangle(point, -Vector3::UNIT_Y * radius, next));
        around(last).for_each(|(point, next)| self.triangle(Vector3::UNIT_Y * radius, point, next));
        for pair in points.windows(2) {
            for ((low, next_low), (high, next_high)) in around(&pair[0]).zip(around(&pair[1])) {
                self.quad(high, next_high, next_low, low);
            }
        }
        self.points[start..].iter_mut().for_each(|point| *point += middle);
    }
}
