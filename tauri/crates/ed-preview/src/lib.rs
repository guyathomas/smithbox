//! What the previews of several editors share.

use sb_contract::Registry;

pub mod animations;
pub mod camera_clips;
pub mod composition;
pub mod model_previews;

pub fn register(r: &mut Registry) {
    r.module("ed-preview/animations", animations::register);
    r.module("ed-preview/model_previews", model_previews::register);
    r.module("ed-preview/composition", composition::register);
}
