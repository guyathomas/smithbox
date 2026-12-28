//! Add a climbable ladder with two floor landings, or a one-way drop from an open ledge.
//! Work meshes are private to the operation. Failed cuts and rejected strips leave the original file intact.

mod cut;
mod drop;
mod ladder;
mod work;

use sb_io::Vector3;
use sb_nav::Ngp;
use std::collections::BTreeMap;

use self::work::Work;
use super::{rebuild, MAX_ELEMENTS};
use crate::nav_model::{EditError, EditResult};

pub use self::drop::{nearest_open_edge, with_drop, DropParameters};
pub use self::ladder::with_ladder;

pub const LADDER_WIDTH: f32 = 0.70;
pub const LANDING_DEPTH: f32 = 0.70;
pub const LADDER_ROW_HEIGHT: f32 = 2.5;
pub const BACK_DEPTH: f32 = 0.05;
pub const LANDING_SNAP: f32 = 1.0;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Strip {
    pub mesh: usize,
    pub changed: Vec<usize>,
    pub bottom_joined: bool,
    pub top_joined: bool,
    pub bottom_mesh: Option<usize>,
    pub top_mesh: Option<usize>,
    pub bottom: f32,
    pub top: f32,
    pub strip_faces: usize,
    pub landing_faces: usize,
    pub min_slope: f32,
    pub notes: Vec<String>,
    pub facing: i32,
    pub bottom_points: usize,
}

fn finish(ngp: &Ngp, work: BTreeMap<usize, Work>, mut strip: Strip) -> EditResult<(Ngp, Strip)> {
    let mut copy = ngp.clone();
    for (i, w) in work {
        copy.meshes[i] = w.pack().ok_or(EditError::Refused("Limit"))?;
        strip.changed.push(i);
    }
    Ok((rebuild::apply(copy, &strip.changed, false)?, strip))
}

fn min_slope(w: &Work, faces: &[usize]) -> f32 {
    let mut minimum = 90f32;
    for &f in faces {
        let [a, b, c] = w.points(f);
        let n = (b - a).cross(c - a);
        let length = n.length();
        if length > 1e-6 {
            let slope = (n.y.abs() / length).clamp(0., 1.).acos() * 180. / std::f32::consts::PI;
            minimum = minimum.min(slope);
        }
    }
    minimum
}

fn facing(w: &Work, faces: &[usize], dir: Vector3) -> i32 {
    let along = faces
        .iter()
        .filter(|&&f| {
            let [a, b, c] = w.points(f);
            (b - a).cross(c - a).dot(dir) > 0.
        })
        .count();
    if along == faces.len() {
        1
    } else if along == 0 {
        -1
    } else {
        0
    }
}

/// Triangulate between one top edge and a lower boundary chain by taking the shorter candidate diagonal.
fn add_strip(w: &mut Work, top: [usize; 2], down: &[usize], flags: u32) -> Vec<usize> {
    let mut added = Vec::with_capacity(down.len());
    let (mut i, mut j, k) = (0usize, 0, down.len() - 1);
    while i < 1 || j < k {
        let advance = j == k
            || (i < 1
                && w.vertices[top[1]].distance(w.vertices[down[j]])
                    < w.vertices[top[i]].distance(w.vertices[down[j + 1]]));
        if advance {
            added.push(w.add_face([top[0], top[1], down[j]], flags));
            i = 1;
        } else {
            added.push(w.add_face([top[i], down[j + 1], down[j]], flags));
            j += 1;
        }
    }
    added
}
