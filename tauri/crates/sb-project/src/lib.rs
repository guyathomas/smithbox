//! The files of a project: archives, folders, descriptors and where everything is.

pub mod kept_scan;
pub mod locators;
pub mod project_model;
pub mod vfs;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("sb-project/vfs", vfs::register);
    r.module("sb-project/project_model", project_model::register);
}
