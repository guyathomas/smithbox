//! The navigation data of a map: where its navmeshes are, what they look like, and every edit of the Navigation tool.
//! None of it draws anything or knows of projects; the map tools (`ed-maptools`) do that.
//!
//! - [`nav_model`] joins the files of a map (NVA, navmesh binder, NVC) and has what the other modules share: the rules of
//!   each game, face trees, gates, models, and the lines and triangles that are drawn over a map.

pub mod nav_model;
