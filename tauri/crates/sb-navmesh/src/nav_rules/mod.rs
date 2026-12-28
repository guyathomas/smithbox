//! Editing and checking Havok navmeshes. Operations on a document return a new document to keep undo lossless.

pub mod clearance;
pub mod cost_graph;
pub mod vertex;

/// A box about all the vertices, in their own space.
pub(crate) fn bounds(points: impl IntoIterator<Item = sb_io::Vector3>) -> (sb_io::Vector3, sb_io::Vector3) {
    use sb_io::Vector3;
    points.into_iter().fold((Vector3::splat(f32::MAX), Vector3::splat(f32::MIN)), |(lo, hi), v| (lo.min(v), hi.max(v)))
}

pub(crate) fn corner(lo: sb_io::Vector3, hi: sb_io::Vector3, i: u8) -> sb_io::Vector3 {
    sb_io::Vector3::new(
        if i & 1 == 0 { lo.x } else { hi.x },
        if i & 2 == 0 { lo.y } else { hi.y },
        if i & 4 == 0 { lo.z } else { hi.z },
    )
}
mod blocker;
pub use blocker::NavBlocker;
pub mod user_edges;
mod validate;
pub mod volume;
pub use validate::{describe, mark_inherited, validate, validate_missing};
