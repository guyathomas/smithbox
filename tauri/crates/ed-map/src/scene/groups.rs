//! Which draw groups an object has: its own, or those of the collision it stands on. C#: `Entity.ResolveStoredGroups` and
//! `DisplayGroupFields`.

use std::collections::HashMap;

use sb_fields::{FieldPath, Node, Object, Step, Value};

use crate::entities::{find_field, own_field, Role};
use crate::session::OpenMap;

/// The groups of an object by what they are for, whatever the game calls the fields.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Groups {
    /// It is drawn when one of these is shown.
    pub draw: Option<Vec<u32>>,
    /// Of a collision: what is shown while the player stands on it.
    pub display: Option<Vec<u32>>,
}

/// An object that is drawn by groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grouped {
    /// Whose groups they are: the object itself, or the collision that it names.
    pub owner: u32,
    pub groups: Groups,
}

/// The hit filters of Dark Souls Remastered and III whose collisions stay without groups
/// (`Claude/Documentation/Draw Groups (DS1R, DS3) Analysis.md`, §4.1).
const ZERO_GROUP_HIT_FILTERS: u64 = 0x3FDFA00;

/// `None` for what has no groups, which is always drawn.
pub fn groups_of(map: &OpenMap, id: u32) -> Option<Grouped> {
    let object = map.fields(id)?;
    find_field(object, "DrawGroups")?;
    let of = |owner: u32| {
        let object = map.fields(owner)?;
        let role = map.entity(owner).ok()?.role();
        let Groups { draw, display } = arrays(object, role);
        let groups =
            Groups { draw: with_zero_rule(object, role, draw), display: with_zero_rule(object, role, display) };
        Some(Grouped { owner, groups })
    };
    collision_below(map, id, object).and_then(of).or_else(|| of(id))
}

/// The first object of each name.
struct ByName(HashMap<String, u32>);

impl ByName {
    fn new(map: &OpenMap) -> Self {
        let mut names = HashMap::with_capacity(map.objects().len());
        for id in map.objects() {
            names.entry(map.name_of(*id).into_owned()).or_insert(*id);
        }
        Self(names)
    }
}

/// The collision whose groups count for an object in place of its own.
fn collision_below(map: &OpenMap, id: u32, object: &dyn Object) -> Option<u32> {
    // A connect collision is drawn as the maps are that it names, not as its collision
    if map.entity(id).ok()?.role() == Some(Role::ConnectCollision) {
        return None;
    }
    let path = find_field(object, "CollisionName").or_else(|| find_field(object, "CollisionPartName"))?;
    if keeps_own_groups(object, &path) {
        return None;
    }
    let Value::String(name) = path.get(object).ok()? else { return None };
    (!name.is_empty()).then(|| map.derived(ByName::new).0.get(&name).copied())?
}

/// Whether the field that a path leads to only names a collision, without taking its groups.
fn keeps_own_groups(object: &dyn Object, path: &FieldPath) -> bool {
    let Some((Step::Field(name), outer)) = path.steps().split_last() else { return false };
    let is_marked = |object: &dyn Object| {
        let ty = object.object_type();
        ty.field(name).is_some_and(|field| field.attribute("NoRenderGroupInheritence").is_some())
    };
    match FieldPath::from(outer.to_vec()).node(object) {
        _ if outer.is_empty() => is_marked(object),
        Some(Node::Object(object)) => is_marked(object),
        _ => false,
    }
}

/// The groups by their role (`DisplayGroupFields.GroupArrays`). In Elden Ring and later a part is drawn in its
/// `DisplayGroups`, and its `DrawGroups` only keep characters awake.
fn arrays(object: &dyn Object, role: Option<Role>) -> Groups {
    let display = array(object, "DisplayGroups").or_else(|| array(object, "DispGroups"));
    if role != Some(Role::ConnectCollision) && has(object, "AltDisplayGroups") {
        let shown = (role == Some(Role::Collision)).then(|| struct_groups(object)).flatten();
        return Groups { draw: display, display: shown };
    }
    Groups { draw: array(object, "DrawGroups"), display }
}

/// The groups of a `DisplayGroupStruct`, with the one that its `Condition` adds.
fn struct_groups(object: &dyn Object) -> Option<Vec<u32>> {
    let Node::Object(inside) = object.node_at(own_field(&object.object_type(), "DisplayGroupStruct")?) else {
        return None;
    };
    let mut groups = array(inside, "DispGroups")?;
    let condition = value(inside, "Condition").and_then(|value| usize::try_from(value.as_integer()?).ok());
    if let Some((condition, word)) = condition.and_then(|bit| Some((bit, groups.get_mut(bit / 32)?))) {
        *word |= 1 << (condition % 32);
    }
    Some(groups)
}

/// Dark Souls Remastered and III load a collision without groups as one of group 0 (`CollisionZeroRule`).
fn with_zero_rule(object: &dyn Object, role: Option<Role>, groups: Option<Vec<u32>>) -> Option<Vec<u32>> {
    let mut groups = groups?;
    let is_empty = groups.iter().all(|word| *word == 0);
    if is_empty && role == Some(Role::Collision) && has_old_groups(object) {
        let filter = match value(object, "HitFilterID") {
            Some(Value::U8(filter)) if filter < 64 => ZERO_GROUP_HIT_FILTERS >> filter & 1 != 0,
            _ => false,
        };
        if let Some(first) = groups.first_mut().filter(|_| !filter) {
            *first = 1;
        }
    }
    Some(groups)
}

/// `IsLegacyLayout`: the groups of the games up to Dark Souls III, but for Dark Souls II.
fn has_old_groups(object: &dyn Object) -> bool {
    has(object, "DrawGroups")
        && has(object, "DispGroups")
        && !has(object, "AltDisplayGroups")
        && !has(object, "DisplayGroupStruct")
        && !object.object_type().name.contains("MSB2")
}

fn has(object: &dyn Object, name: &str) -> bool {
    value(object, name).is_some()
}

/// Of the object itself, or of what is in one of its fields.
fn value(object: &dyn Object, name: &str) -> Option<Value> {
    if let Some(index) = own_field(&object.object_type(), name) {
        return object.get_at(index);
    }
    let mut inside = object.object_type().visible().map(|(index, _)| index).collect::<Vec<_>>().into_iter();
    inside.find_map(|index| match object.node_at(index) {
        Node::Object(inside) => inside.get_at(own_field(&inside.object_type(), name)?),
        _ => None,
    })
}

/// Bits, which some games keep in signed numbers.
fn array(object: &dyn Object, name: &str) -> Option<Vec<u32>> {
    match value(object, name)? {
        Value::Array(words) => words.iter().map(|word| Some(word.as_integer()? as u32)).collect(),
        _ => None,
    }
}
