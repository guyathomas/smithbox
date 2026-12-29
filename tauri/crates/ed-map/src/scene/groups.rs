//! The groups tested when drawing a part. The groups a tool edits in the file needn't be those of this
//! object, or even the field called DrawGroups. C# Entity.UpdateDispDrawGroups and DisplayGroupFields.
use std::collections::HashMap;

use sb_fields::{FieldPath, Node, Object, Step, Value};
use sb_viewport::DrawGroups;

use crate::entities::{find_field, Role};
use crate::session::{EntityKind, OpenMap};

struct Names(HashMap<String, u32>);

fn reference(object: &dyn Object) -> Option<String> {
    find_field(object, "DrawGroups")?;
    let path = find_field(object, "CollisionName").or_else(|| find_field(object, "CollisionPartName"))?;
    let (Step::Field(name), rest) = path.steps().split_last()? else { return None };
    let Node::Object(owner) = FieldPath::from(rest.to_vec()).node(object)? else { return None };
    if owner.object_type().field(name)?.attribute("NoRenderGroupInheritence").is_some() {
        return None;
    }
    let Value::String(name) = path.get(object).ok()? else { return None };
    (!name.is_empty()).then_some(name)
}

/// Enemies, among others, can inherit the groups of the collision they stand on. Connect collisions
/// explicitly opt out. A dangling name leaves the part's own groups in effect.
pub fn group_owner(map: &OpenMap, id: u32) -> u32 {
    if map.entity(id).ok().and_then(|part| part.role()) == Some(Role::ConnectCollision) {
        return id;
    }
    let Some(name) = map.fields(id).and_then(reference) else { return id };
    let by_name = map.derived(|map| {
        let mut names = HashMap::new();
        for (id, _) in map.of_kind(EntityKind::Part) {
            names.entry(map.name_of(id).into_owned()).or_insert(id);
        }
        Names(names)
    });
    by_name.0.get(&name).copied().unwrap_or(id)
}

pub(super) fn field(object: &dyn Object, name: &str) -> Option<Value> {
    find_field(object, name)?.get(object).ok()
}

fn words(object: &dyn Object, name: &str) -> Option<Vec<u32>> {
    let Value::Array(values) = field(object, name)? else { return None };
    values.into_iter().map(|word| Some(word.as_integer()? as u32)).collect()
}

/// DS1R and DS3 give group zero to ungrouped collisions, except for certain hit filters.
pub(super) fn legacy_collision(groups: &mut [u32], filter: Option<u8>) {
    const KEEP_ZERO: u64 = 0x3FDFA00;
    if groups.iter().all(|word| *word == 0) && !filter.is_some_and(|id| id < 64 && KEEP_ZERO & (1 << id) != 0) {
        if let Some(first) = groups.first_mut() {
            *first = 1;
        }
    }
}

fn stored(object: &dyn Object, role: Option<Role>) -> Option<Vec<u32>> {
    if role != Some(Role::ConnectCollision) && find_field(object, "AltDisplayGroups").is_some() {
        return words(object, "DisplayGroups");
    }
    let mut groups = words(object, "DrawGroups")?;
    if role == Some(Role::Collision)
        && find_field(object, "DispGroups").is_some()
        && find_field(object, "DisplayGroupStruct").is_none()
        && !object.object_type().name.starts_with("SoulsFormats.MSB2+")
    {
        let filter = match field(object, "HitFilterID") {
            Some(Value::U8(id)) => Some(id),
            _ => None,
        };
        legacy_collision(&mut groups, filter);
    }
    Some(groups)
}

/// Draw groups before a tool overrides the loader's state. The map id scopes multi-map previews.
pub fn draw_groups(map: &OpenMap, id: u32) -> DrawGroups {
    let owner = group_owner(map, id);
    let role = |id| map.entity(id).ok().and_then(|entity| entity.role());
    DrawGroups {
        groups: map.fields(owner).and_then(|object| stored(object, role(owner))),
        map: Some(map.id().0),
        is_character: role(id).is_some_and(Role::is_character),
        zero_groups_hidden: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_groups_depend_on_collision_filter_and_layout() {
        for id in 0..=u8::MAX {
            let mut groups = [0, 0, 0, 0];
            legacy_collision(&mut groups, Some(id));
            let expected = if matches!(id,9|11..=16|18..=25) { 0 } else { 1 };
            assert_eq!(groups, [expected, 0, 0, 0], "{id}");
        }
        let mut groups = [0, 4, 0, 0];
        legacy_collision(&mut groups, None);
        assert_eq!(groups, [0, 4, 0, 0]);
    }
}

#[cfg(test)]
#[path = "groups_parity.rs"]
mod groups_parity;
