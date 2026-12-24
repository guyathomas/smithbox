//! How the history calls the steps (`MapHistory.cs`).

use sb_contract::{Project, Result};
use sb_settings::Localization;

use crate::entities::Places;
use crate::session::{MapSession, OpenMap};

/// More fields than this are only counted.
const MAX_FIELDS: usize = 3;

/// Those that only place an object.
const TRANSFORM_FIELDS: [&str; 9] =
    ["Position", "Rotation", "Scale", "PositionX", "PositionY", "PositionZ", "RotationX", "RotationY", "RotationZ"];

pub(super) fn text(project: &Project, key: &str) -> String {
    project.shared.get::<Localization>().get(key).to_owned()
}

/// A text with the names of objects as its first argument.
pub(super) fn about(project: &Project, key: &str, objects: &[u32]) -> Result<String> {
    Ok(project.shared.get::<Localization>().format(key, &[&name_objects(project, objects)?]))
}

/// `Duplicate {0} to {1}`
pub(super) fn about_map(project: &Project, key: &str, objects: &[u32], map: &OpenMap) -> Result<String> {
    Ok(project.shared.get::<Localization>().format(key, &[&name_objects(project, objects)?, &map.name()]))
}

/// One object by its name, or else how many there are.
pub(super) fn name_objects(project: &Project, objects: &[u32]) -> Result<String> {
    let session = project.parts.get::<MapSession>()?;
    match objects {
        [object] => Ok(name_or_none(project, &Places::of(project, session.map_of(*object)?).name(*object))),
        _ => Ok(count_objects(project, objects.len())),
    }
}

/// Objects that aren't in a map yet, or not any more.
pub(super) fn name_loose(project: &Project, names: &[&str]) -> String {
    match names {
        [name] => name_or_none(project, name),
        _ => count_objects(project, names.len()),
    }
}

fn name_or_none(project: &Project, name: &str) -> String {
    if name.is_empty() {
        return text(project, "MAP_History_Unnamed");
    }
    name.to_owned()
}

fn count_objects(project: &Project, count: usize) -> String {
    project.shared.get::<Localization>().format("MAP_History_Objects", &[&count])
}

/// The fields and the objects that a step sets, each once.
pub(super) fn set_fields(project: &Project, fields: &[String], objects: &[u32]) -> Result<String> {
    let words = project.shared.get::<Localization>();
    let is_transform = |field: &String| TRANSFORM_FIELDS.contains(&field.as_str());
    // As when objects are dragged. One object is named with its field
    if objects.len() > 1 && fields.iter().all(is_transform) {
        return about(project, "MAP_History_Transform", objects);
    }
    let fields = if fields.len() <= MAX_FIELDS || objects.len() == 1 {
        fields.join(", ")
    } else {
        words.format("MAP_History_Fields", &[&fields.len()])
    };
    Ok(words.format("MAP_History_Set_Field", &[&fields, &name_objects(project, objects)?]))
}

/// A step with others in it that has no name of its own.
pub(super) fn with_more(project: &Project, first: &str, more: usize) -> String {
    project.shared.get::<Localization>().format("MAP_History_Compound", &[&first, &more])
}
