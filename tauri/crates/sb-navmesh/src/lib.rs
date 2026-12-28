//! The navigation data of a map: where its navmeshes are, what they look like, and every edit of the Navigation tool.
//! None of it draws anything or knows of projects; the map tools (`ed-maptools`) do that.
//!
//! - [`nav_model`] joins the files of a map (NVA, navmesh binder, NVC) and has what the other modules share: the rules of
//!   each game, face trees, gates, models, and the lines and triangles that are drawn over a map.
//! - [`nav_rules`] checks a map, and edits the vertices, faces and links of its navmeshes.
//! - [`nav_generate`] makes navmeshes of triangles, and makes those of a map again from their own faces.
//! - [`nav_stitch`] joins navmeshes along their edges.
//! - [`nav_nvm`] does all of this for the other files of Demon's Souls and Dark Souls.
//! - [`nav_ngp`] does it for the files of Dark Souls II.

pub mod nav_generate;
pub mod nav_model;
pub mod nav_ngp;
pub mod nav_nvm;
pub mod nav_rules;
pub mod nav_stitch;
