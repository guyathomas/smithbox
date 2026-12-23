#[test]
fn bindings_are_current() {
    sb_contract::assert_bindings("ed-param/edit_core", ed_param::edit_core::register);
}
