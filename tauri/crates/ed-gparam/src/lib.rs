//! The GPARAM Editor.

pub mod gparam_core;

use sb_contract::Registry;

pub fn register(r: &mut Registry) {
    r.module("ed-gparam/gparam_core", gparam_core::register);
}
