//! The MCP tools for game data. Calls share the live editor banks and undo histories.
use super::captures;
mod faces;
pub(super) mod gparams;
mod materials;
pub(super) mod params;
mod projectiles;
mod sounds;
mod text;
pub(super) mod textures;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    captures::register(r);
    faces::register(r);
    gparams::register(r);
    materials::register(r);
    params::register(r);
    projectiles::register(r);
    sounds::register(r);
    text::register(r);
    textures::register(r);
}
