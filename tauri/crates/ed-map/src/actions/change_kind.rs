use sb_contract::{AppError, Project, Result};
use sb_settings::Localization;

use super::places::placed_objects;
use super::step::{Change, MapStep};
use super::texts;
use crate::session::{EntityData, MapSession};

/// Changes the classes of parts, regions and events, such as from `Enemy` to `DummyEnemy` (`EntChangeTypeAction`).
/// `classes` has the new class for each of some old ones; objects of other classes stay as they are. `None` when none
/// changes.
///
/// Every field that the new class has too keeps its value. The others come back with an undo.
pub fn change_class(project: &Project, objects: &[u32], classes: &[(&str, &str)]) -> Result<Option<MapStep>> {
    let session: &MapSession = project.parts.get()?;
    let (mut changes, mut changed, mut names, mut view) = (Vec::new(), Vec::new(), Vec::new(), 0);
    for object in placed_objects(session, objects)? {
        let map = session.map_of(object)?;
        let EntityData::Entry(entry) = map.entity(object)?.data() else { continue };
        let Some((old, new)) = classes.iter().find(|(old, new)| *old == entry.kind().name && old != new) else {
            continue;
        };
        let kinds = super::add::classes(map, map.entity(object)?.kind());
        let index = kinds.iter().position(|name| name == new);
        let Some(entry) = index.and_then(|index| entry.to_kind(index)) else {
            return Err(AppError::invalid(format!("An object of the class {old} can't become one of the class {new}")));
        };
        if changes.is_empty() {
            view = map.view();
        }
        changes.push(Change::Replace { object, data: EntityData::Entry(entry) });
        changed.push(object);
        if !names.contains(new) {
            names.push(*new);
        }
    }
    let name = match names.as_slice() {
        [class] => {
            let objects = texts::name_objects(project, &changed)?;
            project.shared.get::<Localization>().format("MAP_History_Change_Type_To", &[&objects, class])
        }
        _ => texts::about(project, "MAP_History_Change_Type", &changed)?,
    };
    let step = MapStep::new(view, changes, name);
    Ok(step.map(|step| step.selecting_undone(changed).keeping_references([])))
}
