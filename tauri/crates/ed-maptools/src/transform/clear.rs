use super::*;
use ed_map::{actions::NewGroups, entities::find_field, session::NewValue};
use sb_fields::{Step, Value};
use sb_maps::read::EntityIdField;
use std::collections::HashSet;

#[derive(Deserialize, TS)]
pub(super) struct Clear {
    view: u32,
    field: Reset,
}

#[derive(Clone, Copy, Deserialize, TS)]
enum Reset {
    Position,
    Rotation,
    Scale,
    DisplayGroups,
    DrawGroups,
    CollisionMask,
    EntityId,
    EntityGroupIds,
}

impl Reset {
    fn title(self) -> &'static str {
        match self {
            Self::Position => "Reset position",
            Self::Rotation => "Reset rotation",
            Self::Scale => "Reset scale",
            Self::DisplayGroups => "Clear display groups",
            Self::DrawGroups => "Clear draw groups",
            Self::CollisionMask => "Clear collision masks",
            Self::EntityId => "Clear entity IDs",
            Self::EntityGroupIds => "Clear entity groups",
        }
    }

    fn groups(self) -> &'static [&'static str] {
        match self {
            Self::DrawGroups => &["DrawGroups"],
            Self::DisplayGroups => &["DisplayGroups", "DispGroups"],
            Self::CollisionMask => &["CollisionMask"],
            Self::EntityGroupIds => &["EntityGroupIDs"],
            _ => &[],
        }
    }

    fn field(self, map: &OpenMap, object: u32) -> Option<NewValue> {
        let fields = map.fields(object)?;
        let (name, value) = match self {
            Self::Position => ("Position", Vector3::ZERO),
            Self::Rotation => ("Rotation", Vector3::ZERO),
            Self::Scale => ("Scale", Vector3::ONE),
            Self::EntityId => {
                let field = EntityIdField::of(&fields.object_type())?;
                return Some(NewValue { object, path: field.path().clone(), value: field.to_value(0) });
            }
            _ => return None,
        };
        if !matches!(map.value(object, name), Ok(Value::Vector3(_))) {
            return None;
        }
        Some(NewValue { object, path: vec![Step::Field(name.to_owned())].into(), value: value.into() })
    }
}

pub(super) fn apply(p: &mut Project, args: Clear) -> Result<bool> {
    p.take_back()?;
    let selection = Selection::read(p, args.view)?;
    let field = args.field;
    let step = if field.groups().is_empty() {
        let values = selection.each(p, |map, id| Ok(field.field(map, id)))?;
        actions::set_fields(p, values)?
    } else {
        let mut seen = HashSet::new();
        let changes = selection.each(p, |map, id| {
            let object = if matches!(field, Reset::EntityGroupIds) { id } else { scene::group_owner(map, id) };
            if !seen.insert(object) {
                return Ok(None);
            }
            let Some(source) = map.fields(object) else { return Ok(None) };
            Ok(field.groups().iter().find_map(|name| {
                let path = find_field(source, name)?;
                let Value::Array(values) = path.get(source).ok()? else { return None };
                // Signed entity groups use -1 for "none" and are skipped by the C# action.
                if !values.iter().all(|v| {
                    matches!(v, Value::U32(_))
                        || (!matches!(field, Reset::EntityGroupIds) && matches!(v, Value::I32(_)))
                }) {
                    return None;
                }
                Some(NewGroups { object, path, groups: vec![0; values.len()] })
            }))
        })?;
        actions::set_groups(p, changes)?
    };
    run(p, step, field.title())
}
