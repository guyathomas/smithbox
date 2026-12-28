//! A triangle BVH using the reference editor's twelve-bin surface-area split. Children are consecutive,
//! and each leaf owns a contiguous span of triangles. Materials move with their triangles.

use super::{finite, Triangles, NO_MATERIAL};
use sb_io::Vector3;

pub const LEAF_SIZE: usize = 6;
const BINS: usize = 12;

#[derive(Clone, Copy, Debug)]
struct Bounds {
    min: Vector3,
    max: Vector3,
}

impl Bounds {
    const EMPTY: Self = Self { min: Vector3::splat(f32::MAX), max: Vector3::splat(f32::MIN) };

    fn triangle([a, b, c]: [Vector3; 3]) -> Self {
        Self { min: a.min(b.min(c)), max: a.max(b.max(c)) }
    }

    fn include(&mut self, b: Self) {
        self.min = self.min.min(b.min);
        self.max = self.max.max(b.max);
    }

    fn area(&self) -> f32 {
        let d = (self.max - self.min).max(Vector3::ZERO);
        d.x * d.y + d.y * d.z + d.z * d.x
    }
}

#[derive(Clone, Copy, Debug)]
struct Node {
    bounds: Bounds,
    /// The first triangle in a leaf, or the left child when count is zero.
    start: u32,
    count: u32,
}

impl Node {
    const EMPTY: Self = Self { bounds: Bounds::EMPTY, start: 0, count: 0 };
}

struct BuildTriangle {
    index: usize,
    bounds: Bounds,
    centre: Vector3,
}

#[derive(Debug, Default)]
pub struct TriangleTree {
    triangles: Vec<[Vector3; 3]>,
    materials: Option<Vec<u32>>,
    nodes: Vec<Node>,
}

impl TriangleTree {
    pub fn new(input: &Triangles) -> Self {
        let triangles = input.vertices.as_chunks::<3>().0;
        let mut items = Vec::with_capacity(triangles.len());
        for (index, &[a, b, c]) in triangles.iter().enumerate() {
            if !finite(a) || !finite(b) || !finite(c) {
                continue;
            }
            let normal = (b - a).cross(c - a);
            let centre = (a + b + c) / 3.;
            if !finite(centre) || !finite(normal) || normal.length_squared() < 1e-12 {
                continue;
            }
            items.push(BuildTriangle { index, bounds: Bounds::triangle([a, b, c]), centre });
        }
        if items.is_empty() {
            return Self::default();
        }
        let mut order: Vec<_> = (0..items.len()).collect();
        let mut nodes = vec![Node::EMPTY];
        let mut work = vec![(0, 0, items.len())];
        while let Some((node, start, end)) = work.pop() {
            let mut bounds = Bounds::EMPTY;
            let mut centres = Bounds::EMPTY;
            for &i in &order[start..end] {
                let t = &items[i];
                bounds.include(t.bounds);
                centres.include(Bounds { min: t.centre, max: t.centre });
            }
            let n = end - start;
            let middle = if n > LEAF_SIZE { start + split(&mut order[start..end], &items, centres) } else { start };
            if middle <= start || middle >= end {
                nodes[node] = Node { bounds, start: start as u32, count: n as u32 };
            } else {
                let left = nodes.len();
                nodes[node] = Node { bounds, start: left as u32, count: 0 };
                nodes.extend([Node::EMPTY; 2]);
                work.push((left + 1, middle, end));
                work.push((left, start, middle));
            }
        }
        let mut result = Self {
            triangles: Vec::with_capacity(items.len()),
            materials: (input.materials.len().saturating_mul(3) == input.vertices.len())
                .then(|| Vec::with_capacity(items.len())),
            nodes,
        };
        for i in order {
            let t = items[i].index;
            result.triangles.push(triangles[t]);
            if let Some(materials) = &mut result.materials {
                materials.push(input.materials[t]);
            }
        }
        result
    }

    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    pub fn memory_bytes(&self) -> usize {
        self.triangle_count() * 36 + self.node_count() * 32 + self.materials.as_ref().map_or(0, |m| m.len() * 4)
    }
    pub fn bounds(&self) -> (Vector3, Vector3) {
        self.nodes.first().map_or((Vector3::ZERO, Vector3::ZERO), |n| (n.bounds.min, n.bounds.max))
    }
    pub fn corners(&self) -> &[Vector3] {
        self.triangles.as_flattened()
    }
    pub fn triangle(&self, i: usize) -> Option<[Vector3; 3]> {
        self.triangles.get(i).copied()
    }
    pub fn material(&self, i: usize) -> u32 {
        self.materials.as_ref().and_then(|m| m.get(i)).copied().unwrap_or(NO_MATERIAL)
    }

    pub fn normal(&self, i: usize) -> Vector3 {
        let Some([a, b, c]) = self.triangle(i) else { return Vector3::UNIT_Y };
        let n = (b - a).cross(c - a);
        let length = n.length();
        if length > 0. {
            n / length
        } else {
            Vector3::UNIT_Y
        }
    }

    pub fn depth(&self) -> usize {
        if self.nodes.is_empty() {
            return 0;
        }
        let mut work = vec![(0, 1)];
        let mut depth = 0;
        while let Some((i, d)) = work.pop() {
            depth = depth.max(d);
            let node = self.nodes[i];
            if node.count == 0 {
                let left = node.start as usize;
                work.extend([(left, d + 1), (left + 1, d + 1)]);
            }
        }
        depth
    }

    /// The closest hit strictly before the distance limit. Distances use the supplied direction's length.
    pub fn ray_cast(&self, origin: Vector3, direction: Vector3, max_distance: f32) -> Option<(f32, usize)> {
        if self.nodes.is_empty() || !finite(origin) || !finite(direction) || max_distance.is_nan() {
            return None;
        }
        let inverse = Vector3::ONE / direction;
        let hit_box = |i: usize, d| {
            let b = self.nodes[i].bounds;
            ray_box(origin, inverse, b.min, b.max, d)
        };
        let mut distance = max_distance;
        let mut best = None;
        let mut stack = Stack::root();
        while let Some(i) = stack.pop() {
            if hit_box(i, distance).is_none() {
                continue;
            }
            let node = self.nodes[i];
            let first = node.start as usize;
            if node.count > 0 {
                for (t, &corners) in self.triangles.iter().enumerate().skip(first).take(node.count as usize) {
                    if let Some(hit) = ray_triangle(origin, direction, corners).filter(|&hit| hit < distance) {
                        distance = hit;
                        best = Some((hit, t))
                    }
                }
                continue;
            }
            let (left, right) = (first, first + 1);
            match (hit_box(left, distance), hit_box(right, distance)) {
                (Some(a), Some(b)) if a <= b => {
                    stack.push(right);
                    stack.push(left)
                }
                (Some(_), Some(_)) => {
                    stack.push(left);
                    stack.push(right)
                }
                (Some(_), None) => stack.push(left),
                (None, Some(_)) => stack.push(right),
                (None, None) => {}
            }
        }
        best
    }

    /// Visit triangles whose axis-aligned bounds overlap the box, in the same order as the brush and capsule.
    pub fn overlap(&self, min: Vector3, max: Vector3, mut visit: impl FnMut(usize, [Vector3; 3])) {
        if self.nodes.is_empty() {
            return;
        }
        let intersects = |b: Bounds| box_box(min, max, b.min, b.max);
        let mut stack = Stack::root();
        while let Some(i) = stack.pop() {
            let n = self.nodes[i];
            if !intersects(n.bounds) {
                continue;
            }
            let first = n.start as usize;
            if n.count == 0 {
                stack.push(first);
                stack.push(first + 1);
            } else {
                for (t, &corners) in self.triangles.iter().enumerate().skip(first).take(n.count as usize) {
                    if intersects(Bounds::triangle(corners)) {
                        visit(t, corners)
                    }
                }
            }
        }
    }
}

/// Query without allocating in the usual case. The spill buffer keeps very deep, unbalanced trees searchable.
struct Stack {
    local: [usize; 64],
    used: usize,
    extra: Vec<usize>,
}
impl Stack {
    fn root() -> Self {
        Self { local: [0; 64], used: 1, extra: Vec::new() }
    }
    fn push(&mut self, index: usize) {
        if self.used == self.local.len() {
            self.extra.push(index)
        } else {
            self.local[self.used] = index;
            self.used += 1
        }
    }
    fn pop(&mut self) -> Option<usize> {
        if let Some(i) = self.extra.pop() {
            return Some(i);
        }
        self.used = self.used.checked_sub(1)?;
        Some(self.local[self.used])
    }
}

fn split(order: &mut [usize], items: &[BuildTriangle], centres: Bounds) -> usize {
    let extent = centres.max - centres.min;
    let axis = if extent.x >= extent.y && extent.x >= extent.z {
        0
    } else if extent.y >= extent.z {
        1
    } else {
        2
    };
    let component = |v: Vector3| [v.x, v.y, v.z][axis];
    let (start, size) = (component(centres.min), component(extent));
    if size < 1e-6 || !size.is_finite() {
        return order.len() / 2;
    }
    let bin = |i: usize| {
        let b = (component(items[i].centre) - start) / size * BINS as f32;
        (b as usize).min(BINS - 1)
    };
    let mut boxes = [Bounds::EMPTY; BINS];
    let mut count = [0; BINS];
    for &i in order.iter() {
        let b = bin(i);
        boxes[b].include(items[i].bounds);
        count[b] += 1;
    }
    let mut right_cost = [0.; BINS];
    let mut right_count = [0; BINS];
    let mut right = Bounds::EMPTY;
    let mut n = 0;
    for b in (1..BINS).rev() {
        n += count[b];
        if count[b] > 0 {
            right.include(boxes[b])
        }
        right_count[b] = n;
        if n > 0 {
            right_cost[b] = right.area() * n as f32
        }
    }
    let mut best = None;
    let mut lowest = f32::MAX;
    let mut left = Bounds::EMPTY;
    n = 0;
    for b in 0..BINS - 1 {
        n += count[b];
        if count[b] > 0 {
            left.include(boxes[b])
        }
        if n == 0 || right_count[b + 1] == 0 {
            continue;
        }
        let cost = left.area() * n as f32 + right_cost[b + 1];
        if cost < lowest {
            lowest = cost;
            best = Some(b)
        }
    }
    let Some(best) = best else { return order.len() / 2 };
    let (mut i, mut end) = (0, order.len());
    while i < end {
        if bin(order[i]) <= best {
            i += 1
        } else {
            end -= 1;
            order.swap(i, end)
        }
    }
    i
}

pub fn box_box(a: Vector3, b: Vector3, c: Vector3, d: Vector3) -> bool {
    a.x <= d.x && b.x >= c.x && a.y <= d.y && b.y >= c.y && a.z <= d.z && b.z >= c.z
}

/// Slab test. A parallel ray on the face of the box gives 0 * infinity, meaning that axis cannot exclude it.
pub fn ray_box(origin: Vector3, inverse: Vector3, min: Vector3, max: Vector3, distance: f32) -> Option<f32> {
    let (a, b) = ((min - origin) * inverse, (max - origin) * inverse);
    let (lo, hi) = (a.min(b), a.max(b));
    let enter = lo.x.max(lo.y).max(lo.z).max(0.);
    let exit = hi.x.min(hi.y).min(hi.z).min(distance);
    (enter <= exit).then_some(enter)
}

pub fn ray_triangle(origin: Vector3, direction: Vector3, [a, b, c]: [Vector3; 3]) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = direction.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1. / det;
    let s = origin - a;
    let u = s.dot(p) * inv;
    if !(0. ..=1.).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = direction.dot(q) * inv;
    if v < 0. || u + v > 1. {
        return None;
    }
    let d = e2.dot(q) * inv;
    (d >= 0. && d.is_finite()).then_some(d)
}
