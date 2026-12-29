//! The types of the commands for the page. `UPDATE_BINDINGS=1` writes them again.

use sb_contract::assert_bindings;

#[test]
fn the_page_has_the_types_of_the_commands() {
    assert_bindings("ed-fx/edits", ed_fx::edits::register);
}

#[test]
fn the_effect_list_has_the_types_of_its_commands() {
    assert_bindings("ed-fx/ui_list", ed_fx::ui_list::register);
}

#[test]
fn the_effect_tree_has_the_types_of_its_commands() {
    assert_bindings("ed-fx/ui_tree", ed_fx::ui_tree::register);
}

#[test]
fn viewport_bindings() {
    assert_bindings("ed-fx/viewport", ed_fx::viewport::register);
}
