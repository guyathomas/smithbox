//! The rules of navmeshes: what a map's files must hold, and what follows when a navmesh is edited.
//!
//! - [`validator`] checks a map, [`cost_graph`] the graph of clusters that some games' files have.
//! - [`user_edges`] adds and removes the links between faces that characters jump or drop along.
//! - [`face_add`] and [`face_remove`] change the faces themselves.
//! - [`vertex_edit`] moves vertices, with all that depends on where they are: bounds, face trees, cost graph and
//!   [`clearance`].
//! - [`blocker`] cuts a box out of polygons, and [`volume_envelope`] draws the outline of a flying volume.

pub mod blocker;
pub mod clearance;
pub mod cost_graph;
mod document;
pub mod face_add;
pub mod face_remove;
pub mod moving;
pub mod user_edges;
pub mod validator;
pub mod vertex_edit;
pub mod volume_envelope;
