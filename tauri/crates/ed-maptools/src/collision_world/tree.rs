use sb_io::Vector3;

use super::reader::{Triangles, NO_MATERIAL};

/// A leaf has at most this many triangles, unless their centres are in one place.
const LEAF_SIZE: usize = 6;
const BINS: usize = 12;
/// What a query keeps to visit later. A tree that is deeper than this loses the parts below.
const STACK: usize = 64;

/// The triangles of one collision in world space, in a tree of boxes that finds those near a ray or in a box
/// (`FirstPersonTriangleTree`).
#[derive(Debug, Default)]
pub struct TriangleTree {
    /// Three for each triangle, in the order of the leaves.
    corners: Vec<Vector3>,
    /// One for each triangle, or none at all.
    materials: Vec<u32>,
    nodes: Vec<Node>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Node {
    min: Vector3,
    max: Vector3,
    /// The first triangle of a leaf, or the first of the two children, which are next to each other.
    start: usize,
    /// 0 when it has children.
    count: usize,
}

/// A triangle that is found by a ray.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TreeHit {
    pub distance: f32,
    pub triangle: usize,
}

struct Builder {
    centroids: Vec<Vector3>,
    bounds: Vec<(Vector3, Vector3)>,
    order: Vec<usize>,
}

const NOTHING: (Vector3, Vector3) = (Vector3::splat(f32::MAX), Vector3::splat(f32::MIN));

fn joined(bounds: (Vector3, Vector3), other: (Vector3, Vector3)) -> (Vector3, Vector3) {
    (bounds.0.min(other.0), bounds.1.max(other.1))
}

impl TriangleTree {
    /// Leaves out triangles without a surface, and those that aren't anywhere.
    pub fn new(triangles: &Triangles) -> Self {
        let points = triangles.points.as_chunks::<3>().0;
        let is_there = |[a, b, c]: &[Vector3; 3]| {
            let is_finite = [a, b, c].into_iter().all(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite());
            is_finite && (*b - *a).cross(*c - *a).length_squared() >= 1e-12
        };
        let kept: Vec<_> = (0..points.len()).filter(|i| is_there(&points[*i])).collect();
        let mut builder = Builder {
            centroids: kept.iter().map(|i| (points[*i][0] + points[*i][1] + points[*i][2]) / 3.0).collect(),
            bounds: kept
                .iter()
                .map(|i| {
                    let [a, b, c] = points[*i];
                    (a.min(b.min(c)), a.max(b.max(c)))
                })
                .collect(),
            order: (0..kept.len()).collect(),
        };
        let nodes = builder.build();
        let has_materials = triangles.materials.len() == points.len();
        Self {
            corners: builder.order.iter().flat_map(|i| points[kept[*i]]).collect(),
            materials: if has_materials {
                builder.order.iter().map(|i| triangles.materials[kept[*i]]).collect()
            } else {
                Vec::new()
            },
            nodes,
        }
    }

    pub fn len(&self) -> usize {
        self.corners.len() / 3
    }

    pub fn is_empty(&self) -> bool {
        self.corners.is_empty()
    }

    /// How many boxes it has.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// The box around all triangles. Both are zero when there are none.
    pub fn bounds(&self) -> (Vector3, Vector3) {
        self.nodes.first().map(|node| (node.min, node.max)).unwrap_or_default()
    }

    pub fn memory(&self) -> usize {
        size_of_val(&*self.corners) + size_of_val(&*self.materials) + size_of_val(&*self.nodes)
    }

    pub fn triangle(&self, triangle: usize) -> [Vector3; 3] {
        self.corners.as_chunks::<3>().0[triangle]
    }

    /// `NO_MATERIAL` when it isn't known.
    pub fn material(&self, triangle: usize) -> u32 {
        self.materials.get(triangle).copied().unwrap_or(NO_MATERIAL)
    }

    pub fn normal(&self, triangle: usize) -> Vector3 {
        let [a, b, c] = self.triangle(triangle);
        let normal = (b - a).cross(c - a);
        let length = normal.length();
        if length > 0.0 {
            normal / length
        } else {
            Vector3::UNIT_Y
        }
    }

    /// The nearest triangle that a ray meets, from either side. `direction` has a length of 1.
    pub fn ray_cast(&self, origin: Vector3, direction: Vector3, max_distance: f32) -> Option<TreeHit> {
        let mut best = max_distance;
        let mut hit = None;
        if self.nodes.is_empty() {
            return None;
        }
        let inverse = inverse(direction);
        let near = |node: &Node, best| ray_box(origin, inverse, (node.min, node.max), best);
        let mut stack = vec![0];
        while let Some(node) = stack.pop() {
            let node = &self.nodes[node];
            if near(node, best).is_none() {
                continue;
            }
            if node.count > 0 {
                for triangle in node.start..node.start + node.count {
                    let distance = ray_triangle(origin, direction, self.triangle(triangle));
                    if let Some(distance) = distance.filter(|distance| *distance < best) {
                        best = distance;
                        hit = Some(TreeHit { distance, triangle });
                    }
                }
                continue;
            }
            if stack.len() + 2 > STACK {
                continue;
            }
            // The nearer child last, as that one is visited first
            let (left, right) = (node.start, node.start + 1);
            match (near(&self.nodes[left], best), near(&self.nodes[right], best)) {
                (Some(a), Some(b)) if a <= b => stack.extend([right, left]),
                (Some(_), Some(_)) => stack.extend([left, right]),
                (Some(_), None) => stack.push(left),
                (None, Some(_)) => stack.push(right),
                (None, None) => {}
            }
        }
        hit
    }

    /// Visits the triangles whose boxes meet a box.
    pub fn overlap(&self, bounds: (Vector3, Vector3), mut visit: impl FnMut(usize, [Vector3; 3])) {
        let mut stack = if self.nodes.is_empty() { Vec::new() } else { vec![0] };
        while let Some(node) = stack.pop() {
            let node = &self.nodes[node];
            if !boxes_meet(bounds, (node.min, node.max)) {
                continue;
            }
            for triangle in node.start..node.start + node.count {
                let corners @ [a, b, c] = self.triangle(triangle);
                if boxes_meet(bounds, (a.min(b.min(c)), a.max(b.max(c)))) {
                    visit(triangle, corners);
                }
            }
            if node.count == 0 && stack.len() + 2 <= STACK {
                stack.extend([node.start, node.start + 1]);
            }
        }
    }
}

impl Builder {
    /// Splits the triangles until the leaves are small, and leaves `order` with those of a leaf together.
    fn build(&mut self) -> Vec<Node> {
        let count = self.order.len();
        if count == 0 {
            return Vec::new();
        }
        let mut nodes = vec![Node::default()];
        let mut stack = vec![(0, 0, count)];
        while let Some((node, start, count)) = stack.pop() {
            let run = &self.order[start..start + count];
            let (min, max) = run.iter().fold(NOTHING, |all, i| joined(all, self.bounds[*i]));
            let centers = run.iter().fold(NOTHING, |all, i| joined(all, (self.centroids[*i], self.centroids[*i])));
            let split = if count > LEAF_SIZE { self.split(start, count, centers) } else { start };
            if split <= start || split >= start + count {
                nodes[node] = Node { min, max, start, count };
                continue;
            }
            let left = nodes.len();
            nodes[node] = Node { min, max, start: left, count: 0 };
            nodes.extend([Node::default(); 2]);
            stack.push((left + 1, split, start + count - split));
            stack.push((left, start, split - start));
        }
        nodes
    }

    /// Moves the triangles of a run so that those before the result and those from it on make the smallest boxes.
    fn split(&mut self, start: usize, count: usize, (low, high): (Vector3, Vector3)) -> usize {
        let extent = high - low;
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            |v: Vector3| v.x
        } else if extent.y >= extent.z {
            |v: Vector3| v.y
        } else {
            |v: Vector3| v.z
        };
        let half = start + count / 2;
        let (low, size) = (axis(low), axis(extent));
        if size < 1e-6 {
            // No split separates centres in one place
            return half;
        }
        let bin_of = |centroid: Vector3| (((axis(centroid) - low) / size * BINS as f32) as usize).min(BINS - 1);

        let mut bins = [(0usize, NOTHING); BINS];
        for i in &self.order[start..start + count] {
            let (count, bounds) = &mut bins[bin_of(self.centroids[*i])];
            *count += 1;
            *bounds = joined(*bounds, self.bounds[*i]);
        }
        // What the bins after each one cost together, then those before
        let mut after = [(0, 0.0); BINS];
        let mut right = (0, NOTHING);
        for bin in (1..BINS).rev() {
            right = with_bin(right, bins[bin]);
            after[bin] = (right.0, if right.0 > 0 { area(right.1) } else { 0.0 });
        }
        let mut left = (0, NOTHING);
        let mut best = (f32::MAX, None);
        for bin in 0..BINS - 1 {
            left = with_bin(left, bins[bin]);
            let (right_count, right_area) = after[bin + 1];
            if left.0 == 0 || right_count == 0 {
                continue;
            }
            let cost = area(left.1) * left.0 as f32 + right_area * right_count as f32;
            if cost < best.0 {
                best = (cost, Some(bin));
            }
        }
        let Some(last) = best.1 else { return half };

        let (mut from, mut to) = (start, start + count);
        while from < to {
            if bin_of(self.centroids[self.order[from]]) <= last {
                from += 1;
            } else {
                to -= 1;
                self.order.swap(from, to);
            }
        }
        from
    }
}

type Bin = (usize, (Vector3, Vector3));

fn with_bin(all: Bin, bin: Bin) -> Bin {
    if bin.0 > 0 {
        (all.0 + bin.0, joined(all.1, bin.1))
    } else {
        all
    }
}

fn area((min, max): (Vector3, Vector3)) -> f32 {
    let size = (max - min).max(Vector3::ZERO);
    size.x * size.y + size.y * size.z + size.z * size.x
}

pub(super) fn boxes_meet(a: (Vector3, Vector3), b: (Vector3, Vector3)) -> bool {
    a.0.x <= b.1.x && a.1.x >= b.0.x && a.0.y <= b.1.y && a.1.y >= b.0.y && a.0.z <= b.1.z && a.1.z >= b.0.z
}

pub(super) fn inverse(direction: Vector3) -> Vector3 {
    Vector3::new(1.0 / direction.x, 1.0 / direction.y, 1.0 / direction.z)
}

/// Where a ray gets into a box, if it does before `max_distance`.
pub(super) fn ray_box(
    origin: Vector3,
    inverse: Vector3,
    (min, max): (Vector3, Vector3),
    max_distance: f32,
) -> Option<f32> {
    let (a, b) = ((min - origin) * inverse, (max - origin) * inverse);
    // A ray along a side of the box gives 0 times infinity, which counts as inside it
    let between = |a: f32, b: f32| {
        if a.is_nan() || b.is_nan() {
            (f32::MIN, f32::MAX)
        } else {
            (a.min(b), a.max(b))
        }
    };
    let (x, y, z) = (between(a.x, b.x), between(a.y, b.y), between(a.z, b.z));
    let enter = x.0.max(y.0).max(z.0.max(0.0));
    let exit = x.1.min(y.1).min(z.1.min(max_distance));
    (enter <= exit).then_some(enter)
}

/// How far along a ray a triangle is, in lengths of `direction`, from either side.
pub(super) fn ray_triangle(origin: Vector3, direction: Vector3, [a, b, c]: [Vector3; 3]) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = direction.cross(e2);
    let determinant = e1.dot(p);
    if determinant.abs() < 1e-12 {
        return None;
    }
    let inverse = 1.0 / determinant;
    let s = origin - a;
    let u = s.dot(p) * inverse;
    if u < 0.0 || u > 1.0 {
        return None;
    }
    let q = s.cross(e1);
    let v = direction.dot(q) * inverse;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let distance = e2.dot(q) * inverse;
    (distance >= 0.0).then_some(distance)
}
