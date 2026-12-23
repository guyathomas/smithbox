use sb_contract::bindings::{assert_bindings, assert_contract_bindings};
use sb_contract::{list, services, task};

#[test]
fn contract_types() {
    assert_contract_bindings();
}

#[test]
fn modules() {
    assert_bindings("sb-contract/task", task::register);
    assert_bindings("sb-contract/list", list::register);
    assert_bindings("sb-contract/platform", services::platform::register);
}

#[test]
fn a_module_without_commands_has_no_file() {
    assert_bindings("sb-contract/none", |_| {});
}

#[test]
#[should_panic(expected = "64-bit")]
fn a_64_bit_number_is_refused() {
    assert_bindings("sb-contract/wide", |r| r.query("test/wide", |_, id: u64| Ok(id)));
}

#[test]
#[should_panic(expected = "out of date")]
fn a_missing_file_is_noticed() {
    if std::env::var_os("UPDATE_BINDINGS").is_some() {
        panic!("out of date"); // it would write the file
    }
    assert_bindings("sb-contract/missing", |r| r.query("test/missing", |_, (): ()| Ok(1)));
}

#[test]
#[should_panic(expected = "but not that type")]
fn a_name_of_the_contract_cant_mean_something_else() {
    #[derive(serde::Serialize, ts_rs::TS)]
    struct Target {
        other: bool,
    }
    assert_bindings("sb-contract/clash", |r| r.query("test/clash", |_, (): ()| Ok(Target { other: true })));
}
