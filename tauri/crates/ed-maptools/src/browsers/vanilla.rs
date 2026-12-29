//! A comparison is a snapshot. Restoring a removed entry checks the source
//! version under the write lock so an obsolete row cannot edit another map.
use super::*;
use ed_map::check_search::{read_vanilla, removed_entries, vanilla_status};
use sb_contract::{AppError, DocId, TaskContext, VanillaStatus};
use sb_edit::Edit;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Serialize, Deserialize, TS, PartialEq)]
pub(super) struct Current {
    view: u32,
    map: DocId,
    name: String,
    revision: u32,
}

#[derive(Serialize, TS)]
struct Row {
    kind: String,
    name: String,
    object: u32,
}
#[derive(Serialize, TS)]
struct Removed {
    kind: String,
    name: String,
    place: usize,
}
#[derive(Serialize, TS)]
pub(super) struct Comparison {
    source: Current,
    available: bool,
    modified: Vec<Row>,
    added: Vec<Row>,
    removed: Vec<Removed>,
}

#[derive(Deserialize, TS)]
pub(super) struct Restore {
    source: Current,
    place: usize,
}

fn changed() -> AppError {
    AppError::conflict("The comparison is out of date. Compare the map again.")
}

pub(super) fn current_map(p: &Project, view: u32) -> Result<Option<Current>> {
    let Some(map) = current(p, view)? else { return Ok(None) };
    let revision = p.documents().version(map.id()).ok_or_else(changed)?;
    Ok(Some(Current { view, map: map.id(), name: map.name().into(), revision }))
}

impl Current {
    fn check<'a>(&self, p: &'a Project) -> Result<&'a OpenMap> {
        if current_map(p, self.view)?.as_ref() != Some(self) {
            return Err(changed());
        }
        p.parts.get::<MapSession>()?.map(self.map)
    }
}

pub(super) fn compare(cx: TaskContext, source: Current) -> Result<Comparison> {
    cx.read(|p| source.check(p).map(|_| ()))?;
    let available = read_vanilla(&cx, source.map)?;
    cx.read(|p| {
        let map = source.check(p)?;
        let mut modified = Vec::new();
        let mut added = Vec::new();
        let mut removed = Vec::new();
        if available {
            for (object, _, entry) in map.entries() {
                cx.check()?;
                let rows = match vanilla_status(p, map, object) {
                    VanillaStatus::Added => &mut added,
                    VanillaStatus::Modified => &mut modified,
                    _ => continue,
                };
                rows.push(Row { object, kind: entry.kind().name.into(), name: map.name_of(object).into_owned() });
            }
            for (place, old) in removed_entries(p, source.map)? {
                removed.push(Removed { place, kind: old.entry.kind().name.into(), name: old.entry.name().into() });
            }
        }
        Ok(Comparison { source, available, modified, added, removed })
    })
}
pub(super) fn restore(p: &mut Project, request: Restore) -> Result<()> {
    p.take_back()?;
    let source = request.source;
    let map = source.check(p)?;
    let removed = removed_entries(p, source.map)?;
    let (_, old) = removed.iter().find(|(at, _)| *at == request.place).ok_or_else(changed)?;
    let name = old.entry.name();
    if map.entries().any(|(_, kind, entry)| kind == old.kind && entry.name() == name) {
        return Err(AppError::conflict(format!("{} already contains {name}", map.name())));
    }
    if let Some(added) = ed_map::check_search::restore(p, source.map, &[request.place])? {
        added.step.run(p)?;
    }
    Ok(())
}
