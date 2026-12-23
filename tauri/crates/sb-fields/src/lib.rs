//! Access to the fields of format objects by their C# names, which property editors, searches, comparisons, mass edits,
//! column views, the metadata XML and saved settings all use.
//!
//! [`fields!`](crate::fields) gives a plain struct this access:
//!
//! ```
//! #[derive(Debug, Clone, Default, PartialEq)]
//! pub struct Probe {
//!     pub name: String,
//!     pub group_ids: [u32; 4],
//! }
//!
//! sb_fields::fields! {
//!     Probe as "SoulsFormats.Example+Probe" {
//!         name "Name",
//!         group_ids "GroupIDs" [MSBEntityReference],
//!     }
//! }
//!
//! use sb_fields::Value;
//! let mut probe = Probe::default();
//! sb_fields::set(&mut probe, "GroupIDs[3]", Value::I32(7)).unwrap();
//! assert_eq!(probe.group_ids, [0, 0, 0, 7]);
//! assert_eq!(sb_fields::get(&probe, "GroupIDs[3]"), Ok(Value::U32(7)));
//! ```
//!
//! Objects whose fields are only known at run time implement [`Object`] with a [`TypeRef::Shared`] descriptor.

mod access;
mod convert;
mod desc;
mod error;
mod field;
mod json;
mod macros;
mod object;
mod path;
mod text;
mod value;

pub use access::{assign, copy_matching, diff, get, insert, remove, set, snapshot, walk, Difference};
pub use desc::{Access, Attribute, EnumDesc, EnumOption, EnumRef, EnumRepr, FieldDesc, FieldType, TypeDesc, TypeRef};
pub use error::{FieldError, Result};
#[doc(hidden)]
pub use field::field_desc_of;
pub use field::Field;
pub use object::{Described, Items, Node, NodeMut, Object};
pub use path::{FieldPath, Step};
pub use value::{EnumValue, ObjectValue, Value};

#[doc(hidden)]
pub mod private {
    pub use std::borrow::Cow;
    pub use std::sync::LazyLock;
}
