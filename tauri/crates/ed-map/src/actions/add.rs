use std::collections::HashSet;

use sb_contract::{AppError, DocId, Project, Result};
use sb_fields::{FieldPath, ObjectValue, Value};
use sb_io::Vector3;
use sb_maps::read::MapFile;
use sb_settings::Localization;

use super::ids::{IdOptions, UsedIds};
use super::loose::Loose;
use super::names::{PartNumbers, UsedNames};
use super::places::{home_for, Place, Placing};
use super::rows::{name_start, next_id, used_ids, Insertions, LooseRows, RowPlace};
use super::step::{Change, MapStep, Placement};
use super::texts;
use crate::session::{EntityData, EntityKind, MapSession, NewEntity, OpenMap};

/// A step that adds objects.
pub struct Added {
    pub step: MapStep,
    /// The ids they will have, without those of the objects under them.
    pub objects: Vec<u32>,
}

/// Adds objects at the end of a map (`EntAddAction`), under `parent` or where such objects belong. `None` without any.
/// Their names may have to be made [unique](super::UsedNames::unique) before. `ids` changes their numbers, as the
/// settings want it for a prefab. The objects under them stay as they are.
pub fn add(
    project: &Project,
    map: DocId,
    objects: Vec<NewEntity>,
    parent: Option<u32>,
    ids: &IdOptions,
) -> Result<Option<Added>> {
    let map = project.parts.get::<MapSession>()?.map(map)?;
    let mut placing = Placing::new(map);
    let (mut added, mut names) = (Vec::new(), Vec::new());
    let mut used = (*ids != IdOptions::default()).then(|| UsedIds::of(map));
    // The C# looks for the numbers in use when the first part is in the map with its old one
    let first_part = objects.iter().find(|object| object.kind == EntityKind::Part).map(|part| &part.data);
    if let (Some(used), Some(EntityData::Entry(part))) = (&mut used, first_part) {
        used.take_instance_id(part.as_ref());
    }
    for mut object in objects {
        let parent = match parent {
            Some(parent) => map.entity(parent).map(|_| parent)?,
            None => home_for(project, map, object.kind, None)?,
        };
        if let (Some(used), EntityData::Entry(_)) = (&mut used, &object.data) {
            let mut data = Loose::copy_of(project, &object.data)?;
            ids.apply(&mut data, used)?;
            object.data = data.into_data()?;
        }
        names.push(name_of(project, &object.data));
        added.push(add_tree(project, &mut placing, object, parent));
    }
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let words = project.shared.get::<Localization>();
    let name = words.format("MAP_History_Add", &[&texts::name_loose(project, &names)]);
    let changes = vec![Change::Insert { map: map.id(), objects: placing.finish(&HashSet::new()) }];
    if added.is_empty() {
        return Ok(None);
    }
    let step = MapStep::new(map.view(), changes, name);
    Ok(step
        .map(|step| Added { step: step.selecting(added.clone(), Vec::new()).keeping_references([]), objects: added }))
}

fn add_tree(project: &Project, placing: &mut Placing, object: NewEntity, parent: u32) -> u32 {
    let id = project.new_id();
    placing.add(id, object.kind, object.data, Place::End, (parent, Place::End));
    for child in object.children {
        add_tree(project, placing, child, id);
    }
    id
}

fn name_of(project: &Project, data: &EntityData) -> String {
    match data {
        EntityData::File(name) => name.clone(),
        data => Loose::copy_of(project, data).map(|data| data.name()).unwrap_or_default(),
    }
}

/// The classes that the game's map can have in a list, in the order of the file format: `MapPiece`, `Enemy`...
pub fn classes(map: &OpenMap, kind: EntityKind) -> Vec<&'static str> {
    let list = match kind {
        EntityKind::Part => map.rest().parts(),
        EntityKind::Region => map.rest().regions(),
        EntityKind::Event => map.rest().events(),
        _ => return Vec::new(),
    };
    list.kinds().iter().map(|kind| kind.name).collect()
}

/// A new part, region or event with the values that the C# gives one. It has no name yet.
pub fn new_object(map: &OpenMap, kind: EntityKind, class: &str) -> Result<NewEntity> {
    let unknown = || AppError::invalid(format!("The map can't have a {kind:?} of the class {class}"));
    let index = classes(map, kind).iter().position(|name| *name == class).ok_or_else(unknown)?;
    let mut file = MapFile::for_saving(map.rest());
    let list = match kind {
        EntityKind::Part => file.parts_mut(),
        EntityKind::Region => file.regions_mut(),
        _ => file.events_mut(),
    };
    let ty = list.describe_kind(index).ok_or_else(unknown)?;
    list.insert(0, &ObjectValue::new(ty))?;
    let entries = file.take_entries();
    let entry = entries.parts.into_iter().chain(entries.regions).chain(entries.events).next().ok_or_else(unknown)?;
    Ok(NewEntity { kind, data: EntityData::Entry(entry), children: Vec::new() })
}

/// Creates one object with some values (`CreateAction.AddNewEntity`), and names it: a part after its model, as the game
/// does it. Anything else keeps the name it has, with a number if that is taken, or else is named after its class. It
/// goes to the point `at` in the world, where the user places things, if there is one.
pub fn create(
    project: &Project,
    map: DocId,
    object: NewEntity,
    values: Vec<(FieldPath, Value)>,
    parent: Option<u32>,
    at: Option<Vector3>,
) -> Result<Option<Added>> {
    let open = project.parts.get::<MapSession>()?.map(map)?;
    let mut data = Loose::copy_of(project, &object.data)?;
    for (path, value) in values {
        path.set(data.get_mut()?, value)?;
    }
    let mut used = UsedNames::of_kind(open, object.kind, &HashSet::new());
    let model = match "ModelName".parse::<FieldPath>()?.get(data.get()) {
        Ok(Value::String(model)) if object.kind == EntityKind::Part && !model.is_empty() => Some(model),
        _ => None,
    };
    let name = match model {
        Some(model) => {
            let number = PartNumbers::of(open, &HashSet::new()).reserve(&model, &mut used);
            if let Some((field, value)) = number.field {
                field.parse::<FieldPath>()?.set(data.get_mut()?, Value::I64(value))?;
            }
            number.name
        }
        None => {
            let ty = data.get().object_type();
            let class = ty.name.rsplit(['+', '.']).next().unwrap_or_default();
            let name = data.name();
            used.unique(if name.is_empty() { class } else { &name })
        }
    };
    // Companion rows are identified by index. In particular a BTPB
    // group's optional name must stay absent when the file has no names.
    if matches!(
        object.kind,
        EntityKind::Part
            | EntityKind::Region
            | EntityKind::Event
            | EntityKind::Light
            | EntityKind::FogVolume
            | EntityKind::PartPose
    ) {
        data.set_name(name)?;
    }
    let object = NewEntity { data: data.into_data()?, ..object };
    // The part's number is free and in its name, so the settings for prefabs don't count here
    let added = add(project, map, vec![object], parent, &IdOptions::default())?;
    Ok(added.map(|Added { step, objects }| {
        let placed = at.and_then(|point| Some(Placement::At { object: *objects.first()?, point }));
        Added { step: placed.into_iter().fold(step, MapStep::placing), objects }
    }))
}

/// Adds an object of Dark Souls II with new rows in the params of the map.
pub(crate) fn add_rows(project: &Project, map: DocId, kind: EntityKind, at: Option<Vector3>) -> Result<Added> {
    let map = project.parts.get::<MapSession>()?.map(map)?;
    let id = next_id(&used_ids(project, map, kind));
    let mut rows = LooseRows::new(project, map, kind, id)?;
    if kind == EntityKind::DS2EventLocation {
        // One without a size can't be seen or picked
        rows.set_scale(Vector3::ONE)?;
    }
    let (data, new) = rows.into_rows(project, map.name())?;
    let name = format!("{}{id}", name_start(kind));
    let mut insertions = Insertions::default();
    new.into_iter().for_each(|row| insertions.add(row, RowPlace::End));

    let object = project.new_id();
    let mut placing = Placing::new(map);
    placing.add(object, kind, data, Place::End, (home_for(project, map, kind, None)?, Place::End));
    let insert = Change::Insert { map: map.id(), objects: placing.finish(&HashSet::new()) };
    let words = project.shared.get::<Localization>();
    let name = words.format("MAP_History_Add", &[&texts::name_loose(project, &[&name])]);
    let step = MapStep::new(map.view(), insertions.finish().chain([insert]).collect(), name);
    let step = step.ok_or_else(|| AppError::internal("A new object has no changes"))?;
    let has_place = matches!(kind, EntityKind::DS2Generator | EntityKind::DS2EventLocation);
    let placed = at.filter(|_| has_place).map(|point| Placement::At { object, point });
    let step = placed.into_iter().fold(step.selecting(vec![object], Vec::new()), MapStep::placing);
    Ok(Added { step, objects: vec![object] })
}
