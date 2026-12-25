//! The types of the commands for the page. `UPDATE_BINDINGS=1` writes them again.

use sb_contract::assert_bindings;

#[test]
fn the_page_has_the_types_of_the_commands() {
    assert_bindings("ed-texture/bank", ed_texture::bank::register);
    assert_bindings("ed-texture/edit", ed_texture::edit::register);
    assert_bindings("ed-texture/icons", ed_texture::icons::register);
    assert_bindings("ed-texture/layouts", ed_texture::layouts::register);
    assert_bindings("ed-texture/lists", ed_texture::lists::register);
    assert_bindings("ed-texture/movies", ed_texture::movies::register);
    assert_bindings("ed-texture/pictures", ed_texture::pictures::register);
    assert_bindings("ed-texture/transfer", ed_texture::transfer::register);
}
