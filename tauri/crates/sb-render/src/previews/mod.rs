//! Pictures of single models and meshes, for browsers and tools. See `docs/formats/renderer-preview-capture.md`.
//!
//! A [`Studio`] draws whatever it is given, without a viewport. [`ModelPreviews`] has one on a thread of its own, loads the
//! models that a page shows, and keeps their pictures.
//!
//! What a viewport shows is taken with [`ViewportHandle::capture`](crate::viewport_host::ViewportHandle::capture).

mod kept;
mod models;
mod picture;
mod studio;

pub use models::{ModelKind, ModelPreviews, PreviewModel, PreviewState};
pub use picture::{Picture, SceneImages};
pub use studio::{Studio, StudioError, MESH_ANGLE, MODEL_ANGLE, SIZE};
