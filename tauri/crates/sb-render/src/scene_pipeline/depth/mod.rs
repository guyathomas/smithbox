//! Depth-only views of the same geometry used by the main pass.
mod icons;
pub use icons::{IconOcclusion, MAX_ICON_POINTS};
#[cfg(test)]
mod parity_tests;
mod projection;
mod reduce;
mod shadows;
mod snap;
pub(super) use shadows::passes;
pub use snap::{face_distance, SnapDepthRequest, MAX_SNAP_GROUPS};
