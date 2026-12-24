//! The types of the commands for the page. `UPDATE_BINDINGS=1` writes them again.

use sb_contract::assert_bindings;

#[test]
fn the_page_has_the_types_of_the_commands() {
    assert_bindings("ed-fx/edits", ed_fx::edits::register);
}
