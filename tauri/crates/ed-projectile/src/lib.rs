//! The Projectile Editor.

use sb_contract::Registry;

pub mod projectile_sim;

pub fn register(r: &mut Registry) {
    r.module("ed-projectile/projectile_sim", projectile_sim::register);
}
