use crate::{Result, TaskContext};

/// Small pictures. Each implementation is registered for itself and answers for what it knows. Implemented by
/// visual-texture-core, renderer-icons and renderer-preview-capture.
pub trait Thumbnails: Send + Sync {
    /// At most `size` pixels wide and high. `None` when the subject isn't its kind.
    fn picture(&self, cx: &TaskContext, subject: &PictureOf, size: u32) -> Result<Option<Picture>>;
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PictureOf {
    /// A texture by its name in a container, or the first one in it.
    Texture {
        path: String,
        name: Option<String>,
    },
    /// An icon by the number that params hold.
    Icon {
        /// The icon configuration of the field.
        group: String,
        /// The starts of the names that the row can have it under, in this order.
        prefixes: Vec<String>,
        id: i64,
    },
    Model {
        path: String,
    },
}

#[derive(Debug, Clone)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Four bytes a pixel, not premultiplied.
    pub rgba: Vec<u8>,
}
