use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, DocId, Project, Result};
use sb_settings::Localization;

use super::delete::{by_map, with_cleared};
use super::loose::Loose;
use super::names::UsedNames;
use super::places::{check_own, home_for, placed_objects, Place, Placing};
use super::rows::{own_rows, removals, used_ids, Insertions, RowPlace};
use super::step::{Change, MapStep, Placement};
use super::texts;
use crate::entities::{references_from, references_to, Places, Use};
use crate::session::{EntityData, EntityKind, MapSession, OpenMap};

/// Where objects go.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MoveOptions {
    /// `None`: each to the end of its own map.
    pub map: Option<DocId>,
    /// The node of the file for lights, which another map needs.
    pub node: Option<u32>,
    /// Empties the references between the objects and those that stay, in both directions. They mean nothing otherwise,
    /// or something else in the other map. [`broken_by_moving`] has them, to ask the user first.
    pub clear_references: bool,
    /// In another map they stay where they are in the world. Otherwise they keep their positions, which mean another
    /// place in a map with another offset.
    pub keep_world: bool,
}

/// Moves objects to the end of a map (`EntMoveAction`, `MoveToMapAction`). They keep their ids, and are selected after
/// it and after an undo. Refused when a name is taken in the list where the object goes. `None` when none can be moved.
pub fn move_objects(project: &Project, objects: &[u32], options: &MoveOptions) -> Result<Option<MapStep>> {
    let session: &MapSession = project.parts.get()?;
    let objects = placed_objects(session, objects)?;
    let Some(first) = objects.first() else { return Ok(None) };
    let sources = by_map(session, &objects)?;
    if let Some(target) = options.map {
        check_names(project, &sources, session.map(target)?)?;
        check_ids(project, &sources, session.map(target)?)?;
    }

    let mut placings: Vec<Placing> = Vec::new();
    let (mut frames, mut rows) = (Vec::new(), Insertions::default());
    for object in &objects {
        let map = session.map_of(*object)?;
        let entity = map.entity(*object)?;
        check_own(entity)?;
        let target = options.map.map_or(Ok(map), |target| session.map(target))?;
        if options.keep_world && target.id() != map.id() {
            frames.push((*object, Places::of(project, map).parent_world(*object)?));
        }
        let node = options.node.filter(|_| entity.kind() == EntityKind::Light);
        let parent = match entity.parent() {
            Some(parent) if options.map.is_none() && node.is_none() => parent,
            _ => home_for(project, target, entity.kind(), node)?,
        };
        let at = placings.iter().position(|placing| placing.map().id() == target.id()).unwrap_or(placings.len());
        if at == placings.len() {
            placings.push(Placing::new(target));
        }
        if let Some(placing) = placings.get_mut(at) {
            place(project, placing, &mut rows, map, *object, parent)?;
        }
    }

    let (mut changes, mut removed) = (Vec::new(), HashSet::new());
    for (map, objects) in &sources {
        let below: Vec<_> = objects.iter().flat_map(|object| map.below(*object)).collect();
        changes.push(Change::Remove { map: map.id(), objects: objects.clone() });
        changes.extend(removals(project, map, &below)?);
        removed.extend(below);
    }
    changes.extend(rows.finish());
    for placing in placings {
        let map = placing.map().id();
        changes.push(Change::Insert { map, objects: placing.finish(&removed) });
    }

    let mut cleared = Vec::new();
    let name = match options.map {
        Some(target) => {
            if options.clear_references {
                cleared = broken_by_moving(session, &objects, target)?;
            }
            texts::about_map(project, "MAP_History_Move_To_Map", &objects, session.map(target)?)?
        }
        None => texts::about(project, "MAP_History_Move", &objects)?,
    };
    let step = with_cleared(project, session.map_of(*first)?.view(), &cleared, changes, name);
    let finish = |step: MapStep| step.selecting(objects.clone(), objects).keeping_references([]);
    Ok(step.map(|step| finish(step).placing(Placement::InWorld(frames))))
}

/// Puts an object at the end, with everything under it. Rows are in the params of one map, so those of another get new
/// ones.
fn place(
    project: &Project,
    placing: &mut Placing,
    rows: &mut Insertions,
    map: &OpenMap,
    object: u32,
    parent: u32,
) -> Result<()> {
    let entity = map.entity(object)?;
    let (data, new) = match Loose::copy_of(project, entity.data()) {
        Ok(Loose::Rows(copy)) if placing.map().id() != map.id() => copy.into_rows(project, placing.map().name())?,
        _ => (entity.data().clone(), own_rows(project, entity.data())?),
    };
    new.into_iter().for_each(|row| rows.add(row, RowPlace::End));
    placing.add(object, entity.kind(), data, Place::End, (parent, Place::End));
    for child in entity.children() {
        place(project, placing, rows, map, *child, object)?;
    }
    Ok(())
}

/// The references that don't mean the same when objects go to another map: those between them and what stays.
pub fn broken_by_moving(session: &MapSession, objects: &[u32], target: DocId) -> Result<Vec<Use>> {
    let objects = placed_objects(session, objects)?;
    let moved: HashSet<_> = objects.iter().copied().collect();
    let mut broken = Vec::new();
    for (map, objects) in by_map(session, &objects)?.into_iter().filter(|(map, _)| map.id() != target) {
        let to = references_to(map, &objects).into_iter().filter(|reference| !moved.contains(&reference.object));
        let from = references_from(map, &objects).into_iter().filter(|reference| !moved.contains(&reference.target));
        broken.extend(to.chain(from));
    }
    Ok(broken)
}

/// Two rows of a param can't have the same ID, or the map can't be saved.
fn check_ids(project: &Project, sources: &[(&OpenMap, Vec<u32>)], target: &OpenMap) -> Result<()> {
    let mut used: HashMap<EntityKind, HashSet<i32>> = HashMap::new();
    for (map, objects) in sources.iter().filter(|(map, _)| map.id() != target.id()) {
        for object in objects {
            let entity = map.entity(*object)?;
            if !matches!(entity.data(), EntityData::Rows { .. }) {
                continue;
            }
            let Loose::Rows(rows) = Loose::copy_of(project, entity.data())? else { continue };
            let used = used.entry(entity.kind()).or_insert_with(|| used_ids(project, target, entity.kind()));
            if !used.insert(rows.id()) {
                let words = project.shared.get::<Localization>();
                let places = Places::of(project, map);
                let name = places.name(*object);
                let text = words.format("MAP_Data_DS2_Generator_ID_Collision", &[&rows.id(), &&*name]);
                return Err(AppError::refused(text));
            }
        }
    }
    Ok(())
}

/// A reference means the first object with a name, so no object can come to one that has it. Objects of one map can
/// share theirs, as events do, but not those of two.
fn check_names(project: &Project, sources: &[(&OpenMap, Vec<u32>)], target: &OpenMap) -> Result<()> {
    const MAX_NAMED: usize = 10;
    let mut clashes: Vec<String> = Vec::new();
    for kind in [EntityKind::Part, EntityKind::Region, EntityKind::Event] {
        let mut used = UsedNames::of_kind(target, kind, &HashSet::new());
        for (map, objects) in sources.iter().filter(|(map, _)| map.id() != target.id()) {
            let is_meant = |id: &&u32| map.entity(**id).is_ok_and(|entity| entity.kind() == kind);
            let names: Vec<_> = objects.iter().filter(is_meant).map(|id| map.name_of(*id).into_owned()).collect();
            let taken = names.iter().filter(|name| !name.is_empty() && used.contains(name));
            for name in taken.cloned().collect::<Vec<_>>() {
                if !clashes.contains(&name) {
                    clashes.push(name);
                }
            }
            used.extend(names);
        }
    }
    if clashes.is_empty() {
        return Ok(());
    }
    let words = project.shared.get::<Localization>();
    let more = match clashes.len().checked_sub(MAX_NAMED) {
        Some(more) if more > 0 => words.format("MAP_Move_Dialog_Name_Clash_More", &[&more]),
        _ => String::new(),
    };
    clashes.truncate(MAX_NAMED);
    let shown = clashes.join(", ");
    Err(AppError::refused(words.format("MAP_Move_Dialog_Name_Clash", &[&target.name(), &shown, &more])))
}
