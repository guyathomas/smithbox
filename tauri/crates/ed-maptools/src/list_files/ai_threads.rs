//! The tool AI Thread Info of Armored Core VI (`AiThreadInfoTool`, `AiThreadInfoBuilder`): which worker runs the AI of each
//! enemy of a mission.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use ed_map::session::{EntityKind, OpenMap, ViewData};
use sb_contract::list::{ListContent, ListRow, ListSelection, ListSource};
use sb_contract::{AppError, Project, Registry, Result};
use sb_io::SoulsFile;
use sb_mapfiles::aith::{Aith, Entry};
use sb_maps::read::map_alias;
use sb_project::project_model::{FileData, FileKind, ProjectModel};
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::store::{self, all, find, is_unsaved, opened, ListFile, Opened};
use super::{contains, is_map_name, loaded_map, refused, row_name, words};
use crate::query::scope::OfView;

const FOLDER: &str = "/map/aithreadinfo";
/// The bits that a row has for it.
const MAX_INDEX: u32 = 0xF_FFFF;

pub(super) fn register(r: &mut Registry) {
    r.list("map/ai-threads/missions", Arc::new(Missions));
    r.list("map/ai-threads/entries", Arc::new(Entries));
    r.query("map/ai-threads/state", |project, args: OfView| state(project, args.view));
    r.query("map/ai-threads/block", |project, args: BlockOf| Ok(known_block(project, args.map.trim())));
    r.edit("map/ai-threads/add", add);
    r.edit("map/ai-threads/edit", edit);
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AiThreads {
    aith: Aith,
    /// Maps that have no rows yet.
    pending: Vec<MapRef>,
}

/// A map, and its place in the game's list of maps.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MapRef {
    map: String,
    block: u8,
}

impl ListFile for AiThreads {
    const TEXTS: &'static str = "MAP_AI_Thread_Info";

    fn read(_: &str, data: &[u8]) -> sb_io::Result<Self> {
        Ok(Self { aith: Aith::from_bytes(data)?, pending: Vec::new() })
    }

    fn write(&self) -> sb_io::Result<Vec<u8>> {
        self.aith.to_bytes()
    }
}

impl AiThreads {
    /// In the order of the file, then those without rows.
    fn maps(&self) -> Vec<MapRef> {
        let of_rows =
            self.aith.entries.iter().map(|entry| MapRef { map: entry.map_name(), block: entry.block_index() });
        let mut known = HashSet::new();
        of_rows.chain(self.pending.iter().cloned()).filter(|map| known.insert(map.map.clone())).collect()
    }
}

/// A row for each enemy of the maps, which are given by name, place and number of enemies.
pub fn make_threads<'a>(maps: impl IntoIterator<Item = (&'a str, u8, usize)>) -> Vec<Entry> {
    let mut entries = Vec::new();
    for (map, block, count) in maps {
        let part = |at: usize| map.get(1 + at * 3..3 + at * 3).and_then(|part| part.parse().ok()).unwrap_or(0);
        let of_map = Entry { map_aa: part(0), map_bb: part(1), map_cc: part(2), map_dd: part(3), ..Entry::default() };
        entries.extend((0..count as u32).map(|index| {
            let mut entry = of_map;
            entry.set_index(index);
            entry.set_block_index(block);
            entry
        }));
    }
    share_out(&mut entries);
    entries
}

/// Hands the workers out in turn.
fn share_out(entries: &mut [Entry]) {
    for (at, entry) in entries.iter_mut().enumerate() {
        entry.slot5 = (at % 5) as u8;
        entry.slot6 = (at % 6) as u8;
        entry.slot12 = (at % 12) as u8;
    }
}

fn enemies(map: &OpenMap) -> Vec<u32> {
    let parts = map.of_kind(EntityKind::Part).map(|(id, _)| id);
    parts.filter(|id| map.type_name(*id).is_ok_and(|class| class == "Enemy")).collect()
}

/// The files by the number of their mission, also those that can't be read.
fn missions(project: &Project) -> Result<BTreeMap<i32, VfsPath>> {
    let files = project.parts.get::<ProjectModel>()?.locator.list(FileKind::AiThreadInfos);
    let mut missions = BTreeMap::new();
    for file in files {
        if let Ok(mission) = file.name.parse() {
            missions.entry(mission).or_insert_with(|| file.path.clone());
        }
    }
    Ok(missions)
}

/// What the game knows a map by, if a file of the project has the map.
fn known_block(project: &Project, map: &str) -> Option<u8> {
    let files = all::<AiThreads>(project).filter_map(|(_, file)| file.ok());
    files.flat_map(|file| file.now.maps()).find(|known| known.map == map).map(|known| known.block)
}

fn mission_name(project: &Project, mission: i32) -> String {
    row_name(project, "MissionParam", mission).ok().flatten().unwrap_or_default()
}

#[derive(Default)]
struct Picked(Option<i32>);

/// The one that the user picked, or else the first.
fn picked<'a>(
    project: &Project,
    view: u32,
    missions: &'a BTreeMap<i32, VfsPath>,
) -> Result<Option<(i32, &'a VfsPath)>> {
    let picked = ViewData::get::<Picked>(project, view)?.and_then(|picked| picked.0);
    let mission = picked.and_then(|mission| missions.get_key_value(&mission)).or_else(|| missions.first_key_value());
    Ok(mission.map(|(mission, path)| (*mission, path)))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "MapBlockOf")]
pub struct BlockOf {
    pub map: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapAiThreadsState")]
pub struct ThreadsState {
    pub mission: i32,
    pub path: String,
    /// Whether any file has changes.
    pub unsaved: bool,
    /// Why this one couldn't be read.
    pub error: Option<String>,
    pub rows: usize,
    pub maps: Vec<ThreadsMap>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapAiThreadsMap")]
pub struct ThreadsMap {
    pub map: String,
    pub alias: String,
    pub block: u8,
    pub rows: usize,
    /// Null while the map isn't loaded.
    pub enemies: Option<ThreadsEnemies>,
}

/// Files of the game leave some enemies out and have some rows too many as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapAiThreadsEnemies")]
pub struct ThreadsEnemies {
    pub count: usize,
    /// Enemies without a row.
    pub missing: usize,
    /// Rows for an enemy after the last one.
    pub past: usize,
}

fn state(project: &Project, view: u32) -> Result<Option<ThreadsState>> {
    let missions = missions(project)?;
    let Some((mission, path)) = picked(project, view, &missions)? else { return Ok(None) };
    let model = project.parts.get::<ProjectModel>()?;
    let file = find::<AiThreads>(project, path);
    let error = file.as_ref().and_then(|file| file.as_ref().err()).map(ToString::to_string);
    let threads = file.and_then(Result::ok).map(|file| &*file.now);
    let entries = threads.map_or(&[][..], |threads| &threads.aith.entries);
    let of_map = |MapRef { map, block }: MapRef| {
        let indices: Vec<_> = entries.iter().filter(|entry| entry.map_name() == map).map(Entry::index).collect();
        let enemies = loaded_map(project, view, &map)?.map(|open| {
            let count = enemies(open).len();
            let known: HashSet<usize> = indices.iter().map(|index| *index as usize).collect();
            let missing = (0..count).filter(|index| !known.contains(index)).count();
            ThreadsEnemies { count, missing, past: known.iter().filter(|index| **index >= count).count() }
        });
        Ok(ThreadsMap { alias: map_alias(model, &map).to_owned(), block, rows: indices.len(), enemies, map })
    };
    let maps = threads.map(AiThreads::maps).unwrap_or_default().into_iter().map(of_map).collect::<Result<_>>()?;
    let unsaved = missions.values().any(|path| is_unsaved::<AiThreads>(project, path));
    Ok(Some(ThreadsState { mission, path: path.to_string(), unsaved, error, rows: entries.len(), maps }))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AddMapAiThreads")]
pub struct AddMission {
    pub view: u32,
    pub mission: String,
}

/// An empty file for a mission that has none. It is written with the next save.
fn add(project: &mut Project, args: AddMission) -> Result<()> {
    let mission: Option<i32> = args.mission.trim().parse().ok().filter(|mission| (0..=9999).contains(mission));
    let mission = mission.ok_or_else(|| refused(project, "MAPLST_Not_A_Mission", &[]))?;
    let name = format!("{mission:04}");
    if missions(project)?.contains_key(&mission) {
        return Err(refused(project, "MAPLST_Mission_Exists", &[&name]));
    }
    let path = VfsPath::new(&format!("{FOLDER}/{name}.aith.dcx"))?;
    store::add(project, path.clone(), AiThreads::default(), None)?;
    let new = FileData { path, name, extension: "aith".into(), archive: "".into(), is_added: true };
    project.parts.get_mut::<ProjectModel>()?.locator.add(vec![new.into()]);
    ViewData::get_or_default::<Picked>(project, args.view)?.0 = Some(mission);
    ed_map::page::tell_all(project);
    Ok(())
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EditMapAiThreads")]
pub struct EditThreads {
    pub view: u32,
    pub path: String,
    pub edit: ThreadsEdit,
}

/// Rows are counted from 0.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "MapAiThreadsEdit")]
pub enum ThreadsEdit {
    /// `block` is only for a map that no file of the project has.
    AddMap {
        map: String,
        block: u8,
    },
    RemoveMap {
        map: String,
    },
    /// Rows for the enemies of the maps, which have to be loaded.
    Generate,
    ShareOut,
    Index {
        row: usize,
        index: u32,
    },
    Slot {
        row: usize,
        of: Slots,
        slot: u8,
    },
}

/// How many workers there are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "MapAiThreadsSlots")]
pub enum Slots {
    Five,
    Six,
    Twelve,
}

fn edit(project: &mut Project, EditThreads { view, path, edit }: EditThreads) -> Result<()> {
    let path = VfsPath::new(&path)?;
    let maps = opened::<AiThreads>(project, &path)?.now.maps();
    let mut counts = Vec::new();
    let edit = match edit {
        ThreadsEdit::AddMap { map, block } => {
            let map = map.trim().to_owned();
            if !is_map_name(&map) {
                return Err(refused(project, "MAPLST_Not_A_Map", &[]));
            }
            if maps.iter().any(|known| known.map == map) {
                return Err(refused(project, "MAPLST_Has_Map", &[&map]));
            }
            ThreadsEdit::AddMap { block: known_block(project, &map).unwrap_or(block), map }
        }
        ThreadsEdit::Generate => {
            for map in maps {
                let open = loaded_map(project, view, &map.map)?;
                let count = open.map(|open| enemies(open).len());
                counts.push((count.ok_or_else(|| refused(project, "MAPLST_Not_Loaded", &[&map.map]))?, map));
            }
            edit
        }
        edit => edit,
    };
    let name = words(project, "MAPLST_Edit_Threads", &[&path.file_name()]);
    let gone = || AppError::not_found("The row is gone");
    store::edit(project, view, &path, name, |threads: &mut AiThreads| {
        match edit {
            ThreadsEdit::AddMap { map, block } => threads.pending.push(MapRef { map, block }),
            ThreadsEdit::RemoveMap { map } => {
                threads.aith.entries.retain(|entry| entry.map_name() != map);
                threads.pending.retain(|pending| pending.map != map);
            }
            ThreadsEdit::Generate => {
                threads.aith.entries =
                    make_threads(counts.iter().map(|(count, of)| (of.map.as_str(), of.block, *count)));
                threads.pending.clear();
            }
            ThreadsEdit::ShareOut => share_out(&mut threads.aith.entries),
            ThreadsEdit::Index { row, index } => {
                threads.aith.entries.get_mut(row).ok_or_else(gone)?.set_index(index.min(MAX_INDEX));
            }
            ThreadsEdit::Slot { row, of, slot } => {
                let entry = threads.aith.entries.get_mut(row).ok_or_else(gone)?;
                match of {
                    Slots::Five => entry.slot5 = slot.min(4),
                    Slots::Six => entry.slot6 = slot.min(5),
                    Slots::Twelve => entry.slot12 = slot.min(11),
                }
            }
        }
        Ok(())
    })
}

fn parsed<T: serde::de::DeserializeOwned>(args: &Json) -> Result<T> {
    serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))
}

/// `map/ai-threads/missions`, with the number of the mission as id. A click picks one.
struct Missions;

#[derive(Debug, Clone, Deserialize)]
struct MissionsArgs {
    view: u32,
    search: String,
}

impl ListSource for Missions {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: MissionsArgs = parsed(args)?;
        let is_shown = |mission: &i32| {
            contains(&format!("{mission:04}"), &args.search) || contains(&mission_name(project, *mission), &args.search)
        };
        let missions = missions(project)?.into_keys().filter(is_shown);
        Ok(ListContent { rows: missions.filter_map(|mission| mission.try_into().ok()).collect(), docs: Vec::new() })
    }

    /// The number, the name, `*` when it is unsaved, and `unreadable`.
    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: MissionsArgs = parsed(args)?;
        let missions = missions(project)?;
        let picked = picked(project, args.view, &missions)?.map(|(mission, _)| mission);
        let row = |id: &u32| {
            let mission = i32::try_from(*id).ok();
            let Some((mission, path)) = mission.and_then(|mission| missions.get_key_value(&mission)) else {
                return ListRow::gone(*id);
            };
            let mark = if is_unsaved::<AiThreads>(project, path) { "*" } else { "" };
            let problem = if matches!(find::<AiThreads>(project, path), Some(Err(_))) { "unreadable" } else { "" };
            let cells = vec![format!("{mission:04}"), mission_name(project, *mission), mark.into(), problem.into()];
            ListRow { selected: picked == Some(*mission), ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: MissionsArgs = parsed(args)?;
        let row = selection.active.or(selection.ids.first().copied());
        ViewData::get_or_default::<Picked>(project, args.view)?.0 = row.and_then(|row| row.try_into().ok());
        ed_map::page::tell(project, args.view);
        Ok(())
    }
}

/// `map/ai-threads/entries`: the rows of a file.
struct Entries;

#[derive(Debug, Clone, Deserialize)]
struct EntriesArgs {
    view: u32,
    path: Option<String>,
}

fn file<'a>(project: &'a Project, args: &EntriesArgs) -> Result<Option<&'a Opened<AiThreads>>> {
    let Some(path) = &args.path else { return Ok(None) };
    Ok(find::<AiThreads>(project, &VfsPath::new(path)?).and_then(Result::ok))
}

impl ListSource for Entries {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let Some(file) = file(project, &parsed(args)?)? else {
            return Ok(ListContent { rows: Vec::new(), docs: Vec::new() });
        };
        Ok(ListContent { rows: (0..file.now.aith.entries.len() as u32).collect(), docs: vec![file.doc] })
    }

    /// The map, the index and the three slots; then the enemy and its number as an object, empty when the map has fewer.
    /// Without those two when the map isn't loaded.
    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: EntriesArgs = parsed(args)?;
        let Some(file) = file(project, &args)? else { return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect()) };
        let mut enemies_of = BTreeMap::new();
        let mut row = |id: &u32| {
            let Some(entry) = file.now.aith.entries.get(*id as usize) else { return Ok(ListRow::gone(*id)) };
            let name = entry.map_name();
            if !enemies_of.contains_key(&name) {
                let of_map = loaded_map(project, args.view, &name)?.map(|map| (map, enemies(map)));
                enemies_of.insert(name.clone(), of_map);
            }
            let index = entry.index();
            let numbers = [index, entry.slot5.into(), entry.slot6.into(), entry.slot12.into()];
            let mut cells: Vec<_> =
                [name.clone()].into_iter().chain(numbers.map(|number| number.to_string())).collect();
            if let Some(Some((map, enemies))) = enemies_of.get(&name) {
                cells.extend(match enemies.get(index as usize) {
                    Some(enemy) => [map.name_of(*enemy).into_owned(), enemy.to_string()],
                    None => [String::new(), String::new()],
                });
            }
            Ok(ListRow::new(*id, cells))
        };
        ids.iter().map(&mut row).collect()
    }
}
