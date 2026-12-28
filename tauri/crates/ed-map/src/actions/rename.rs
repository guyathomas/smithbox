use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use sb_contract::{AppError, Project, Result};
use sb_fields::Value;
use sb_io::encoding::to_lower_invariant;
use sb_maps::meta::MapData;
use sb_maps::read::MapFile;
use sb_settings::{Localization, Settings};

use super::delete::by_map;
use super::lists::ListChange;
use super::loose::name_path;
use super::names::{model_of, name_clashes, PartNumbers, UsedNames};
use super::places::placed_objects;
use super::step::{Change, MapStep};
use super::texts;
use crate::entities::Places;
use crate::session::{EntityKind, MapSession, OpenMap};

/// Renames objects (`EntRenameAction`). `None` when they have these names already.
///
/// A name that another object of the same list has is refused for one object. Several objects get the next free names
/// then, among those that aren't renamed themselves.
///
/// With `follow`, all references to the objects get their new names; without, they mean nothing then. The community
/// name of an object goes with it, and its place in the groups of the user if the settings say so.
pub fn rename(project: &Project, names: Vec<(u32, String)>, follow: bool) -> Result<Option<MapStep>> {
    let session: &MapSession = project.parts.get()?;
    let names = match names.as_slice() {
        [(object, name)] => {
            check_free(project, session.map_of(*object)?, *object, name)?;
            names
        }
        _ => free_names(session, names)?,
    };
    into_step(project, names, follow, Vec::new())
}

/// Gives objects one name that the user typed: several get it with a number behind (`{name}_0`), or when references
/// follow, with their class and a number in it (`{name}-Enemy_0`).
pub fn rename_all(project: &Project, objects: &[u32], name: &str, follow: bool) -> Result<Option<MapStep>> {
    let session: &MapSession = project.parts.get()?;
    let objects = placed_objects(session, objects)?;
    if let [object] = objects.as_slice() {
        return rename(project, vec![(*object, name.to_owned())], follow);
    }
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut names = Vec::with_capacity(objects.len());
    for object in objects {
        let class = if follow { format!("-{}", session.map_of(object)?.type_name(object)?) } else { String::new() };
        let count = counts.entry(class.clone()).or_default();
        names.push((object, format!("{name}{class}_{count}")));
        *count += 1;
    }
    rename(project, names, follow)
}

/// Names parts after their models as the game does, with the number that goes with it: `AEG099_060_9000`
/// (`ApplyNameFromModel`). Those that have such a name keep it. `None` when all do.
pub fn rename_after_models(project: &Project, objects: &[u32], follow: bool) -> Result<Option<MapStep>> {
    let session: &MapSession = project.parts.get()?;
    let (mut names, mut numbers) = (Vec::new(), Vec::new());
    for (map, objects) in by_map(session, &placed_objects(session, objects)?)? {
        let with_model = |id: &u32| {
            let model = model_of(map, *id);
            model.map(|model| (*id, model))
        };
        let parts: Vec<_> = objects.iter().filter_map(with_model).collect();
        // They give up their names and numbers, so that one can keep its own
        let own = parts.iter().map(|(id, _)| *id).collect();
        let mut free = PartNumbers::of(map, &own);
        let mut used = UsedNames::of_kind(map, EntityKind::Part, &own);
        let mut waiting = Vec::new();
        for (part, model) in parts {
            let name = map.name_of(part);
            if is_after_model(map, part, &model) && !used.contains(&name) {
                used.extend([name.into_owned()]);
            } else {
                waiting.push((part, model));
            }
        }
        for (part, model) in waiting {
            let number = free.reserve(&model, &mut used);
            names.push((part, number.name));
            if let Some((field, value)) = number.field {
                numbers.push(Change::Set { object: part, path: field.parse()?, value: Value::I64(value) });
            }
        }
    }
    into_step(project, names, follow, numbers)
}

/// Checks nothing: the names are free. `numbers` go into the step with them.
fn into_step(
    project: &Project,
    names: Vec<(u32, String)>,
    follow: bool,
    numbers: Vec<Change>,
) -> Result<Option<MapStep>> {
    let session: &MapSession = project.parts.get()?;
    let is_new = |(object, name): &(u32, String)| {
        session.map_of(*object).map(|map| name_of(project, map, *object) != name.as_str())
    };
    let mut renamed = Vec::with_capacity(names.len());
    for name in names {
        if is_new(&name)? {
            renamed.push(name);
        }
    }
    let objects: Vec<_> = renamed.iter().map(|(object, _)| *object).collect();
    let words = project.shared.get::<Localization>();
    let mut name = match renamed.as_slice() {
        [(object, name)] => words.format(
            "MAP_History_Rename_One",
            &[&&*name_of(project, session.map_of(*object)?, *object), &name.as_str()],
        ),
        _ => texts::about(project, "MAP_History_Rename", &objects)?,
    };
    if !numbers.is_empty() {
        // As many as there are objects with one, as in the C#
        name = texts::with_more(project, &name, numbers.len());
    }
    let followed = follow_in_lists(project, &renamed)?;
    let set = |(object, name)| Change::Set { object, path: name_path(), value: Value::String(name) };
    let changes: Vec<_> = renamed.into_iter().map(set).chain(numbers).chain(followed).collect();
    let view = match changes.first() {
        Some(Change::Set { object, .. }) => session.map_of(*object)?.view(),
        _ => return Ok(None),
    };
    let left = if follow { Vec::new() } else { objects };
    Ok(MapStep::new(view, changes, name).map(|step| step.keeping_references(left)))
}

fn name_of<'a>(project: &'a Project, map: &'a OpenMap, object: u32) -> Cow<'a, str> {
    Cow::Owned(Places::of(project, map).name(object).into_owned())
}

/// The community names and groups of the project, which know objects by their names.
fn follow_in_lists(project: &Project, names: &[(u32, String)]) -> Result<Vec<Change>> {
    let session: &MapSession = project.parts.get()?;
    // It isn't there while the lists are loading
    let Ok(data) = project.parts.get::<MapData>() else { return Ok(Vec::new()) };
    // First all are taken, so that objects can trade their names
    let (mut taken, mut given) = (Vec::new(), Vec::new());
    #[derive(Default)]
    struct Moves {
        names: HashMap<String, String>,
        unlabelled: Vec<u32>,
    }
    let mut renamed: Vec<(&OpenMap, Moves)> = Vec::new();
    for (object, new) in names {
        let map = session.map_of(*object)?;
        let old = map.name_of(*object).into_owned();
        if old.is_empty() || new.is_empty() {
            continue;
        }
        let index = renamed.iter().position(|(other, _)| other.id() == map.id()).unwrap_or_else(|| {
            renamed.push((map, Moves::default()));
            renamed.len() - 1
        });
        let moves = &mut renamed[index].1;
        if let Some(name) = data.object_names.get(map.name(), &old) {
            let of_map = |change| Change::List { map: map.name().to_owned(), change };
            taken.push(of_map(ListChange::CommunityName { object: old.clone(), name: String::new(), owner: None }));
            given.push(of_map(ListChange::CommunityName { object: new.clone(), name: name.to_owned(), owner: None }));
        } else if map.entity(*object)?.entry().is_some() {
            moves.unlabelled.push(*object);
        }
        moves.names.entry(old).or_insert_with(|| new.clone());
    }
    taken.append(&mut given);
    let adjust = project.shared.get::<Settings>().map_editor.MapEditor_MapContentGroup_AutoAdjustName;
    for (map, moves) in renamed {
        if !moves.unlabelled.is_empty() {
            let change = ListChange::RenamedWithoutAlias(moves.unlabelled);
            taken.push(Change::List { map: map.name().to_owned(), change });
        }
        if adjust {
            let names = data.groups.renamed(map.name(), &moves.names);
            if !names.is_empty() {
                taken.push(Change::List { map: map.name().to_owned(), change: ListChange::NamesInGroups(names) });
            }
        }
    }
    Ok(taken)
}

fn check_free(project: &Project, map: &OpenMap, object: u32, name: &str) -> Result<()> {
    if name_clashes(map, object, name).is_empty() {
        return Ok(());
    }
    // C# also says which object has the name, which is the name again
    let words = project.shared.get::<Localization>();
    Err(AppError::refused(words.format("MAP_Rename_Name_Clash", &[&name, &name, &map.name()])))
}

/// The names, or the next free ones in the lists of the objects.
fn free_names(session: &MapSession, names: Vec<(u32, String)>) -> Result<Vec<(u32, String)>> {
    let renamed: HashSet<_> = names.iter().map(|(object, _)| *object).collect();
    let mut lists = HashMap::new();
    let mut free = Vec::with_capacity(names.len());
    for (object, name) in names {
        let map = session.map_of(object)?;
        let kind = map.entity(object)?.kind();
        let used = lists.entry((map.id(), kind)).or_insert_with(|| UsedNames::of_kind(map, kind, &renamed));
        free.push((object, used.unique(&name)));
    }
    Ok(free)
}

/// Whether a part is named `{model}_{nnnn}`, with the number that is its instance ID in the games where it is one.
fn is_after_model(map: &OpenMap, part: u32, model: &str) -> bool {
    let name = map.name_of(part);
    let Some((start, number)) = name.rsplit_once('_') else { return false };
    let is_number = number.len() == 4 && number.bytes().all(|digit| digit.is_ascii_digit());
    if !is_number || to_lower_invariant(start) != to_lower_invariant(model) {
        return false;
    }
    if !matches!(map.rest().as_ref(), MapFile::ER(_) | MapFile::NR(_)) {
        return true;
    }
    let instance_id = map.value(part, "InstanceID").ok().and_then(|value| value.as_integer());
    instance_id.is_none() || instance_id == number.parse().ok()
}
