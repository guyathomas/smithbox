use sb_contract::{Changes, DocId, Project, Registry, Result, VanillaStatus};
use sb_edit::Edit;
use sb_fields::FieldPath;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::check::{check_maps, stops_save, Problem};
use super::search::{MapSearch, SearchProblem};
use super::vanilla::{
    is_compared, read_vanilla, removed_entries, restore, revert, short_text, vanilla_differences, vanilla_status,
};
use crate::actions::can_set;
use crate::session::{EntityKind, MapSession};

pub fn register(r: &mut Registry) {
    r.query("map/check", check);
    r.query("map/search", search);
    r.task("map/vanilla/read", |cx, args: OfMap| read_vanilla(&cx, args.map));
    r.query("map/vanilla/compare", compare);
    r.query("map/vanilla/removed", removed);
    r.edit("map/vanilla/revert", revert_fields);
    r.edit("map/vanilla/restore", restore_objects);
}

#[derive(Debug, Deserialize, TS)]
struct ToCheck {
    /// The names of open maps. Null for all.
    maps: Option<Vec<String>>,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct Checked {
    problems: Vec<Problem>,
    /// Whether the settings keep the maps from being saved with them.
    stops_save: bool,
}

fn check(project: &Project, args: ToCheck) -> Result<Checked> {
    let problems = check_maps(project, args.maps.as_deref())?;
    Ok(Checked { stops_save: stops_save(project, &problems), problems })
}

#[derive(Debug, Deserialize, TS)]
struct ToFind {
    map: DocId,
    text: String,
    exact: bool,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct Found {
    objects: Vec<u32>,
    problems: Vec<SearchProblem>,
    /// It asks for changed objects, and `map/vanilla/read` wasn't called for the map yet.
    needs_vanilla: bool,
}

fn search(project: &Project, args: ToFind) -> Result<Found> {
    let map = project.parts.get::<MapSession>()?.map(args.map)?;
    let search = MapSearch::new(&args.text, args.exact);
    Ok(Found {
        objects: search.find(project, map),
        problems: search.problems(project, map),
        needs_vanilla: search.needs_vanilla() && !is_compared(project, map),
    })
}

#[derive(Debug, Deserialize, TS)]
struct OfMap {
    map: DocId,
}

#[derive(Debug, Deserialize, TS)]
struct OfObject {
    object: u32,
}

/// An object beside that of the game.
#[derive(Debug, Serialize, TS)]
struct Compared {
    /// `None` when `map/vanilla/read` wasn't called for the map yet.
    status: VanillaStatus,
    fields: Vec<ChangedField>,
}

/// A field that isn't as in the game.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct ChangedField {
    path: String,
    current: String,
    vanilla: String,
    can_revert: bool,
}

fn compare(project: &Project, args: OfObject) -> Result<Compared> {
    let map = project.parts.get::<MapSession>()?.map_of(args.object)?;
    let entry = map.entity(args.object)?.entry();
    let field = |found: sb_fields::Difference| ChangedField {
        current: short_text(&found.left),
        vanilla: short_text(&found.right),
        can_revert: entry.is_some_and(|entry| can_set(entry, &found.path)),
        path: found.path.to_string(),
    };
    let fields = vanilla_differences(project, args.object)?.into_iter().map(field).collect();
    Ok(Compared { status: vanilla_status(project, map, args.object), fields })
}

/// An object of the game that the map doesn't have.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct RemovedObject {
    /// Its place in the game's map, for `map/vanilla/restore`.
    place: usize,
    kind: EntityKind,
    /// Such as `Enemy`.
    type_name: String,
    name: String,
}

fn removed(project: &Project, args: OfMap) -> Result<Vec<RemovedObject>> {
    let removed = removed_entries(project, args.map)?.into_iter();
    let object = |(place, removed): (_, super::VanillaEntry)| RemovedObject {
        place,
        kind: removed.kind,
        type_name: removed.entry.kind().name.to_owned(),
        name: removed.entry.name().to_owned(),
    };
    Ok(removed.map(object).collect())
}

#[derive(Debug, Deserialize, TS)]
struct ToRevert {
    objects: Vec<u32>,
    /// Those of `map/vanilla/compare`. Null for all.
    paths: Option<Vec<String>>,
}

/// Null when nothing was to be set back.
fn revert_fields(project: &mut Project, args: ToRevert) -> Result<Option<Changes>> {
    project.take_back()?;
    let paths = args.paths.map(|paths| paths.iter().map(|path| path.parse()).collect::<Result<Vec<FieldPath>, _>>());
    let step = revert(project, &args.objects, paths.transpose()?.as_deref())?;
    step.map(|step| step.run(project)).transpose()
}

#[derive(Debug, Deserialize, TS)]
struct ToRestore {
    map: DocId,
    /// Of `map/vanilla/removed`.
    places: Vec<usize>,
}

fn restore_objects(project: &mut Project, args: ToRestore) -> Result<Option<Changes>> {
    project.take_back()?;
    let added = restore(project, args.map, &args.places)?;
    added.map(|added| added.step.run(project)).transpose()
}
