use sb_contract::assert_bindings;
use sb_core::app_host;

#[test]
fn bindings() {
    assert_bindings("sb-core/app_host", app_host::register);
}
