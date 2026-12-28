//! Collision parts and light-shell parts both inherit map-specific defaults from
//! an existing MSB entry. Never copy its identity or its entity groups.
use super::stale;
use ed_map::{
    actions::{self, Added},
    entities::{Places, Role},
    session::{EntityData, EntityKind, NewEntity, OpenMap},
};
use sb_collision::naming::Naming;
use sb_contract::{AppError, Project, Result};
use sb_fields::{Object, Value};
use sb_io::{Matrix4x4, Vector3};
use std::{collections::HashSet, sync::Arc};

pub(super) fn template(map: &OpenMap, role: Role) -> Option<u32> {
    map.of_kind(EntityKind::Part).find_map(|(id, e)| (e.role() == Some(role)).then_some(id))
}

fn scalar(v: &Value, n: i32) -> Result<Value> {
    let unknown = || AppError::invalid("Invalid instance or entity group field");
    Ok(match v {
        Value::I32(_) => Value::I32(n),
        Value::U32(_) => Value::U32(n.try_into().map_err(|_| unknown())?),
        Value::I16(_) => Value::I16(n.try_into().map_err(|_| unknown())?),
        Value::U16(_) => Value::U16(n.try_into().map_err(|_| unknown())?),
        Value::U8(_) => Value::U8(n.try_into().map_err(|_| unknown())?),
        Value::I8(_) => Value::I8(n.try_into().map_err(|_| unknown())?),
        Value::I64(_) => Value::I64(n.into()),
        Value::U64(_) => Value::U64(n.try_into().map_err(|_| unknown())?),
        _ => return Err(unknown()),
    })
}

#[derive(Clone, Copy)]
pub(crate) struct Place {
    parent: u32,
    position: Vector3,
    rotation: Vector3,
    pub world: Matrix4x4,
}

impl Place {
    pub(crate) fn root(p: &Project, map: &OpenMap, point: Option<Vector3>) -> Result<Self> {
        let parent = map.root();
        let root = Places::of(p, map).world_matrix(parent)?;
        let position = match point {
            Some(value) => value.transform(&root.invert().ok_or_else(stale)?),
            None => Vector3::ZERO,
        };
        if !super::super::finite(position) {
            return Err(AppError::invalid("Invalid part placement"));
        }
        Ok(Self { parent, position, rotation: Vector3::ZERO, world: Matrix4x4::from_translation(position) * root })
    }
    pub(super) fn anchor(p: &Project, map: &OpenMap, id: u32) -> Result<Self> {
        let parent = map.entity(id)?.parent().unwrap_or(map.root());
        let vector = |field| match map.value(id, field)? {
            Value::Vector3(value) if super::super::finite(value) => Ok(value),
            _ => Err(stale()),
        };
        let places = Places::of(p, map);
        let mut local = places.local_transform(id)?;
        local.scale = Vector3::ONE;
        Ok(Self {
            parent,
            position: vector("Position")?,
            rotation: vector("Rotation")?,
            world: local.matrix() * places.parent_world(id)?,
        })
    }
}

pub(crate) fn prepare(
    map: &OpenMap,
    naming: Naming,
    model: &str,
    place: Place,
    role: Role,
    init: impl FnOnce(&mut dyn Object) -> Result<()>,
) -> Result<NewEntity> {
    let mut object = if let Some(id) = template(map, role) {
        let entry = map.entity(id)?.entry().ok_or_else(stale)?.copy_entry();
        NewEntity { kind: EntityKind::Part, data: EntityData::Entry(entry), children: Vec::new() }
    } else if role == Role::MapPiece {
        actions::new_object(map, EntityKind::Part, "MapPiece")?
    } else {
        return Err(AppError::refused("There is no collision part in this map to copy"));
    };
    let EntityData::Entry(entry) = &mut object.data else {
        return Err(stale());
    };
    let part = Arc::get_mut(entry).ok_or_else(stale)?;
    let used: HashSet<_> = map.objects().iter().map(|&id| map.name_of(id).to_ascii_lowercase()).collect();
    let (name, instance) = naming.part_name(model, |s| used.contains(&s.to_ascii_lowercase()));
    sb_fields::set(part, "ModelName", Value::String(model.to_owned()))?;
    sb_fields::set(part, "Name", Value::String(name))?;
    sb_maps::read::set_entity_id(part, naming.no_entity_id().into());
    if let Ok(Value::Array(values)) = sb_fields::get(part, "EntityGroupIDs") {
        let groups = values.iter().map(|v| scalar(v, 0)).collect::<Result<Vec<_>>>()?;
        sb_fields::set(part, "EntityGroupIDs", Value::Array(groups))?;
    }
    if let Ok(value) = sb_fields::get(part, "InstanceID") {
        sb_fields::set(part, "InstanceID", scalar(&value, instance)?)?;
    }
    if sb_fields::get(part, "Scale").is_ok() {
        sb_fields::set(part, "Scale", Value::Vector3(Vector3::ONE))?;
    }
    sb_fields::set(part, "Position", Value::Vector3(place.position))?;
    sb_fields::set(part, "Rotation", Value::Vector3(place.rotation))?;
    init(part)?;
    Ok(object)
}

pub(crate) fn add(p: &Project, map: &OpenMap, part: NewEntity, place: Place) -> Result<Added> {
    actions::add(p, map.id(), vec![part], Some(place.parent), &Default::default())?.ok_or_else(stale)
}
