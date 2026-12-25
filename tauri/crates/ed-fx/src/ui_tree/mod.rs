//! The tree of an effect, the inspector of its parts, and the curve editor. Package `visual-fx-ui-tree`.
//!
//! What a view shows of its effect is in [`TreeState`], a part of [`FxView`](crate::ui_list::FxView).

mod codec;
mod curve;
mod files;
mod inspector;
mod names;
mod state;
mod tree;

use sb_contract::Registry;

pub(crate) use state::{unfold_to, TreeState};

pub use codec::GameTextures;
pub use curve::CurveEdit;

pub fn register(r: &mut Registry) {
    state::register(r);
    tree::register(r);
    inspector::register(r);
    curve::register(r);
    files::register(r);
}
