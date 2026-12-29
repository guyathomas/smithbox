//! The Projectile Editor lists and edits the Param Editor's rows. Selection
//! uses project row UIDs, including when two game IDs are the same.
mod fields;
mod list;
mod properties;

use sb_contract::Registry;

pub(crate) use fields::Search;

pub fn register(r: &mut Registry) {
    list::register(r);
    fields::register(r);
    r.query("projectile/properties", properties::properties);
}
