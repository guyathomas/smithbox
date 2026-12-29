//! The Projectile Editor.

use sb_contract::Registry;

pub mod projectile_sim;
pub mod ui;
pub mod viewport;

pub fn register(r: &mut Registry) {
    r.module("ed-projectile/projectile_sim", projectile_sim::register);
    r.module("ed-projectile/ui", ui::register);
    r.module("ed-projectile/viewport", viewport::register);
}
