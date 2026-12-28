//! Map port from a saved source project into a target project of another game.
pub mod collision;
pub mod config;
pub mod ernr;
pub mod game;
pub mod geometry;
pub mod layout;
pub mod manifest;
pub mod map_binders;
pub mod msb;
pub mod objects;
pub mod outputs;
pub mod pair;
pub mod params;
pub mod physics;
pub mod pieces;
mod report;
mod run;
pub mod stage;
pub mod textures;

pub fn register(r: &mut sb_contract::Registry) {
    r.query("map/port/projects", pair::projects);
    r.query("map/port/params-ready", |p, (): ()| Ok(params::doc(p).is_ok()));
    r.query("map/port/log", report::log);
    r.task("map/port/maps", pair::maps);
    r.task("map/port/run", run::port);
}
