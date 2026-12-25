//! Pictures of textures: parts of them for the viewer, and small ones for everyone else.

mod thumbnails;
pub(crate) mod viewer;

use std::sync::Arc;

use sb_contract::services::Thumbnails;
use sb_contract::Registry;

pub use thumbnails::TextureThumbnails;
pub use viewer::{Pictures, TextureLevels};

pub fn register(r: &mut Registry) {
    r.service::<dyn Thumbnails>(Arc::new(TextureThumbnails::default()));
    viewer::register(r);
}
