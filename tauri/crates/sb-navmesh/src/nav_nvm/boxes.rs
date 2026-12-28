//! The boxes that the game looks triangles up with: four levels, each box in four parts seen from above, and the triangles
//! that touch a box in the last level.

use sb_io::{Vector2, Vector3};
use sb_nav::nvm::SearchBox;
use sb_nav::Nvm;

use super::geometry::{corners, root_box};
use crate::nav_model::{max, min};

/// The levels below the first box.
const DEPTH: usize = 3;

/// Makes an NVM's boxes again, with some space around the vertices.
pub fn rebuild(nvm: &mut Nvm, padding: f32) {
    let (low, high) = root_box(&nvm.vertices, padding);
    let triangles: Vec<_> = (0..nvm.triangles.len()).collect();
    nvm.root_box = build(nvm, low, high, 0, &triangles);
}

fn build(nvm: &Nvm, low: Vector3, high: Vector3, depth: usize, candidates: &[usize]) -> SearchBox {
    let here: Vec<_> = candidates.iter().copied().filter(|&t| touches(nvm, t, low, high)).collect();
    let mut result = SearchBox { min_value_corner: low, max_value_corner: high, ..SearchBox::default() };
    if depth == DEPTH {
        result.triangle_indices = here.into_iter().map(|t| t as i32).collect();
        return result;
    }
    // In this order, as the games' files round: the far side isn't always the box's own
    let (size_x, size_z) = (high.x - low.x, high.z - low.z);
    let (middle_x, middle_z) = (low.x + size_x / 2.0, low.z + size_z / 2.0);
    let (far_x, far_z) = (low.x + size_x, low.z + size_z);
    let child = |x: [f32; 2], z: [f32; 2]| {
        let (low, high) = (Vector3::new(x[0], low.y, z[0]), Vector3::new(x[1], high.y, z[1]));
        Some(Box::new(build(nvm, low, high, depth + 1, &here)))
    };
    result.child_box1 = child([low.x, middle_x], [low.z, middle_z]);
    result.child_box2 = child([middle_x, far_x], [low.z, middle_z]);
    result.child_box3 = child([middle_x, far_x], [middle_z, far_z]);
    result.child_box4 = child([low.x, middle_x], [middle_z, far_z]);
    result
}

/// Whether a triangle touches a box, seen from above. One with a vertex that isn't there doesn't.
pub fn touches(nvm: &Nvm, triangle: usize, low: Vector3, high: Vector3) -> bool {
    let flat = |v: Vector3| Vector2::new(v.x, v.z);
    let corners = nvm.triangles.get(triangle).and_then(|t| corners(t, &nvm.vertices));
    corners.is_some_and(|corners| touches_rectangle(corners.map(flat), flat(low), flat(high)))
}

/// Whether a triangle and a rectangle touch, borders included: none of their sides separates them.
fn touches_rectangle(triangle: [Vector2; 3], low: Vector2, high: Vector2) -> bool {
    let range = |values: [f32; 3]| {
        let [a, b, c] = values;
        (min(a, min(b, c)), max(a, max(b, c)))
    };
    let (left, right) = range(triangle.map(|v| v.x));
    let (near, far) = range(triangle.map(|v| v.y));
    if right < low.x || left > high.x || far < low.y || near > high.y {
        return false;
    }
    let rectangle = [low, Vector2::new(high.x, low.y), high, Vector2::new(low.x, high.y)];
    for i in 0..3 {
        let (p, q) = (triangle[i], triangle[(i + 1) % 3]);
        let normal = Vector2::new(q.y - p.y, p.x - q.x);
        if normal == Vector2::ZERO {
            continue;
        }
        let (first, last) = range(triangle.map(|corner| normal.dot(corner)));
        let along = rectangle.map(|corner| normal.dot(corner));
        let (low, high) = along.iter().fold((f32::MAX, f32::MIN), |(low, high), &at| (min(low, at), max(high, at)));
        if high < first || low > last {
            return false;
        }
    }
    true
}

/// The boxes without parts, in order.
pub fn leaves(root: &SearchBox) -> Vec<&SearchBox> {
    let mut found = Vec::new();
    let mut open = vec![root];
    while let Some(next) = open.pop() {
        let children = [&next.child_box4, &next.child_box3, &next.child_box2, &next.child_box1];
        let before = open.len();
        open.extend(children.into_iter().flatten().map(Box::as_ref));
        if open.len() == before {
            found.push(next);
        }
    }
    found
}
