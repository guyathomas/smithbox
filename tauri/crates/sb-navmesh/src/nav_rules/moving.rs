//! The vertices of a mesh that are being moved, for every kind of navmesh.

use std::collections::BTreeSet;

use sb_io::{Matrix4x4, Vector3};

use crate::nav_model::max;

/// Vertices as they were and as they are, and where their mesh is in the world.
#[derive(Debug, Clone)]
pub struct MovingVertices {
    original: Vec<Vector3>,
    vertices: Vec<Vector3>,
    world: Matrix4x4,
    inverse: Matrix4x4,
    touched: BTreeSet<usize>,
    /// The bounds of the vertices, in the mesh's own space
    bounds: (Vector3, Vector3),
    revision: u32,
}

/// Where a ray meets a navmesh, in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VertexHit {
    pub face: usize,
    pub distance: f32,
    pub point: Vector3,
}

/// The box around some points.
pub(crate) fn bounds(points: &[Vector3]) -> (Vector3, Vector3) {
    points.iter().fold((Vector3::splat(f32::MAX), Vector3::splat(f32::MIN)), |(low, high), &point| {
        (low.min(point), high.max(point))
    })
}

/// The bounds of a box that is somewhere else.
pub(crate) fn placed_bounds((low, high): (Vector3, Vector3), world: &Matrix4x4) -> (Vector3, Vector3) {
    let corner = |i: usize| {
        let on = |bit: usize, low: f32, high: f32| if i & bit != 0 { high } else { low };
        Vector3::new(on(1, low.x, high.x), on(2, low.y, high.y), on(4, low.z, high.z)).transform(world)
    };
    bounds(&std::array::from_fn::<_, 8, _>(corner))
}

impl MovingVertices {
    pub fn new(vertices: Vec<Vector3>, world: &Matrix4x4) -> Self {
        let mut moving = Self {
            bounds: bounds(&vertices),
            original: vertices.clone(),
            vertices,
            world: Matrix4x4::IDENTITY,
            inverse: Matrix4x4::IDENTITY,
            touched: BTreeSet::new(),
            revision: 0,
        };
        moving.set_world(world);
        moving
    }

    /// Where the navmesh is in the world. One that can't be undone, such as a size of 0, is left out.
    pub fn set_world(&mut self, world: &Matrix4x4) -> bool {
        let Some(inverse) = world.invert() else { return false };
        (self.world, self.inverse) = (*world, inverse);
        true
    }

    /// Where the vertices are now, in the mesh's own space.
    pub fn now(&self) -> &[Vector3] {
        &self.vertices
    }

    /// Counts the changes.
    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub fn moved_count(&self) -> usize {
        self.touched.iter().filter(|&&i| self.vertices[i] != self.original[i]).count()
    }

    pub fn is_edited(&self) -> bool {
        self.moved_count() > 0
    }

    pub fn in_world(&self, vertex: usize) -> Vector3 {
        self.vertices[vertex].transform(&self.world)
    }

    /// The bounds of the box around the vertices, in the world.
    pub fn world_bounds(&self) -> (Vector3, Vector3) {
        placed_bounds(self.bounds, &self.world)
    }

    /// The first face on a ray in the world. `hit` tells where a ray in the mesh's own space meets the mesh.
    pub(crate) fn ray_cast(
        &self,
        origin: Vector3,
        direction: Vector3,
        hit: impl Fn(Vector3, Vector3) -> Option<(usize, f32)>,
    ) -> Option<VertexHit> {
        let local_origin = origin.transform(&self.inverse);
        let local_direction = direction.transform_normal(&self.inverse);
        let (face, t) = hit(local_origin, local_direction)?;
        let point = (local_origin + local_direction * t).transform(&self.world);
        Some(VertexHit { face, distance: origin.distance(point), point })
    }

    /// Where the mesh is in the world, and the way back.
    pub(crate) fn placement(&self) -> (&Matrix4x4, &Matrix4x4) {
        (&self.world, &self.inverse)
    }

    pub(crate) fn local_bounds(&self) -> (Vector3, Vector3) {
        self.bounds
    }

    /// The one of some vertices that is nearest to a point in the world.
    pub fn nearest(&self, among: impl IntoIterator<Item = usize>, point: Vector3) -> Option<usize> {
        let mut best = (None, f32::MAX);
        for vertex in among {
            let distance = self.in_world(vertex).distance_squared(point);
            if distance < best.1 {
                best = (Some(vertex), distance);
            }
        }
        best.0
    }

    /// The vertices around a point in the world, with how much of a movement each takes: all of it within `inner`, and
    /// smoothly less over the radius beyond.
    pub fn falloff(&self, point: Vector3, inner: f32, radius: f32) -> Vec<(usize, f32)> {
        let (inner, radius) = (max(0.0, inner), max(0.0, radius));
        let reach = inner + radius;
        let (low, high) = self.world_bounds();
        if point.clamp(low, high).distance_squared(point) > reach * reach {
            return Vec::new();
        }
        let weight = |vertex: usize| {
            let distance = self.in_world(vertex).distance(point);
            if distance <= inner {
                Some(1.0)
            } else if radius > 0.0 && distance < reach {
                let x = 1.0 - (distance - inner) / radius;
                Some(x * x * (3.0 - 2.0 * x))
            } else {
                None
            }
        };
        (0..self.vertices.len()).filter_map(|vertex| Some((vertex, weight(vertex)?))).collect()
    }

    /// Moves vertices by their part of an offset in the world.
    pub fn move_by(&mut self, vertices: &[(usize, f32)], offset: Vector3) {
        let local = offset.transform_normal(&self.inverse);
        self.shift(vertices.iter().map(|&(vertex, weight)| (vertex, local * weight)));
    }

    /// Moves each vertex by an offset of its own in the world.
    pub fn move_each(&mut self, offsets: &[(usize, Vector3)]) {
        let inverse = self.inverse;
        self.shift(offsets.iter().map(|&(vertex, offset)| (vertex, offset.transform_normal(&inverse))));
    }

    fn shift(&mut self, offsets: impl ExactSizeIterator<Item = (usize, Vector3)>) {
        if offsets.len() == 0 {
            return;
        }
        for (vertex, offset) in offsets {
            self.vertices[vertex] += offset;
            self.touched.insert(vertex);
        }
        self.changed();
    }

    fn changed(&mut self) {
        self.bounds = bounds(&self.vertices);
        self.revision += 1;
    }

    /// Puts all vertices back.
    pub fn reset(&mut self) {
        self.vertices.clone_from(&self.original);
        self.touched.clear();
        self.changed();
    }
}
