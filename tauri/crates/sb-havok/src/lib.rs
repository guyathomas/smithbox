//! Havok packfiles and tagfiles, read through the type registries of their SDKs.
//!
//! Start with [`HavokDocument::read`]. Its objects are data rather than classes: [`Record`] gets and sets fields by
//! name, and the [`Type`](reflection::Type) of a record tells which fields it has.
//!
//! ```
//! use sb_havok::{profile, HavokDocument, Record};
//!
//! fn rename_bones(data: &[u8]) -> sb_io::Result<Vec<u8>> {
//!     let mut document = HavokDocument::read(data, &profile::ER, None)?;
//!     let skeletons: Vec<_> = document.objects.objects_of("hkaSkeleton").map(|(id, _)| id).collect();
//!     for id in skeletons {
//!         for bone in document.objects[id].list_mut::<Record>("bones")? {
//!             let name = bone.str("name")?.unwrap_or_default().to_uppercase();
//!             bone.set("name", name)?;
//!         }
//!     }
//!     document.write()
//! }
//! ```

pub mod file;
mod info;
mod limits;
pub mod packfile;
pub mod profile;
pub mod reflection;
pub mod tagfile;
pub mod value;

pub use file::{HavokDocument, HavokSource};
pub use info::HavokFileInfo;
pub use profile::{HavokContainer, HavokProfile, HavokSdk};
pub use tagfile::{HavokCompendium, TagfileDialect};
pub use value::{Array, Element, Items, ObjectGraph, ObjectId, Record, Value};
