//! FBX files, binary and ASCII, and the skeletons, animations and skinned meshes in them.
//!
//! [`FbxDocument`] is a file as its tree of nodes. [`FbxScene`] is what the nodes of an FBX 7 file mean: models, takes
//! and their curves. [`FbxImportedTake`] is a take sampled into game space, and [`export`] writes a skeleton with
//! clips and meshes. [`interchange`] has the skeleton, clip and mesh types, which belong to no file format.

mod ascii;
mod binary;
mod document;
mod dotnet;
pub mod euler;
mod export;
mod import;
pub mod interchange;
mod node;
mod scene;
mod zlib;

pub use document::FbxDocument;
pub use export::{export, FbxExportResult, FbxExportSettings, FbxTimestamp};
pub use import::{
    is_leaf_bone, normalise_name, root_motion_candidates, FbxImportSettings, FbxImportedJoint, FbxImportedRootMotion,
    FbxImportedTake,
};
pub use node::{FbxNode, FbxProperty, FbxValue};

pub use scene::{
    FbxAnimationStack, FbxAxes, FbxAxis, FbxCurve, FbxKey, FbxModel, FbxProperties, FbxPropertyValue, FbxScene,
};

use sb_io::{Matrix4x4, Vector4};

/// FBX's units of time per second.
pub const TICKS_PER_SECOND: i64 = 46_186_158_000;

/// The node above the skeleton that carries an exported clip's root motion.
pub const ROOT_MOTION_NODE: &str = "RootMotion";

/// The node whose animated user properties hold an exported clip's float tracks.
pub const FLOATS_NODE: &str = "Smithbox_Floats";

/// The length of a frame in FBX's units of time.
fn frame_ticks(frame_rate: f64) -> i64 {
    (TICKS_PER_SECOND as f64 / frame_rate).round_ties_even() as i64
}

/// The inverse of a matrix. Where there is none, it is .NET's NaN, which has the other sign than Rust's.
fn inverse(matrix: &Matrix4x4) -> Matrix4x4 {
    matrix.invert().unwrap_or(Matrix4x4::from_rows([Vector4::splat(f32::from_bits(0xFFC0_0000)); 4]))
}
