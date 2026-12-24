//! What the previews of several editors share.

use sb_contract::Registry;

pub mod composition;

pub fn register(r: &mut Registry) {
    r.module("ed-preview/composition", composition::register);
}
