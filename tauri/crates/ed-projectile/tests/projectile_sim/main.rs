//! The simulation, the rows it is made from and what the editor shows of it, compared with the C# (`VisualProjectileSim.cs`
//! in tauri/parity-app).

mod editor;
mod flights;
mod rows;
mod words;

use ed_projectile::projectile_sim;
use sb_contract::bindings::assert_bindings;

#[test]
fn the_bindings_are_current() {
    assert_bindings("ed-projectile/projectile_sim", projectile_sim::register);
    assert_bindings("ed-projectile/ui", ed_projectile::ui::register);
    assert_bindings("ed-projectile/viewport", ed_projectile::viewport::register);
}
