//! What a map has beside its objects: grass, the walls and ledges of Sekiro, and boxes of fog. Package `map-scene-dressing`
//! (`docs/packages/map-scene-dressing.md`). This is only worked out here. [`scene`](crate::scene) shows it.
//!
//! - [`grass`]: what grows on a part, and where.
//! - [`walls`]: which triangles of a collision are walls that can be jumped off.
//! - [`edges`]: the ledges of a collision, and where the grappling hook goes.
//! - [`fog`]: what the fog in a box is like, from the GPARAMs.
//! - [`gparams`]: which GPARAMs a map has, and their values at a time of day.
//! - [`regions`]: shows and hides the regions of a type.

pub mod edges;
pub mod fog;
pub mod gparams;
pub mod grass;
pub mod regions;
#[cfg(test)]
mod tests;
pub mod walls;

pub use regions::register;
