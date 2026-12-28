//! What the objects of a map are, what they are called, where they are and what they refer to. Package `map-entities`.
//!
//! Nothing here changes a map. What would move an object comes as [`NewValue`](crate::session::NewValue)s for an
//! action.

mod changes;
mod commands;
mod fields;
mod find;
mod names;
mod per_type;
mod placement;
mod reference_fields;
mod references;
mod role;
pub(crate) mod rows;
mod targets;
mod transform;

pub(crate) use changes::{transform_values, turned_by};
pub use commands::{register, EntityInfo, FieldUse};
pub use fields::{find_field, own_field};
pub use find::{asset_by_id, by_entity_id, collision_by_id, enemy_by_id, region_by_id};
pub(crate) use per_type::PerType;
pub(crate) use placement::own_transform;
pub use placement::Places;
pub use reference_fields::part_references;
pub(crate) use reference_fields::{visit_references, Scope};
pub use references::{references_from, references_to, Reference, References, Use};
pub use role::Role;
pub(crate) use targets::{Rules, Targets};
pub use transform::{from_euler, from_euler_xzy, Transform};
