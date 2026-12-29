//! What the previews of several editors share.

use sb_contract::Registry;

pub mod animation;
pub mod browser;
pub mod clips;
pub mod composition;
pub mod edges;
pub mod wardrobe;

pub fn register(r: &mut Registry) {
    r.module("ed-preview/animation", animation::register);
    r.module("ed-preview/browser", browser::register);
    r.module("ed-preview/clips", clips::register);
    r.module("ed-preview/composition", composition::register);
    r.module("ed-preview/wardrobe", wardrobe::register);
}
