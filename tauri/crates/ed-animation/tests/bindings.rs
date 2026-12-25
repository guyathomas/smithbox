//! The types of the commands for the page. `UPDATE_BINDINGS=1` writes them again.

use sb_contract::assert_bindings;

#[test]
fn the_page_has_the_types_of_the_commands() {
    assert_bindings("ed-animation/bank", ed_animation::bank::register);
    assert_bindings("ed-animation/checks", ed_animation::checks::register);
    assert_bindings("ed-animation/retarget", ed_animation::retarget::register);
    assert_bindings("ed-animation/page", ed_animation::page::register);
    assert_bindings("ed-animation/keying", ed_animation::keying::register);
    assert_bindings("ed-animation/tools", ed_animation::tools::register);
    assert_bindings("ed-animation/fbx", ed_animation::fbx::register);
}
