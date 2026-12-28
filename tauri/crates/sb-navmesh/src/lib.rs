//! The navigation data of a map: where its navmeshes are, what they look like, and every edit of the Navigation tool.
//! None of it draws anything or knows of projects; the map tools (`ed-maptools`) do that.
//!
//! - [`nav_model`] joins the files of a map (NVA, navmesh binder, NVC) and has what the other modules share: the rules of
//!   each game, face trees, gates, models, and the lines and triangles that are drawn over a map.
//! - [`nav_rules`] and [`nav_stitch`] edit links and clearances, check files, and plan connectors between tiles.
//! - [`nav_nvm`] joins DeS and DS1 meshes to their room and gate graphs. [`nav_faces`] edits individual faces.
//! - [`nav_ngp`] rebuilds the DS2 mesh graph and creates ladder and drop strips.
//! - [`nav_generate`] builds walkable surfaces from collision and writes them to game-specific templates.

pub mod nav_faces;
pub mod nav_generate;
pub mod nav_model;
pub mod nav_ngp;
pub mod nav_nvm;
pub mod nav_rules;
pub mod nav_stitch;
