//! Snapshots and publication. File and map work happens on a worker. The final
//! add and name allocation share the map lock with the stale-target check.
use super::{
    codec::Prefab,
    storage::{self, Snapshot},
    *,
};
use ed_map::{
    actions::{add, combine_entries, make_entries_unique, prefix_entries, IdOptions},
    session::{EntityData, NewEntity},
};
use sb_contract::{Description, TaskContext};
use sb_fields::Value;
use sb_io::Vector3;
use sb_maps::read::{set_entity_id, MapEntry, MapFile};
use sb_settings::Settings;
use std::sync::Arc;

#[derive(Deserialize, TS)]
pub(super) struct Export {
    selection: Pick,
    name: String,
    tags: String,
}

fn clear_groups(entry: &mut dyn MapEntry) -> Result<()> {
    // Unlike the duplicate action, Prefab.Load clears the array to zero
    // even for signed part groups. Nightreign keeps it on EntityData.
    for path in ["EntityGroupIDs", "EntityData.EntityGroupIDs"] {
        let Ok(Value::Array(mut groups)) = sb_fields::get(entry, path) else { continue };
        for value in &mut groups {
            match value {
                Value::I32(i) => *i = 0,
                Value::U32(i) => *i = 0,
                _ => return Err(AppError::invalid("Unknown group ID layout")),
            }
        }
        sb_fields::set(entry, path, Value::Array(groups))?;
        break;
    }
    Ok(())
}

fn writable(entry: &mut Arc<dyn MapEntry>) -> Result<&mut (dyn MapEntry + 'static)> {
    if Arc::get_mut(entry).is_none() {
        *entry = entry.copy_entry();
    }
    Arc::get_mut(entry).ok_or_else(stale)
}

fn export_map(
    game: ProjectType,
    source: &str,
    entries: Vec<(DocId, Arc<dyn MapEntry>)>,
    ids: bool,
    groups: bool,
) -> Result<MapFile> {
    let mut file = MapFile::new(game)?;
    for mut entry in combine_entries(entries)? {
        if !ids {
            set_entity_id(writable(&mut entry)?, 0);
        }
        if !groups {
            clear_groups(writable(&mut entry)?)?;
        }
        file.add_entry(entry.as_ref())?;
    }
    file.rebuild_models(source);
    Ok(file)
}

pub(super) fn export(cx: TaskContext, req: Export) -> Result<usize> {
    let dest = storage::destination(&req.name)?;
    let pick = req.selection;
    let source = pick.sources.first().ok_or_else(|| AppError::invalid("Select at least one part, event or region"))?;
    let (game, files, entries, ids, groups) = cx.read(|p| {
        let current = view(p, pick.view)?;
        if current.selection != pick {
            return Err(stale());
        }
        let session = p.parts.get::<MapSession>()?;
        let entries = pick
            .objects
            .iter()
            .map(|&id| match session.entity(id)?.data() {
                EntityData::Entry(e) => Ok((session.map_of(id)?.id(), e.clone())),
                _ => Err(stale()),
            })
            .collect::<Result<Vec<_>>>()?;
        let settings = p.shared.get::<Settings>();
        Ok((
            current.game,
            storage::files(p)?,
            entries,
            settings.map_editor.Prefab_IncludeEntityID,
            settings.map_editor.Prefab_IncludeEntityGroupIDs,
        ))
    })?;
    cx.check()?;
    let map = export_map(game, &source.name, entries, ids, groups)?;
    let data = Prefab::from_map(game, req.name, &req.tags, &map)?.write()?;
    files.check_unlinked(&dest)?;
    let output = files.stage_new(&dest, &data)?;
    cx.check()?;
    files.check_unlinked(&dest)?;
    cx.read(|p| {
        if view(p, pick.view)?.selection != pick {
            return Err(stale());
        }
        output.commit()?;
        Ok(pick.objects.len())
    })
}

#[derive(Deserialize, TS)]
pub(super) struct Import {
    view: u32,
    instance: u32,
    target: MapTarget,
    stamp: Snapshot,
}

#[derive(Serialize, TS)]
pub(super) struct Imported {
    added: usize,
    renamed: usize,
}

fn move_to(entries: &mut [Arc<dyn MapEntry>], point: Vector3) -> Result<()> {
    // Prefab.CreateImportAction divides by every entity, including the events.
    let position = |e: &dyn MapEntry| match sb_fields::get(e, "Position") {
        Ok(Value::Vector3(v)) => Some(v),
        _ => None,
    };
    let mut center = Vector3::ZERO;
    for entry in entries.iter() {
        if matches!(EntityKind::of(entry.as_ref()), Some(EntityKind::Part | EntityKind::Region)) {
            center += position(entry.as_ref()).unwrap_or(Vector3::ZERO);
        }
    }
    let delta = point - center / entries.len() as f32;
    for entry in entries {
        if let Some(at) = position(entry.as_ref()) {
            let v = at + delta;
            if ![v.x, v.y, v.z].into_iter().all(f32::is_finite) {
                return Err(AppError::invalid("A prefab position is not finite"));
            }
            sb_fields::set(writable(entry)?, "Position", v.into())?;
        }
    }
    Ok(())
}

impl Import {
    fn validate(&self, p: &Project) -> Result<()> {
        let view = p.parts.get::<MapViews>()?.get(self.view)?;
        let map = p.parts.get::<MapSession>()?.map(self.target.map)?;
        if view.instance() != self.instance || map.view() != self.view || map.name() != self.target.name {
            return Err(stale());
        }
        p.check_version(self.target.map, self.target.version)
    }
}

pub(super) fn import(cx: TaskContext, req: Import) -> Result<Imported> {
    let (files, game, prefix, origin, ids) = cx.read(|p| {
        req.validate(p)?;
        let settings = p.shared.get::<Settings>();
        let cfg = &settings.map_editor;
        let prefix = cfg.Prefab_ApplyOverrideName.then(|| cfg.Prefab_OverrideName.clone());
        let origin = cfg.Prefab_PlaceAtPlacementOrb.then(|| crate::transfer::placement(p, req.view)).transpose()?;
        Ok((storage::files(p)?, game(p)?, prefix, origin, IdOptions::for_prefabs(&settings)))
    })?;
    let data = req.stamp.verify(&files)?;
    let prefab = Prefab::read(&data)?;
    let mut entries = prefab.entries(game)?;
    if entries.is_empty() {
        return Err(AppError::invalid("This prefab is empty"));
    }
    cx.check()?;
    if let Some(origin) = origin {
        move_to(&mut entries, origin)?;
    }
    prefix_entries(&mut entries, prefix.as_deref().unwrap_or(&prefab.prefab_name))?;
    cx.check()?;
    req.stamp.verify(&files)?;
    cx.edit(|p| {
        p.take_back()?;
        req.validate(p)?;
        let map = p.parts.get::<MapSession>()?.map(req.target.map)?;
        let renamed = make_entries_unique(&mut entries, map)?;
        let objects = entries
            .into_iter()
            .map(|entry| {
                let kind = EntityKind::of(entry.as_ref()).ok_or_else(stale)?;
                Ok(NewEntity { kind, data: EntityData::Entry(entry), children: Vec::new() })
            })
            .collect::<Result<Vec<_>>>()?;
        let added = add(p, req.target.map, objects, None, &ids)?.ok_or_else(stale)?;
        added.step.described(Description::new(format!("Import prefab {}", prefab.prefab_name))).run(p)?;
        Ok(Imported { added: added.objects.len(), renamed })
    })
}
