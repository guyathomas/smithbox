//! Objects by what is in their fields.

use std::collections::HashSet;

use sb_fields::Value;
use sb_maps::read::{entity_id, entity_id_u32, MapEntry};

use super::fields::{find_field, own_field};
use super::placement::Places;
use super::role::Role;
use super::rows;
use crate::session::{EntityData, EntityKind, OpenMap};

impl Places<'_> {
    /// The value of a field of the object itself, ignoring case, or of a column by its exact name (`GetPropertyValue`).
    /// `None` when there is none, or when it is null. A row also has an `ID` and a `Name`.
    pub fn property(&self, id: u32, name: &str) -> Option<Value> {
        let value = match self.map.entity(id).ok()?.data() {
            EntityData::Rows { row, location } => {
                let (params, row, location) = (self.params?, *row, *location);
                match rows::value(params, row, location, name) {
                    Some(value) => rows::to_field_value(value),
                    None if name.eq_ignore_ascii_case("ID") => rows::id(params, row, location)?.into(),
                    None if name.eq_ignore_ascii_case("Name") => rows::name(params, row, location)?.into(),
                    None => return None,
                }
            }
            _ => {
                let object = self.map.fields(id)?;
                object.get_at(own_field(&object.object_type(), name)?)?
            }
        };
        (value != Value::Null).then_some(value)
    }

    /// The ID that a row has, which for a generator is that of its location.
    pub(crate) fn row_id(&self, id: u32) -> Option<i32> {
        let EntityData::Rows { row, location } = self.map.entity(id).ok()?.data() else { return None };
        rows::id(self.params?, *row, *location)
    }

    /// The first number from `value` on, going on from 0 after 255, that no object has in a field. A field that isn't a
    /// byte counts as 0. `value` itself when all are taken.
    pub fn next_unique(&self, field: &str, value: u8) -> u8 {
        let number = |id: &u32| match self.property(*id, field)? {
            Value::U8(number) => Some(number),
            _ => Some(0),
        };
        let used: HashSet<u8> = self.map.objects().iter().filter_map(number).collect();
        (0..=u8::MAX).map(|step| value.wrapping_add(step)).find(|number| !used.contains(number)).unwrap_or(value)
    }
}

/// The object that a link to an entity id leads to (`map/idselect/{kind}/{map}/{id}`, `MapCommandQueue`). It is the
/// first with this id, but the kinds `enemy` and `region` prefer an enemy or a region. 0 stands for no id, and -1 of the
/// older games is 4294967295.
pub fn by_entity_id(map: &OpenMap, id: u32, kind: &str) -> Option<u32> {
    let is_wanted = |object: &u32| match (kind, map.entity(*object)) {
        ("enemy", Ok(entity)) => entity.role().is_some_and(Role::is_character),
        ("region", Ok(entity)) => entity.kind() == EntityKind::Region,
        _ => true,
    };
    let has_id = |object: &&u32| map.fields(**object).is_some_and(|fields| entity_id_u32(fields) == id);
    let mut found = map.objects().iter().filter(has_id).filter(|_| id != 0).copied();
    let first = found.next()?;
    Some([first].into_iter().chain(found).find(is_wanted).unwrap_or(first))
}

/// The first enemy with an entity id, written as a decimal number. `with_groups` also finds one in a group with this
/// id.
pub fn enemy_by_id(map: &OpenMap, id: &str, with_groups: bool) -> Option<u32> {
    by_id(map, |entry| {
        Role::of(entry) == Some(Role::Enemy) && (has_id(entry, id) || with_groups && in_group(entry, id))
    })
}

/// The first asset, or object of the older games, with an entity id.
pub fn asset_by_id(map: &OpenMap, id: &str) -> Option<u32> {
    by_id(map, |entry| Role::of(entry) == Some(Role::Asset) && has_id(entry, id))
}

/// The first region with an entity id. Those of Armored Core VI are also in groups, where 0 stands for none.
pub fn region_by_id(map: &OpenMap, id: &str) -> Option<u32> {
    let regions = map.of_kind(EntityKind::Region).filter_map(|(region, entity)| Some((region, entity.entry()?)));
    first(regions, |entry| has_id(entry, id) || id != "0" && in_group(entry, id))
}

/// The first collision with an entity id.
pub fn collision_by_id(map: &OpenMap, id: &str) -> Option<u32> {
    by_id(map, |entry| Role::of(entry) == Some(Role::Collision) && has_id(entry, id))
}

fn by_id(map: &OpenMap, is_it: impl Fn(&dyn MapEntry) -> bool) -> Option<u32> {
    first(map.of_kind(EntityKind::Part).filter_map(|(part, entity)| Some((part, entity.entry()?))), is_it)
}

fn first<'a>(
    mut entries: impl Iterator<Item = (u32, &'a dyn MapEntry)>,
    is_it: impl Fn(&dyn MapEntry) -> bool,
) -> Option<u32> {
    entries.find(|(_, entry)| is_it(*entry)).map(|(id, _)| id)
}

/// The numbers are compared as text, so ` 10` and `010` find nothing.
fn has_id(entry: &dyn MapEntry, id: &str) -> bool {
    entity_id(entry).is_some_and(|number| number.to_string() == id)
}

fn in_group(entry: &dyn MapEntry, id: &str) -> bool {
    let groups = |name| find_field(entry, name)?.get(entry).ok();
    // The second is Dark Souls III
    match groups("EntityGroupIDs").or_else(|| groups("EntityGroups")) {
        Some(Value::Array(groups)) => groups.iter().filter_map(Value::as_integer).any(|group| group.to_string() == id),
        _ => false,
    }
}
