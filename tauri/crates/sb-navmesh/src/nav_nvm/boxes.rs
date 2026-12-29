//! Rebuild the NVM quadtree. Midpoints and the far sides must use the rounded single-precision extents of
//! their parent, not the mathematical midpoints or parent maxima.

use sb_io::{Matrix4x4, Result, Vector2, Vector3};
use sb_nav::nvm::SearchBox;
use sb_nav::Nvm;

use crate::nav_model::{max, min};
use crate::nav_rules::{bounds, corner};

pub const DEPTH: usize = 3;

pub fn root_box(vertices: &[Vector3], padding: f32) -> (Vector3, Vector3) {
    if vertices.is_empty() {
        return (Vector3::ZERO, Vector3::ZERO);
    }
    let (lo, hi) = bounds(vertices.iter().copied());
    (lo - Vector3::splat(padding), hi + Vector3::splat(padding))
}

pub fn root_padding(nvm: &Nvm) -> f32 {
    if nvm.vertices.is_empty() || bounds(nvm.vertices.iter().copied()).0.x - nvm.root_box.min_value_corner.x > 0.25 {
        0.5
    } else {
        0.
    }
}

pub fn placed(lo: Vector3, hi: Vector3, world: &Matrix4x4) -> (Vector3, Vector3) {
    bounds((0..8).map(|i| corner(lo, hi, i).transform(world)))
}

pub fn room_box(nvm: &Nvm, world: &Matrix4x4, below: f32, above: f32) -> (Vector3, Vector3) {
    let root = &nvm.root_box;
    let (lo, hi) = placed(root.min_value_corner, root.max_value_corner, world);
    (lo - Vector3::new(0., below, 0.), hi + Vector3::new(0., above, 0.))
}

pub fn rebuild_boxes(nvm: &mut Nvm, padding: f32) -> Result<()> {
    let (lo, hi) = root_box(&nvm.vertices, padding);
    nvm.root_box = rebuild(nvm, lo, hi)?;
    Ok(())
}

fn xz(v: Vector3) -> Vector2 {
    Vector2::new(v.x, v.z)
}

pub fn rebuild(nvm: &Nvm, lo: Vector3, hi: Vector3) -> Result<SearchBox> {
    let triangles =
        (0..nvm.triangles.len()).map(|i| Ok(super::corners(nvm, i)?.map(xz))).collect::<Result<Vec<_>>>()?;
    let all: Vec<i32> = (0..nvm.triangles.len() as i32).collect();
    Ok(build(&triangles, lo, hi, 0, &all))
}

fn build(triangles: &[[Vector2; 3]], lo: Vector3, hi: Vector3, depth: usize, candidates: &[i32]) -> SearchBox {
    let here: Vec<_> = candidates.iter().copied().filter(|&i| touches(triangles[i as usize], xz(lo), xz(hi))).collect();
    let mut node = SearchBox { min_value_corner: lo, max_value_corner: hi, ..Default::default() };
    if depth == DEPTH {
        node.triangle_indices = here;
        return node;
    }
    let size = hi - lo;
    let mid = lo + size / 2.;
    let far = lo + size;
    let child = |x0, z0, x1, z1| {
        Some(Box::new(build(triangles, Vector3::new(x0, lo.y, z0), Vector3::new(x1, hi.y, z1), depth + 1, &here)))
    };
    node.child_box1 = child(lo.x, lo.z, mid.x, mid.z);
    node.child_box2 = child(mid.x, lo.z, far.x, mid.z);
    node.child_box3 = child(mid.x, mid.z, far.x, far.z);
    node.child_box4 = child(lo.x, mid.z, mid.x, far.z);
    node
}

/// Separating axes of the rectangle and triangle, including contact along an edge.
pub fn touches(tri: [Vector2; 3], lo: Vector2, hi: Vector2) -> bool {
    let [a, b, c] = tri;
    if max(a.x, max(b.x, c.x)) < lo.x
        || min(a.x, min(b.x, c.x)) > hi.x
        || max(a.y, max(b.y, c.y)) < lo.y
        || min(a.y, min(b.y, c.y)) > hi.y
    {
        return false;
    }
    let rect = [lo, Vector2::new(hi.x, lo.y), hi, Vector2::new(lo.x, hi.y)];
    for i in 0..3 {
        let p = tri[i];
        let q = tri[(i + 1) % 3];
        let normal = Vector2::new(q.y - p.y, p.x - q.x);
        if normal == Vector2::ZERO {
            continue;
        }
        let [a, b, c] = tri.map(|p| normal.dot(p));
        let (tri_lo, tri_hi) = (min(a, min(b, c)), max(a, max(b, c)));
        let (mut rect_lo, mut rect_hi) = (f32::MAX, f32::MIN);
        for p in rect {
            let d = normal.dot(p);
            rect_lo = min(rect_lo, d);
            rect_hi = max(rect_hi, d);
        }
        if rect_hi < tri_lo || rect_lo > tri_hi {
            return false;
        }
    }
    true
}

pub fn leaves(root: &SearchBox) -> Vec<&SearchBox> {
    let mut list = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        let count = stack.len();
        stack.extend(node.children());
        stack[count..].reverse();
        if stack.len() == count {
            list.push(node)
        }
    }
    list
}
