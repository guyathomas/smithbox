//! What a crate needs from one that comes after it. The later crate registers its implementation with
//! [`Registry::service`](crate::Registry::service); who needs it asks [`Shared::service`](crate::Shared::service) and
//! hides the feature when there is none.

pub mod entity_names;
pub mod full_mod_merger;
pub mod open_maps;
pub mod platform;
pub mod project_extension;
pub mod text_lookup;
pub mod thumbnails;
pub mod used_by;

pub use entity_names::EntityNames;
pub use full_mod_merger::FullModMerger;
pub use open_maps::OpenMaps;
pub use platform::Platform;
pub use project_extension::ProjectExtension;
pub use text_lookup::TextLookup;
pub use thumbnails::Thumbnails;
pub use used_by::UsedBy;
