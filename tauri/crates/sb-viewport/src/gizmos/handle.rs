use std::f32::consts::PI;
use std::sync::LazyLock;

use sb_io::{Matrix4x4, Vector3};
use sb_settings::GizmosMode;

use crate::math_camera::Ray;

/// Along what a handle moves, turns or scales. C#: `GizmoState.Axis`, whose `None` is an `Option` here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Y,
    Z,
    Xy,
    Yz,
    Xz,
}

impl Axis {
    /// The axes that it goes along
    pub(super) fn directions(self) -> &'static [Vector3] {
        const AXES: [Vector3; 5] =
            [Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z, Vector3::UNIT_X, Vector3::UNIT_Z];
        match self {
            Self::X => &AXES[..1],
            Self::Y => &AXES[1..2],
            Self::Z => &AXES[2..3],
            Self::Xy => &AXES[..2],
            Self::Yz => &AXES[1..3],
            Self::Xz => &AXES[3..],
        }
    }

    /// The axis itself, or the one that stands on a plane. It gives a handle its colour.
    pub fn main(self) -> Self {
        match self {
            Self::X | Self::Yz => Self::X,
            Self::Y | Self::Xz => Self::Y,
            Self::Z | Self::Xy => Self::Z,
        }
    }

    pub(super) fn is_plane(self) -> bool {
        self.main() != self
    }

    /// A point of a handle that was made for X. The two other coordinates keep their order.
    fn place(self, along: f32, a: f32, b: f32) -> Vector3 {
        match self.main() {
            Self::X => Vector3::new(along, a, b),
            Self::Y => Vector3::new(a, along, b),
            _ => Vector3::new(a, b, along),
        }
    }
}

type Triangle = [Vector3; 3];

/// The triangles of a handle, around the point where the object is
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HandleShape {
    pub drawn: Vec<Triangle>,
    /// Larger where the handle is thin
    clickable: Vec<Triangle>,
}

/// In the order in which the pointer finds them
const MOVING: [Axis; 6] = [Axis::Yz, Axis::Xz, Axis::Xy, Axis::X, Axis::Y, Axis::Z];

static MOVE: LazyLock<Vec<(Axis, HandleShape)>> = LazyLock::new(|| {
    let shape = |axis: Axis| if axis.is_plane() { HandleShape::square(axis) } else { HandleShape::arrow(axis) };
    MOVING.map(|axis| (axis, shape(axis))).into()
});
static TURN: LazyLock<Vec<(Axis, HandleShape)>> =
    LazyLock::new(|| [Axis::X, Axis::Y, Axis::Z].map(|axis| (axis, HandleShape::ring(axis))).into());
static SCALE: LazyLock<Vec<(Axis, HandleShape)>> =
    LazyLock::new(|| [Axis::X, Axis::Y, Axis::Z].map(|axis| (axis, HandleShape::cube(axis))).into());

/// How far the arrows and the cubes reach. The other sizes are for this one.
const LENGTH: f32 = 5.0;

impl HandleShape {
    pub fn all(mode: GizmosMode) -> &'static [(Axis, Self)] {
        match mode {
            GizmosMode::Rotate => &TURN,
            GizmosMode::Scale => &SCALE,
            _ => &MOVE,
        }
    }

    /// The handle that the pointer is over. Where some cover each other, the nearest isn't asked for: planes come before arrows, and x
    /// before y and z.
    pub(super) fn find(mode: GizmosMode, ray: &Ray, world: &Matrix4x4) -> Option<Axis> {
        let is_hit = |triangle: &Triangle| ray.hit_triangle(triangle.map(|point| point.transform(world))).is_some();
        Self::all(mode).iter().find(|(_, shape)| shape.clickable.iter().any(is_hit)).map(|(axis, _)| *axis)
    }

    fn quad(list: &mut Vec<Triangle>, [a, b, c, d]: [Vector3; 4]) {
        list.extend([[a, b, c], [a, c, d]]);
    }

    fn arrow(axis: Axis) -> Self {
        const SIDES: usize = 12;
        const TIP_START: f32 = LENGTH - 1.25;
        const TIP_RADIUS: f32 = 0.25;
        const STEM_RADIUS: f32 = 0.075;
        const CLICK_RADIUS: f32 = TIP_RADIUS * 1.25;
        let mut shape = Self::default();
        let end = |length: f32| axis.place(length, 0.0, 0.0);
        for side in 0..SIDES {
            let edge = |radius: f32, along: f32| {
                [side, side + 1].map(|side| {
                    let (sin, cos) = (side as f32 / SIDES as f32 * PI * 2.0).sin_cos();
                    axis.place(along, cos * radius, sin * radius)
                })
            };
            let band = |radii: [f32; 2], ends: [f32; 2]| {
                let ([a, d], [b, c]) = (edge(radii[0], ends[0]), edge(radii[1], ends[1]));
                [a, b, c, d]
            };
            let [a, b] = edge(STEM_RADIUS, 0.0);
            let under_tip = band([STEM_RADIUS, TIP_RADIUS], [TIP_START; 2]);
            for list in [&mut shape.drawn, &mut shape.clickable] {
                list.push([Vector3::ZERO, a, b]);
                Self::quad(list, under_tip);
            }
            Self::quad(&mut shape.drawn, band([STEM_RADIUS; 2], [0.0, TIP_START]));
            Self::quad(&mut shape.clickable, band([CLICK_RADIUS; 2], [0.0, TIP_START]));
            let [a, b] = edge(TIP_RADIUS, TIP_START);
            shape.drawn.push([a, end(LENGTH), b]);
            let [a, b] = edge(CLICK_RADIUS, TIP_START);
            shape.clickable.push([a, end(LENGTH * 1.1), b]);
        }
        shape
    }

    fn square(axis: Axis) -> Self {
        const NEAR: f32 = 2.25;
        const FAR: f32 = NEAR + 0.75;
        let mut shape = Self::default();
        let corners = [(NEAR, NEAR), (FAR, NEAR), (FAR, FAR), (NEAR, FAR)].map(|(a, b)| axis.place(0.0, a, b));
        Self::quad(&mut shape.drawn, corners);
        shape.clickable.clone_from(&shape.drawn);
        shape
    }

    fn ring(axis: Axis) -> Self {
        const RADIUS: f32 = 3.0;
        const THICKNESS: f32 = 0.06;
        const PARTS: usize = 30;
        const SIDES: usize = 4;
        let torus = |thickness: f32| {
            let point = |part: usize, side: usize| {
                let (sin, cos) = (PI * 2.0 / PARTS as f32 * part as f32).sin_cos();
                let (out, across) = (PI * 2.0 / SIDES as f32 * side as f32).sin_cos();
                let radius = RADIUS + thickness * across;
                axis.place(thickness * out, cos * radius, sin * radius)
            };
            let mut list = Vec::new();
            for (part, side) in (0..PARTS).flat_map(|part| (0..SIDES).map(move |side| (part, side))) {
                let [a, b] = [side, side + 1].map(|side| point(part, side));
                let [c, d] = [side, side + 1].map(|side| point(part + 1, side));
                list.extend([[a, b, c], [b, d, c]]);
            }
            list
        };
        Self { drawn: torus(THICKNESS), clickable: torus(THICKNESS * 7.0) }
    }

    fn cube(axis: Axis) -> Self {
        const HALF: f32 = 0.3;
        // 1 is right, 2 up, 4 in front
        const FACES: [[usize; 4]; 6] =
            [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [3, 2, 6, 7], [1, 3, 7, 5], [2, 0, 4, 6]];
        let corner = |corner: usize| {
            let side = |bit: usize| if corner & bit == 0 { -HALF } else { HALF };
            axis.place(LENGTH, 0.0, 0.0) + Vector3::new(side(1), side(2), side(4))
        };
        let mut shape = Self::default();
        FACES.iter().for_each(|face| Self::quad(&mut shape.drawn, face.map(corner)));
        shape.clickable.clone_from(&shape.drawn);
        shape
    }
}
