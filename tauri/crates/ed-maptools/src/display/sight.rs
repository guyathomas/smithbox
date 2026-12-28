//! Sample the walkable faces of each collision. The top-level BVH prunes whole
//! mesh trees, including for sky rays used to measure headroom.
use super::auto::{Settings, Target};
use sb_collision::world::{tree::ray_box, TriangleTree};
use sb_io::{random::Random, Vector3};
use sb_viewport::BoundingBox;
use std::sync::Arc;

pub(super) struct Occluders {
    trees: Vec<Arc<TriangleTree>>,
    nodes: Vec<Node>,
}
struct Node {
    bounds: BoundingBox,
    end: usize,
    first: usize,
    count: usize,
}

fn bounds(t: &TriangleTree) -> BoundingBox {
    let (min, max) = t.bounds();
    BoundingBox::new(min, max)
}

impl Occluders {
    pub fn new(mut trees: Vec<Arc<TriangleTree>>) -> Self {
        trees.retain(|t| t.triangle_count() > 0);
        let mut scene = Self { trees, nodes: Vec::new() };
        if !scene.trees.is_empty() {
            scene.branch(0, scene.trees.len());
        }
        scene
    }

    // Depth-first order lets us skip a subtree without allocating a stack for each ray.
    fn branch(&mut self, first: usize, count: usize) {
        let nodes = &mut self.nodes;
        let trees = &mut self.trees[first..first + count];
        let b = trees.iter().map(|t| bounds(t)).reduce(BoundingBox::combine).unwrap();
        let index = nodes.len();
        nodes.push(Node { bounds: b, first, count, end: index + 1 });
        if count <= 4 {
            return;
        }
        nodes[index].count = 0;
        let e = b.size();
        let axis = |tree: &TriangleTree| {
            let v = bounds(tree).center();
            if e.x >= e.y && e.x >= e.z {
                v.x
            } else if e.y >= e.z {
                v.y
            } else {
                v.z
            }
        };
        let half = count / 2;
        trees.select_nth_unstable_by(half, |a, b| axis(a).total_cmp(&axis(b)));
        self.branch(first, half);
        self.branch(first + half, count - half);
        self.nodes[index].end = self.nodes.len();
    }

    fn cast(&self, origin: Vector3, direction: Vector3, mut length: f32, any: bool) -> Option<f32> {
        let inv = inverse(direction);
        let mut hit = None;
        let mut index = 0;
        while let Some(node) = self.nodes.get(index) {
            if ray_box(origin, inv, node.bounds.min, node.bounds.max, length).is_none() {
                index = node.end;
                continue;
            }
            for tree in &self.trees[node.first..node.first + node.count] {
                let (min, max) = tree.bounds();
                if ray_box(origin, inv, min, max, length).is_none() {
                    continue;
                }
                if let Some((d, _)) = tree.ray_cast(origin, direction, length) {
                    if any {
                        return Some(d);
                    }
                    length = d;
                    hit = Some(d);
                }
            }
            index += 1;
        }
        hit
    }

    pub fn samples(&self, target: &Target, index: usize, cfg: &Settings) -> Vec<Vector3> {
        let Some(floor) = &target.floor else { return Vec::new() };
        let mut areas = Vec::new();
        let mut area = 0.;
        for i in 0..floor.triangle_count() {
            if floor.normal(i).y.abs() < 0.7 {
                continue;
            }
            let [a, b, c] = floor.triangle(i).unwrap();
            let size = (b - a).cross(c - a).length() * 0.5;
            if size <= 0. || !size.is_finite() {
                continue;
            }
            area += size;
            areas.push((area, i));
        }
        if areas.is_empty() || !area.is_finite() {
            return Vec::new();
        }
        let limit = cfg.max_samples.max(1);
        let count = ((area / 10.).ceil() as usize).clamp(2.min(limit), limit);
        let seed = if target.name.is_empty() {
            index as i32
        } else {
            target.name.encode_utf16().fold(17i32, |hash, c| hash.wrapping_mul(31).wrapping_add(c.into()))
        };
        let mut rng = Random::new(seed);
        let mut points = Vec::with_capacity(count);
        for _ in 0..count * 4 {
            if points.len() == count {
                break;
            }
            let u = ((points.len() as f64 + rng.next_f64()) / count as f64) as f32 * area;
            let n = areas.partition_point(|&(a, _)| a < u).min(areas.len() - 1);
            let [a, b, c] = floor.triangle(areas[n].1).unwrap();
            let (mut r, mut s) = (rng.next_f64() as f32, rng.next_f64() as f32);
            if r + s > 1. {
                r = 1. - r;
                s = 1. - s;
            }
            let start = a + (b - a) * r + (c - a) * s + Vector3::UNIT_Y * 0.05;
            let mut height = cfg.eye_height;
            if let Some(headroom) = self.cast(start, Vector3::UNIT_Y, height + 0.05, false) {
                if headroom < 0.5 {
                    continue;
                }
                height = height.min(headroom * 0.8);
            }
            points.push(start + Vector3::UNIT_Y * height);
        }
        points
    }

    pub fn visible(&self, eyes: &[Vector3], target: BoundingBox, max_distance: f32) -> bool {
        let center = target.center();
        let half = target.size() * 0.5;
        let pad = Vector3::splat(0.1 + 0.02 * half.length());
        let (min, max) = (target.min - pad, target.max + pad);
        let mut points = [center; 15];
        for i in 0..8 {
            let sign = |mask| if (i & mask) == 0 { -1. } else { 1. };
            let offset = Vector3::new(half.x * sign(1), half.y * sign(2), half.z * sign(4));
            points[i + 1] = center + offset * 0.8;
        }
        for (axis, v) in
            [Vector3::UNIT_X * half.x, Vector3::UNIT_Y * half.y, Vector3::UNIT_Z * half.z].into_iter().enumerate()
        {
            points[9 + axis * 2] = center + v * 0.9;
            points[10 + axis * 2] = center - v * 0.9;
        }
        for point in points {
            for &eye in eyes {
                if eye.x >= min.x
                    && eye.x <= max.x
                    && eye.y >= min.y
                    && eye.y <= max.y
                    && eye.z >= min.z
                    && eye.z <= max.z
                {
                    return true;
                }
                let d = point - eye;
                let distance = d.length();
                if distance < 1e-3 {
                    return true;
                }
                if max_distance > 0. && distance > max_distance {
                    continue;
                }
                let direction = d / distance;
                let entry = ray_box(eye, inverse(direction), min, max, distance).unwrap_or(0.);
                let limit = entry.min(distance) - 0.01;
                if limit <= 0. || self.cast(eye, direction, limit, true).is_none() {
                    return true;
                }
            }
        }
        false
    }
}

fn inverse(d: Vector3) -> Vector3 {
    Vector3::new(1. / d.x, 1. / d.y, 1. / d.z)
}
