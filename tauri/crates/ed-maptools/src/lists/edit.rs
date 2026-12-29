//! Edits swap immutable snapshots. Even multi-map generation is a single undo step.
use std::sync::Arc;

use ed_map::entities::Role;
use ed_map::session::{history, EntityKind, MapSession, MapViews, OpenMap};
use sb_assets::EnflEntry;
use sb_contract::{Action, AppError, ChangedIds, Changes, Description, DocId, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_io::encoding::{decode_shift_jis, encode_shift_jis};
use sb_project::vfs::VfsPath;
use serde::Deserialize;
use ts_rs::TS;

use super::{
    bank, closed, file,
    formats::{map_id, owner, ThreadMap},
    storage::source,
    Bank, Content, ListKind, Revision,
};

#[derive(Deserialize, TS)]
pub(super) struct EditList {
    view: u32,
    target: Revision,
    change: Change,
}

#[derive(Deserialize, TS)]
enum Change {
    Raw { value: String },
    AddLine { at: Option<u32>, value: String },
    Line { row: u32, path: String, comment: String },
    Enable { row: u32, enabled: bool },
    Remove { row: u32, map: Option<String> },
    Move { row: u32, to: u32, map: Option<String> },
    Duplicate { row: u32, map: Option<String> },
    AddMap { map: String, block: u8 },
    RemoveMap { map: String },
    Generate { map: Option<String> },
    AddToken { map: String, id: i32, at: Option<u32> },
    Token { map: String, row: u32, id: i32 },
    Assign,
    Thread { row: u32, index: u32, slots: [u8; 3] },
}

struct Step {
    doc: DocId,
    expected: Arc<Content>,
    next: Arc<Content>,
}

impl Action for Step {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        let file = project.parts.get_mut::<Bank>()?.0.get_mut(&self.doc).ok_or_else(closed)?;
        // A file may be shown in several map views with independent histories.
        if !Arc::ptr_eq(&self.expected, &file.content) {
            return Err(AppError::conflict("Undo the later edit in the other map view first"));
        }
        std::mem::swap(&mut file.content, &mut self.next);
        self.expected = file.content.clone();
        Ok(Changes { docs: vec![self.doc], ids: ChangedIds::All, reveal: None })
    }
    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.apply(project, false)
    }
    fn describe(&self) -> Description {
        Description::new("MAP_FileTool_Edit")
    }
}

fn commit(project: &mut Project, view: u32, target: Revision, next: Content) -> Result<()> {
    project.parts.get::<MapViews>()?.get(view)?;
    project.take_back()?;
    project.check_version(target.doc, target.version)?;
    let expected = file(project, target.doc)?.content.clone();
    if expected.as_ref() != &next {
        project.execute(history(view), Box::new(Step { doc: target.doc, expected, next: Arc::new(next) }))?;
    }
    Ok(())
}

fn missing() -> AppError {
    AppError::invalid("The selected row or map no longer exists")
}

fn shift<T: Clone>(list: &mut Vec<T>, change: &Change) -> Result<()> {
    match *change {
        Change::Remove { row, .. } if (row as usize) < list.len() => {
            list.remove(row as usize);
        }
        Change::Move { row, to, .. } if (row.max(to) as usize) < list.len() => {
            let item = list.remove(row as usize);
            list.insert(to as usize, item)
        }
        Change::Duplicate { row, .. } => {
            let item = list.get(row as usize).ok_or_else(missing)?.clone();
            list.insert(row as usize + 1, item)
        }
        _ => return Err(missing()),
    }
    Ok(())
}

fn encoded(value: &str) -> Result<()> {
    if value.contains('\0') || decode_shift_jis(&encode_shift_jis(value)) != value {
        return Err(AppError::invalid("Use text representable in Shift-JIS without NUL characters"));
    }
    Ok(())
}

pub(super) fn enemies(map: &OpenMap, tokens: bool) -> Result<Vec<(u32, i32)>> {
    let mut result = Vec::new();
    for role in [Role::Enemy, Role::DummyEnemy] {
        for (id, entity) in map.of_kind(EntityKind::Part) {
            if entity.role() != Some(role) {
                continue;
            }
            if !tokens {
                result.push((id, 0));
                continue;
            }
            let value = map
                .value(id, "PartsTokenParamID")?
                .as_integer()
                .and_then(|n| i32::try_from(n).ok())
                .ok_or_else(|| AppError::invalid("Invalid token ID on an enemy"))?;
            if value != -1 {
                result.push((id, value))
            }
        }
        if !tokens {
            break;
        }
    }
    Ok(result)
}

pub(super) fn edit(project: &mut Project, args: EditList) -> Result<()> {
    project.check_version(args.target.doc, args.target.version)?;
    let mut next = file(project, args.target.doc)?.content.as_ref().clone();
    let session = project.parts.get::<MapSession>()?;
    let loaded =
        |name: &str| session.find(name).ok_or_else(|| AppError::invalid(format!("Load {name} before generating")));
    use Change::*;
    match (&mut next, args.change) {
        (Content::Load(list), Raw { value }) => {
            encoded(&value)?;
            list.raw(&value)
        }
        (Content::Load(list), AddLine { at, value }) => {
            let at = at.map_or(list.lines.len(), |i| i as usize);
            if at > list.lines.len() || value.contains(['\r', '\n']) {
                return Err(missing());
            }
            encoded(&value)?;
            list.lines.insert(at, super::load::Line::parse(&value));
        }
        (Content::Load(list), Line { row, path, comment }) => {
            if path.contains(['\r', '\n', '#']) || comment.contains(['\r', '\n']) {
                return Err(AppError::invalid("Enter one path and a separate comment"));
            }
            encoded(&path)?;
            encoded(&comment)?;
            let line = list.lines.get_mut(row as usize).ok_or_else(missing)?;
            line.path = path;
            line.set_comment(&comment);
        }
        (Content::Load(list), Enable { row, enabled }) => {
            let line = list.lines.get_mut(row as usize).ok_or_else(missing)?;
            if enabled && line.disabled_path().is_none() {
                return Err(AppError::invalid("This comment is not a disabled path"));
            }
            line.set_enabled(enabled)
        }
        (Content::Load(list), change @ (Remove { .. } | Move { .. } | Duplicate { .. })) => {
            shift(&mut list.lines, &change)?
        }
        (Content::Entry { file: list, sources }, change @ Remove { row, .. }) => {
            sources.remove(list.strings.get(row as usize).ok_or_else(missing)?);
            shift(&mut list.strings, &change)?;
            shift(&mut list.struct2s, &change)?;
        }
        (Content::Tokens(t), AddMap { map, .. }) => {
            map_id(&map)?;
            let tokens = match session.find(&map) {
                Some(loaded) => enemies(loaded, true)?.into_iter().map(|(_, id)| id).collect(),
                None => Vec::new(),
            };
            if t.lists.insert(map, tokens).is_some() {
                return Err(AppError::invalid("Map already present"));
            }
        }
        (Content::Tokens(t), RemoveMap { map }) => {
            t.lists.remove(&map).ok_or_else(missing)?;
        }
        (Content::Tokens(t), AddToken { map, id, at }) => {
            let ids = t.lists.get_mut(&map).ok_or_else(missing)?;
            let at = at.map_or(ids.len(), |n| n as usize);
            if at > ids.len() {
                return Err(missing());
            }
            ids.insert(at, id)
        }
        (Content::Tokens(t), Token { map, row, id }) => {
            *t.lists.get_mut(&map).and_then(|v| v.get_mut(row as usize)).ok_or_else(missing)? = id;
        }
        (
            Content::Tokens(t),
            ref change @ (Remove { map: Some(ref name), .. }
            | Move { map: Some(ref name), .. }
            | Duplicate { map: Some(ref name), .. }),
        ) => shift(t.lists.get_mut(name).ok_or_else(missing)?, change)?,
        (Content::Tokens(t), Generate { map: Some(map) }) => {
            *t.lists.get_mut(&map).ok_or_else(missing)? =
                enemies(loaded(&map)?, true)?.into_iter().map(|(_, id)| id).collect();
        }
        (Content::Threads(t), AddMap { map, block }) => {
            map_id(&map)?;
            if t.maps.iter().any(|m| m.name == map) {
                return Err(AppError::invalid("Map already present"));
            }
            let known = bank(project).into_iter().flat_map(|b| b.0.values()).find_map(|f| {
                let Content::Threads(t) = f.content.as_ref() else { return None };
                t.maps.iter().find(|m| m.name == map).map(|m| m.block)
            });
            t.maps.push(ThreadMap { name: map, block: known.unwrap_or(block) });
        }
        (Content::Threads(t), RemoveMap { map }) => {
            let i = t.maps.iter().position(|m| m.name == map).ok_or_else(missing)?;
            t.maps.remove(i);
            t.data.entries.retain(|e| e.map_name() != map);
        }
        (Content::Threads(t), Generate { .. }) => t.generate(|map| Ok(enemies(loaded(map)?, false)?.len()))?,
        (Content::Threads(t), Assign) => t.assign(),
        (Content::Threads(t), Thread { row, index, slots: [a, b, c] }) => {
            if index > 0xfffff || a >= 5 || b >= 6 || c >= 12 {
                return Err(AppError::invalid("AI slot or enemy index out of range"));
            }
            let entry = t.data.entries.get_mut(row as usize).ok_or_else(missing)?;
            entry.set_index(index);
            [entry.slot5, entry.slot6, entry.slot12] = [a, b, c];
        }
        _ => return Err(AppError::invalid("This change is not supported for the selected file")),
    }
    commit(project, args.view, args.target, next)
}

#[derive(Deserialize, TS)]
pub(super) struct Import {
    view: u32,
    target: Revision,
    path: String,
    blank: bool,
}

/// The entry's opaque 64-bit value travels with the original spelling of its path.
/// Open lists are consulted as edited. Keep neither locks nor copies of all unopened files.
pub(super) fn import(cx: TaskContext, args: Import) -> Result<Option<String>> {
    let path = args.path.trim();
    if path.is_empty() || path.contains(['\0', '\r', '\n']) {
        return Err(AppError::invalid("Enter a file path"));
    }
    let (mut next, target, model, options, opened) = cx.read(|project| {
        project.check_version(args.target.doc, args.target.version)?;
        let f = file(project, args.target.doc)?;
        let (model, options) = source(project)?;
        let opened = bank(project)
            .into_iter()
            .flat_map(|b| b.0.values())
            .filter(|other| other.kind == ListKind::Entry && other.path != f.path)
            .map(|other| (other.path.clone(), Some(other.content.clone())))
            .collect::<Vec<_>>();
        Ok((f.content.as_ref().clone(), f.path.clone(), model, options, opened))
    })?;
    let Content::Entry { file: list, sources } = &mut next else {
        return Err(AppError::invalid("Select an entry file list"));
    };
    let query = path.to_lowercase();
    let matches = |s: &String| s.to_lowercase() == query;
    if list.strings.iter().any(matches) {
        return Err(AppError::invalid("Path already present in this list"));
    }
    let mut from = None;
    let (name, value) = if args.blank {
        (path.to_owned(), EnflEntry::default())
    } else {
        let mut candidates = opened;
        let game = model.descriptor.project_type;
        let own = owner(game, target.file_name().split('.').next().unwrap_or_default());
        let seen: std::collections::HashSet<_> = candidates.iter().map(|(p, _)| p.clone()).collect();
        for e in model.locator.list(ListKind::Entry.kind()) {
            if e.path != target && !seen.contains(&e.path) {
                candidates.push((e.path.clone(), None))
            }
        }
        candidates.sort_by_cached_key(|(p, c): &(VfsPath, _)| {
            let name = p.file_name().split('.').next().unwrap_or_default();
            (c.is_none(), own.is_none() || owner(game, name) != own, name.to_owned())
        });
        let mut found = None;
        for (i, (p, content)) in candidates.iter().enumerate() {
            if i % 64 == 0 {
                cx.progress(i, candidates.len())?
            }
            let other = if let Some(c) = content {
                c.clone()
            } else {
                let Ok(data) = model.files.fs().read(p) else { continue };
                let Ok((c, _)) = Content::read(ListKind::Entry, &data, &options) else { continue };
                Arc::new(c)
            };
            let Content::Entry { file: e, .. } = other.as_ref() else { continue };
            if let Some(i) = e.strings.iter().position(matches) {
                from = Some(p.file_name().to_owned());
                found = Some((e.strings[i].clone(), e.struct2s[i]));
                break;
            }
        }
        found.ok_or_else(|| {
            AppError::invalid("No list has that path. Choose Add with blank hash to insert it explicitly.")
        })?
    };
    sources.insert(name.clone(), from.clone());
    list.strings.push(name);
    list.struct2s.push(value);
    cx.check()?;
    cx.edit(|project| commit(project, args.view, args.target, next))?;
    Ok(from)
}
