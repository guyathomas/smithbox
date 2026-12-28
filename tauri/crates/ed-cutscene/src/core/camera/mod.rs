//! Cameras whose motion is made from keys.
//!
//! The project keeps the keys in a file of its own. A save makes the clips of the cameras in the cuts' Havok files from them,
//! always from the clips of the game's own file, so that one save doesn't add to what an earlier one did.

mod bake;
mod clip;
mod keys;
mod rotation;
mod store;
mod view;

pub(super) use bake::shape;
pub use bake::{bake, Baked};
pub use clip::{default_key_step, import, ImportedKeys, Placing};
pub use ed_preview::clips::{CameraClip, Sample as ClipSample};
pub use keys::{CameraKey, CameraKeys, CameraMode, CameraPose, Interpolation, KeyValues};
pub use rotation::{Axes, Axis};
pub use store::{keys_path, parse, to_json};
pub use view::{file_fov, vertical_fov, BaseCamera};
