//! What the objects of a map are, what they are called, where they are and what they refer to. Package `map-entities`.
//!
//! Nothing here changes a map. What would move an object, or keep the references to one that gets another name, comes
//! as [`NewValue`](crate::session::NewValue)s for an action.

mod changes;
mod commands;
mod fields;
mod find;
mod names;
mod per_type;
mod placement;
mod references;
mod role;
mod rows;
mod transform;

pub use commands::{register, EntityInfo};
pub use fields::{find_field, own_field};
pub use find::{asset_by_id, by_entity_id, collision_by_id, enemy_by_id, region_by_id};
pub use placement::Places;
pub use references::{follow_names, references_from, references_to, Reference, References, Use};
pub use role::Role;
pub use transform::{from_euler, from_euler_xzy, Transform};
