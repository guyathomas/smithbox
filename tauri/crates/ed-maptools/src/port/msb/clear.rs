//! Discard placements made by earlier runs, then either clear vanilla parts
//! or restore only the names recorded in the manifest. Existing replacements,
//! deleted vanilla entries and references the user has reassigned take priority.
use super::super::{
    collision::Summary,
    manifest::Manifest,
    map_binders::Built,
    objects::Names,
    pair::{PortPair, PortRequest, Route},
    stage::Stage,
};
use ed_map::entities::part_references;
use sb_contract::{AppError, Result};
use sb_fields::{FieldPath, Value};
use sb_maps::read::MapFile;
use sb_msb::{er, nr, Entry, Param};
use std::collections::{BTreeMap, BTreeSet};

type Set = BTreeSet<String>;
type Lists<'a, E> = (&'a mut Param<E>, &'a Param<E>);

fn empty<E: Entry>(entry: &E, path: &FieldPath) -> bool {
    path.get(entry).is_ok_and(|v| v == Value::Null || v.as_str() == Some(""))
}

fn places_removed<E: Entry>(event: &E, removed: &Set) -> Result<bool> {
    Ok(sb_fields::get(event, "PartName")?.as_str().is_some_and(|name| removed.contains(&name.to_lowercase())))
}

trait RestorablePart: Entry {
    fn matches_original(&self, original: &Self) -> bool {
        self == original
    }
}

impl RestorablePart for er::parts::Part {}

impl RestorablePart for nr::parts::Part {
    fn matches_original(&self, original: &Self) -> bool {
        // The writer derives this hidden index from the order within a kind.
        // Only parts have this rule. Nightreign events persist their own index.
        if self.type_index == original.type_index {
            return self == original;
        }
        let mut copy = self.clone();
        copy.type_index = original.type_index;
        &copy == original
    }
}

// The manifest stores names, not a backup of the project. Only clear rows
// and reference slots that restore/relink can reconstruct from vanilla.
fn check_clear<E: Entry>(
    current: &Param<E>,
    original: &Param<E>,
    cleared: &Set,
    folded: &Set,
    drops: impl Fn(&E) -> Result<bool>,
    same_entry: impl Fn(&E, &E) -> bool,
) -> Result<()> {
    let mut vanilla = BTreeMap::<_, Vec<_>>::new();
    for entry in &original.entries {
        vanilla.entry(entry.name()).or_default().push(entry);
    }
    let mut removed = BTreeMap::<_, Vec<_>>::new();
    let mut kept = BTreeSet::new();
    for entry in &current.entries {
        if drops(entry)? {
            removed.entry(entry.name()).or_default().push(entry);
            continue;
        }
        kept.insert((entry.kind_index(), entry.name()));
        // relink looks up the first vanilla entry of this kind and name.
        let source = vanilla
            .get(entry.name())
            .and_then(|rows| rows.iter().copied().find(|old| old.kind_index() == entry.kind_index()));
        for (path, name) in part_references(entry) {
            if folded.contains(&name.to_lowercase())
                && (!cleared.contains(&name)
                    || !source.is_some_and(|old| path.get(old).is_ok_and(|v| v.as_str() == Some(name.as_str()))))
            {
                return Err(AppError::conflict(format!(
                    "Clear Target would lose the reference from {} to {name}. Move the reference or turn off Clear Target.",
                    entry.name()
                )));
            }
        }
        if let Some(old) = source {
            for (path, name) in part_references(old) {
                if cleared.contains(&name) && empty(entry, &path) {
                    return Err(AppError::conflict(format!(
                        "Restoring after Clear Target would undo the removed reference from {} to {name}. Turn off Clear Target.",
                        entry.name()
                    )));
                }
            }
        }
    }
    for (name, mut rows) in removed {
        // Duplicate events can share a name and kind. A partial group would
        // either resurrect a deleted row or shadow a removed row on restore.
        let originals = vanilla.get(name).map(Vec::as_slice).unwrap_or_default();
        if originals.len() != rows.len()
            || !originals.iter().all(|old| {
                if kept.contains(&(old.kind_index(), name)) {
                    return false;
                }
                let Some(index) = rows.iter().position(|row| same_entry(*row, *old)) else { return false };
                rows.swap_remove(index);
                true
            })
        {
            return Err(AppError::conflict(format!(
                "Clear Target cannot safely restore the project changes to {name}. Turn off Clear Target or restore the vanilla entry first."
            )));
        }
    }
    Ok(())
}

fn restore<E: Entry>((current, original): Lists<'_, E>, names: &Set) -> Vec<E> {
    let have: BTreeSet<_> = current.entries.iter().map(|entry| (entry.kind_index(), entry.name())).collect();
    let added: Vec<_> = original
        .entries
        .iter()
        .filter(|e| names.contains(e.name()) && !have.contains(&(e.kind_index(), e.name())))
        .cloned()
        .collect();
    current.entries.extend_from_slice(&added);
    added
}

fn relink<E: Entry>((current, original): Lists<'_, E>, restored: &Set) -> Result<usize> {
    if restored.is_empty() {
        return Ok(0);
    }
    let mut count = 0;
    let mut names = BTreeMap::new();
    for e in &original.entries {
        names.entry((e.kind_index(), e.name())).or_insert(e);
    }
    for e in &mut current.entries {
        let Some(source) = names.get(&(e.kind_index(), e.name())) else { continue };
        for (path, name) in part_references(*source) {
            // A user can change the object type, shorten a list or repoint a slot.
            if restored.contains(&name) && empty(e, &path) {
                path.set(e, Value::String(name))?;
                count += 1;
            }
        }
    }
    Ok(count)
}

fn unlink<E: Entry>(current: &mut Param<E>, removed: &Set) -> Result<usize> {
    let mut count = 0;
    for entry in &mut current.entries {
        for (path, name) in part_references(entry) {
            if removed.contains(&name.to_lowercase()) {
                path.set(entry, Value::Null)?;
                count += 1;
            }
        }
    }
    Ok(count)
}

pub struct Cleanup {
    pub active: Set,
    all: Set,
}
impl Cleanup {
    pub(super) fn owns(&self, model: &str) -> bool {
        let key = model.to_ascii_lowercase();
        self.all.contains(&key) || self.active.contains(&key)
    }

    pub fn new(
        request: &PortRequest,
        pair: PortPair,
        manifest: &Manifest,
        pieces: &Built,
        collisions: &Summary,
        assets: &Names,
    ) -> Self {
        let active: Set = pieces
            .numbers
            .values()
            .map(|n| format!("m{n}"))
            .chain(collisions.numbers.values().map(|n| format!("h{n}")))
            .chain(assets.values().map(|v| v.to_ascii_lowercase()))
            .collect();
        let mut all = active.clone();
        let prefix = format!("{}|", request.target_map).to_ascii_lowercase();
        let asset_prefix = if matches!(pair.route, Route::Ds3 | Route::Sdt) {
            "asset|".to_string()
        } else {
            format!("{}{}-asset|", pair.source, pair.target).to_ascii_lowercase()
        };
        for (key, value) in &manifest.models {
            if key.starts_with(&prefix) {
                if let Some(c @ ('m' | 'h')) = key.rsplit('|').next().and_then(|name| name.chars().next()) {
                    all.insert(format!("{c}{value}"));
                }
            } else if key.starts_with(&asset_prefix) {
                all.insert(value.to_ascii_lowercase());
            }
        }
        Self { active, all }
    }

    pub fn run(
        &self,
        request: &PortRequest,
        manifest: &mut Manifest,
        stage: &mut Stage,
        current: &mut MapFile,
        vanilla: &MapFile,
    ) -> Result<()> {
        macro_rules! clean {
            ($msb:expr,$original:expr) => {
                self.entries(
                    request,
                    manifest,
                    stage,
                    (&mut $msb.parts, &$original.parts),
                    (&mut $msb.models, &$original.models),
                    (&mut $msb.events, &$original.events),
                    (&mut $msb.regions, &$original.regions),
                )
            };
        }
        match (current, vanilla) {
            (MapFile::ER(a), MapFile::ER(b)) => clean!(a, b),
            (MapFile::NR(a), MapFile::NR(b)) => clean!(a, b),
            _ => Err(AppError::invalid("Unsupported port target or mismatched original map.")),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn entries<P: RestorablePart, M: Entry, E: Entry, R: Entry>(
        &self,
        request: &PortRequest,
        manifest: &mut Manifest,
        stage: &mut Stage,
        (parts, old_parts): Lists<'_, P>,
        (models, old_models): Lists<'_, M>,
        (events, old_events): Lists<'_, E>,
        (regions, old_regions): Lists<'_, R>,
    ) -> Result<()> {
        let target = &request.target_map;
        let vanilla: BTreeSet<_> = old_parts.entries.iter().map(Entry::name).collect();
        let ported = |p: &P| p.model_name().is_some_and(|name| self.all.contains(&name.to_ascii_lowercase()));
        let clears =
            |p: &P| request.clear_target && p.kind().name != "Player" && vanilla.contains(p.name()) && !ported(p);
        let cleared: Set = parts.entries.iter().filter(|p| clears(p)).map(|p| p.name().to_owned()).collect();
        let mut removed: Set = cleared.iter().map(|name| name.to_lowercase()).collect();
        if !cleared.is_empty() {
            check_clear(parts, old_parts, &cleared, &removed, |part| Ok(clears(part)), P::matches_original)?;
            check_clear(events, old_events, &cleared, &removed, |event| places_removed(event, &removed), E::eq)?;
            check_clear(regions, old_regions, &cleared, &removed, |_| Ok(false), R::eq)?;
        }
        let mut previous = 0;
        parts.entries.retain(|part| {
            if part.kind().name == "Player" {
                return true;
            }
            if ported(part) {
                previous += 1;
                removed.insert(part.name().to_lowercase());
            } else if !clears(part) {
                return true;
            }
            false
        });
        models.entries.retain(|m| !self.all.contains(&m.name().to_ascii_lowercase()));
        if previous > 0 {
            stage.notes.push(format!("Removed {previous} placements from earlier ports."));
        }
        if request.clear_target {
            stage.notes.push(format!(
                "Cleared {} vanilla parts, preserving player starts and project additions.",
                cleared.len()
            ));
        } else {
            let mut names = |kind: &str| {
                manifest
                    .cleared
                    .remove(&format!("{target}|{kind}").to_ascii_lowercase())
                    .unwrap_or_default()
                    .into_iter()
                    .collect::<Set>()
            };
            let added = restore((parts, old_parts), &names("parts"));
            let restored: Set = added.iter().map(|p| p.name().to_owned()).collect();
            let required: Set = added.iter().filter_map(Entry::model_name).map(str::to_owned).collect();
            restore((models, old_models), &required);
            let added_events = restore((events, old_events), &names("events")).len();
            let refs = relink((parts, old_parts), &restored)?
                + relink((events, old_events), &restored)?
                + relink((regions, old_regions), &restored)?;
            if !added.is_empty() || added_events > 0 {
                stage.notes.push(format!(
                    "Restored {} vanilla parts, {added_events} events and {refs} references from an earlier clear.",
                    added.len()
                ));
            }
        }
        let mut dropped = Vec::new();
        if !removed.is_empty() {
            let mut keep = Vec::new();
            for event in events.entries.drain(..) {
                if places_removed(&event, &removed)? {
                    dropped.push(event.name().to_owned());
                } else {
                    keep.push(event);
                }
            }
            events.entries = keep;
            let refs = unlink(parts, &removed)? + unlink(regions, &removed)? + unlink(events, &removed)?;
            stage
                .notes
                .push(format!("Removed {} events placing removed parts and cleared {refs} references.", dropped.len()));
        }
        if request.clear_target {
            let initial: BTreeSet<_> = old_events.entries.iter().map(Entry::name).collect();
            manifest.record(target, "parts", cleared);
            manifest.record(target, "events", dropped.into_iter().filter(|n| initial.contains(n.as_str())));
        }
        Ok(())
    }

    pub fn check<'a>(&self, placements: impl Iterator<Item = &'a str>) -> Result<()> {
        for name in placements {
            let key = name.to_ascii_lowercase();
            if self.all.contains(&key) && !self.active.contains(&key) {
                return Err(AppError::invalid(format!("Part still references the removed port model {name}.")));
            }
        }
        Ok(())
    }
}
