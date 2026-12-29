//! Built-in passes over the HDR scene.
pub(super) mod bloom;
pub(super) mod exposure;
pub(super) mod fxaa;
pub(super) mod gpu;
pub(super) mod grading;
pub(super) mod probe;
pub(super) mod screen_space;
pub(super) mod surface;

#[cfg(test)]
mod post_reference;
#[cfg(test)]
mod post_screenspace;
#[cfg(test)]
mod post_tonemap;
