//! Cleanup never trusts a previous scan or a name supplied by the page. Resolve
//! the selected high layer or compute the unused set again inside the edit.
use super::{
    data::{hkp, resolve, stale},
    session, write, Claim, Session,
};
use ed_map::{
    entities::Role,
    havok_banks::{prepare_removal, HavokFiles, Layer},
    session::{EntityKind, FileKind, MapSession, MapViews, OpenMap},
};
use sb_collision::{naming::Naming, world::reader::normalize_name};
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_fields::Value;
use sb_project::project_model::{containers_game, ProjectModel};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use ts_rs::TS;

#[derive(Deserialize, TS)]
pub struct Scan {
    view: u32,
    map: Option<u32>,
}

#[derive(Serialize, TS)]
pub struct Inventory {
    unused: Vec<String>,
    high: Option<High>,
}

#[derive(Serialize, TS)]
pub struct High {
    map: u32,
    object: u32,
    part: String,
    model: String,
    file: Option<String>,
    shared: Vec<String>,
    pending: bool,
}

fn id(model: &str) -> Option<&str> {
    let number = model.strip_prefix(['h', 'H'])?;
    (number.len() == 6 && number.bytes().all(|b| b.is_ascii_digit())).then_some(number)
}

fn file_id<'a>(map: &str, name: &'a str) -> Option<&'a str> {
    let key = map.strip_prefix('m')?;
    if key.len() != 11 || !key.bytes().enumerate().all(|(i, b)| if i % 3 == 2 { b == b'_' } else { b.is_ascii_digit() })
    {
        return None;
    }
    let name = name.strip_prefix(['h', 'H', 'l', 'L', 'f', 'F'])?;
    let rest = name.strip_prefix(key)?.strip_prefix('_')?;
    let (id, ext) = rest.split_at_checked(6)?;
    (ext.eq_ignore_ascii_case(".hkx.dcx") && id.bytes().all(|b| b.is_ascii_digit())).then_some(id)
}

fn model_of(map: &OpenMap, object: u32) -> Option<String> {
    let Value::String(model) = map.value(object, "ModelName").ok()? else { return None };
    Some(model)
}

fn pending(project: &Project, view: u32, map: DocId, name: &str) -> bool {
    session(project, view)
        .is_some_and(|s| s.work.files.iter().any(|f| f.map == map && f.name.eq_ignore_ascii_case(name) && f.dirty()))
}

fn high(project: &Project, view: u32) -> Result<Option<High>> {
    let selection = project.parts.get::<MapViews>()?.get(view)?;
    let maps = project.parts.get::<MapSession>()?;
    let mut parts = selection.objects().iter().filter_map(|&id| {
        let map = maps.map_of(id).ok()?;
        (map.entity(id).ok()?.role() == Some(Role::Collision)).then_some((map, id))
    });
    let Some((map, object)) = parts.next() else { return Ok(None) };
    if parts.next().is_some() {
        return Ok(None);
    }
    let Some(model) = model_of(map, object) else { return Ok(None) };
    let game = project.parts.get::<ProjectModel>()?;
    let files = project.parts.get::<HavokFiles>()?;
    let naming = Naming::new(containers_game(game.descriptor.project_type)?);
    let names = files.of(map.id(), FileKind::Collision).map(|f| (normalize_name(f.name()), f.name())).collect();
    let file = resolve(game, naming, map.name(), &model, Layer::High, &names).map(str::to_owned);
    let shared = map
        .of_kind(EntityKind::Part)
        .filter(|(i, e)| {
            *i != object
                && e.role() == Some(Role::Collision)
                && model_of(map, *i).is_some_and(|s| s.eq_ignore_ascii_case(&model))
        })
        .map(|(i, _)| map.name_of(i).into_owned())
        .collect();
    let pending = file.as_ref().is_some_and(|name| pending(project, view, map.id(), name));
    Ok(Some(High { map: map.id().0, object, part: map.name_of(object).into_owned(), model, file, shared, pending }))
}

fn unused(project: &Project, view: u32, map: DocId) -> Result<Vec<String>> {
    let map = project.parts.get::<MapSession>()?.map(map)?;
    if map.view() != view {
        return Err(stale());
    }
    if hkp(project.parts.get::<ProjectModel>()?.descriptor.project_type) {
        return Ok(vec![]);
    }
    // Every MSB part counts, including disabled parts and connections.
    let used: HashSet<_> = map.objects().iter().filter_map(|&i| id(&model_of(map, i)?).map(str::to_owned)).collect();
    let mut files = project
        .parts
        .get::<HavokFiles>()?
        .of(map.id(), FileKind::Collision)
        .filter_map(|f| {
            let key = file_id(map.name(), f.name())?;
            (!used.contains(key) && !pending(project, view, map.id(), f.name())).then(|| f.name().to_owned())
        })
        .collect::<Vec<_>>();
    files.sort_by_cached_key(|name| name.to_ascii_lowercase());
    files.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    Ok(files)
}

pub fn scan(project: &Project, args: Scan) -> Result<Inventory> {
    let high = high(project, args.view)?;
    let unused = if let Some(map) = args.map { unused(project, args.view, DocId(map))? } else { vec![] };
    Ok(Inventory { high, unused })
}

#[derive(Serialize, Deserialize, TS)]
pub struct Cleanup {
    pub map: u32,
    pub names: Vec<String>,
    pub selected: Option<u32>,
}

impl Cleanup {
    fn validate(&self, project: &Project, view: u32) -> Result<()> {
        let wanted: HashSet<_> = self.names.iter().collect();
        if wanted.is_empty() || wanted.len() != self.names.len() {
            return Err(AppError::invalid("Choose collision files to remove"));
        }
        if let Some(object) = self.selected {
            if matches!(
                project.parts.get::<ProjectModel>()?.descriptor.project_type,
                sb_contract::ProjectType::DES | sb_contract::ProjectType::DS1
            ) {
                return Err(AppError::refused("Loose game collision files cannot be removed"));
            }
            let picked = high(project, view)?.ok_or_else(stale)?;
            if picked.map != self.map
                || picked.object != object
                || picked.pending
                || self.names.len() != 1
                || picked.file.as_ref() != self.names.first()
            {
                return Err(stale());
            }
        } else {
            let candidates = unused(project, view, DocId(self.map))?;
            if !wanted.iter().all(|name| candidates.contains(*name)) {
                return Err(stale());
            }
        }
        Ok(())
    }

    pub fn apply(self, cx: &TaskContext, guard: Claim, next: &Session) -> Result<Vec<String>> {
        let view = guard.view;
        cx.read(|p| self.validate(p, view))?;
        let prepared = prepare_removal(cx, DocId(self.map), &self.names)?;
        let mut removed = Vec::new();
        write::save(cx, |project| {
            guard.check(project)?;
            next.work.stamp.verify(project)?;
            self.validate(project, view)?;
            let result = prepared.run(project)?;
            let Some(changed) = result.changes else {
                return Err(AppError::refused("The last template in each collision binder must remain"));
            };
            removed = result.removed;
            super::after_write(project, view, next, false);
            Ok(changed)
        })?;
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exact_names_from_the_active_map_are_cleanup_candidates() {
        let map = "m10_00_00_00";
        assert_eq!(file_id(map, "F10_00_00_00_123456.HKX.dcx"), Some("123456"));
        for name in [
            "h10_01_00_00_123456.hkx.dcx",
            "h10_00_00_00_00000.hkx.dcx",
            "h10_00_00_00_000000.hkx",
            "h10_00_00_00_000000.hkx.dcx.bak",
            "n10_00_00_00_123456.hkx.dcx",
        ] {
            assert_eq!(file_id(map, name), None);
        }
        assert_eq!(id("H000142"), Some("000142"));
        assert_eq!(id("h000142_0"), None);
    }
}
