//! The types of each SDK, and what can be worked out from them.

pub(crate) mod builder;
mod layout;
mod registry;
mod types;

pub use layout::{HavokLayout, HavokLayoutRules, HavokTypeLayout};
pub(crate) use registry::class_name;
pub use registry::TypeRegistry;
pub use types::{
    member_flags, optional, type_flags, ArrayShape, IntStorage, Interface, Member, Preset, TemplateParameter,
    TemplateValue, Type, TypeData, TypeKind, TypeTable,
};
