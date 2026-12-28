//! Files beside the MSB used by the Map Editor and its tools.

pub mod legacy;
pub mod mfr;
pub mod navigation;
pub mod nvc;
mod objects;
pub mod prefab;
pub mod sekiro;
mod store;
mod writing;

use sb_contract::Registry;
use writing::Writing;

pub use objects::fog_textures;
pub(crate) use objects::preview_lighting;
pub(crate) use writing::{Fingerprint, SavedBytes};

pub fn register(r: &mut Registry) {
    use crate::session::{FileKind, MapBank};
    use std::sync::Arc;
    objects::register(r);
    r.service::<dyn MapBank>(Arc::new(legacy::Bank));
    r.service::<dyn MapBank>(Arc::new(mfr::Bank));
    r.service::<dyn MapBank>(Arc::new(nvc::Bank));
    for kind in [FileKind::Wall, FileKind::Edge] {
        r.service::<dyn MapBank>(Arc::new(sekiro::Bank(kind)));
    }
}
