//! The collision of the open maps in one place, to walk on it and to find what is below something. Package
//! `maptools-collision-world` (tauri/docs/packages/maptools-collision-world.md).
//!
//! - [`TriangleTree`] finds the triangles of one collision near a ray or in a box, and [`CollisionSet`] those of many.
//! - [`Capsule`] and [`Controller`] are a player that walks on a set.
//! - [`reader`] takes the triangles out of the collision files of maps and assets.
//! - [`CollisionWorld`] keeps the set of the open maps. [`build`] makes it in a task.

mod capsule;
mod controller;
pub mod reader;
mod set;
mod tree;
mod world;

pub use capsule::{Capsule, Contact, Contacts};
pub use controller::{find_standing_spot, Controller, Ground, Input, MoveSettings, StandingSpot, STEP_TIME};
pub use reader::NO_MATERIAL;
pub use set::{CollisionMesh, CollisionSet, Hit, MeshKind};
pub use tree::{TreeHit, TriangleTree};
pub use world::{build, is_out_of_date, BuildStatus, CollisionWorld};
