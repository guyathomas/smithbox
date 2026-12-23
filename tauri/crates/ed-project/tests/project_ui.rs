use ed_project::project_ui;
use sb_contract::assert_bindings;

#[test]
fn bindings() {
    assert_bindings("ed-project/project_ui", project_ui::register);
}
