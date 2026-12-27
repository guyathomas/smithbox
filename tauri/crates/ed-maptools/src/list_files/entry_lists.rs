//! The tab Entry File Lists (`EntryFileListTool`): what the game loads before the player enters a map.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use ed_map::session::{EntityKind, FileKind as MapFileKind, OpenMap, ViewData};
use sb_assets::{Enfl, EnflEntry};
use sb_contract::list::{ListContent, ListRow, ListSelection, ListSource};
use sb_contract::{AppError, Project, ProjectType, Registry, Result, TaskContext};
use sb_core::filter::{Candidate, Filter};
use sb_fields::Value;
use sb_io::SoulsFile;
use sb_maps::read::{entity_id, map_alias, map_names};
use sb_project::project_model::{FileData, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::store::{self, find, is_unsaved, opened, ListFile};
use super::{contains, loaded_map, refused, words};
use crate::query::scope::OfView;

pub(super) fn register(r: &mut Registry) {
    r.list("map/entry-lists", Arc::new(Lists));
    r.list("map/entry-lists/entries", Arc::new(Entries));
    r.query("map/entry-lists/state", |project, args: OfView| state(project, args.view));
    r.edit("map/entry-lists/copy", copy);
    r.task("map/entry-lists/add", |cx, args: AddEntry| add(&cx, args));
    r.edit("map/entry-lists/delete", delete);
}

#[derive(Clone, PartialEq)]
pub struct EntryList {
    enfl: Enfl,
    /// The paths whose hash is from another list, with its name.
    copied: BTreeMap<String, String>,
    /// The paths whose hash isn't known.
    blank: BTreeSet<String>,
}

impl ListFile for EntryList {
    const TEXTS: &'static str = "MAP_Entry_File_List";

    fn read(_: &str, data: &[u8]) -> sb_io::Result<Self> {
        Ok(Self { enfl: Enfl::from_bytes(data)?, copied: BTreeMap::new(), blank: BTreeSet::new() })
    }

    fn write(&self) -> sb_io::Result<Vec<u8>> {
        self.enfl.to_bytes()
    }
}

impl EntryList {
    fn position(&self, path: &str) -> Option<usize> {
        let path = path.to_uppercase();
        self.enfl.strings.iter().position(|known| known.to_uppercase() == path)
    }
}

/// What the name of a list says.
#[derive(Debug, Clone)]
struct Info {
    path: VfsPath,
    name: String,
    /// `e` for a place to spawn, `i` for one to invade.
    kind: char,
    id: Option<i64>,
    /// Only a map of the project.
    map: Option<String>,
}

impl Info {
    fn new(file: &FileEntry, game: ProjectType, maps: &HashSet<&str>) -> Self {
        let mut name = file.name.chars();
        let kind = name.next().unwrap_or(' ');
        // In Bloodborne something comes after it: e002102950_00
        let id = name.as_str().split('_').next().and_then(|digits| digits.parse::<i64>().ok());
        let map = id.and_then(|id| map_of_id(id, game)).filter(|map| maps.contains(map.as_str()));
        Self { path: file.path.clone(), name: file.name.clone(), kind, id, map }
    }
}

/// The map that an ID of an object is in, by its digits.
fn map_of_id(id: i64, game: ProjectType) -> Option<String> {
    use ProjectType::{BB, DS3, ER, NR, SDT};
    let two = |digits: i64| digits % 100;
    if id < 1_000_000 {
        return None;
    }
    Some(if matches!(game, DS3 | BB | SDT) {
        format!("m{:02}_{:02}_00_00", id / 100_000, id / 10_000 % 10)
    } else if id >= 1_000_000_000 {
        let area = match id / 100_000_000 {
            10 if matches!(game, ER | NR) => 60,
            20 if matches!(game, ER | NR) => 61,
            area => area,
        };
        format!("m{area:02}_{:02}_{:02}_00", two(id / 1_000_000), two(id / 10_000))
    } else {
        format!("m{:02}_{:02}_00_00", id / 1_000_000, two(id / 10_000))
    })
}

/// All lists in the order of their names.
fn infos(project: &Project) -> Result<Vec<Info>> {
    let model = project.parts.get::<ProjectModel>()?;
    let maps: HashSet<&str> = map_names(model).into_iter().collect();
    let game = model.descriptor.project_type;
    let files = model.locator.list(FileKind::EntryFileLists).iter();
    let mut infos: Vec<_> = files.map(|file| Info::new(file, game, &maps)).collect();
    infos.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(infos)
}

#[derive(Default)]
struct Picked(Option<VfsPath>);

/// The one that the user picked, or else the first.
fn picked<'a>(project: &Project, view: u32, infos: &'a [Info]) -> Result<Option<&'a Info>> {
    let picked = ViewData::get::<Picked>(project, view)?.and_then(|picked| picked.0.as_ref());
    Ok(infos.iter().find(|info| picked == Some(&info.path)).or(infos.first()))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapEntryListState")]
pub struct EntryListState {
    pub path: String,
    pub name: String,
    pub unsaved: bool,
    /// Why it couldn't be read.
    pub error: Option<String>,
    /// Null until it is open.
    pub count: Option<usize>,
    pub map: Option<String>,
    pub alias: String,
    /// What is known about whose list it is.
    pub owner: Vec<String>,
    /// The object, when its map is loaded.
    pub object: Option<u32>,
}

fn state(project: &Project, view: u32) -> Result<Option<EntryListState>> {
    let infos = infos(project)?;
    let Some(info) = picked(project, view, &infos)? else { return Ok(None) };
    let model = project.parts.get::<ProjectModel>()?;
    let file = find::<EntryList>(project, &info.path);
    let (owner, object) = owner(project, view, info)?;
    Ok(Some(EntryListState {
        path: info.path.to_string(),
        name: info.name.clone(),
        unsaved: is_unsaved::<EntryList>(project, &info.path),
        error: file.as_ref().and_then(|file| file.as_ref().err()).map(ToString::to_string),
        count: file.and_then(Result::ok).map(|file| file.now.enfl.strings.len()),
        map: info.map.clone(),
        alias: info.map.as_deref().map_or("", |map| map_alias(model, map)).to_owned(),
        owner,
        object,
    }))
}

/// The object whose ID the name has, or the point with its index (`DisplayOwner`).
fn owner(project: &Project, view: u32, info: &Info) -> Result<(Vec<String>, Option<u32>)> {
    let Some(id) = info.id else { return Ok((vec![words(project, "MAPLST_Owner_No_ID", &[])], None)) };
    let Some(name) = &info.map else { return Ok((vec![words(project, "MAPLST_Owner_No_Map", &[&id])], None)) };
    // Dark Souls III has no file with these points
    let has_regions = project.parts.get::<ProjectModel>()?.descriptor.project_type == ProjectType::DS3;
    let index = (id % 10_000) as usize;
    let mut lines = Vec::new();
    if info.kind == 'i' {
        if has_regions {
            lines.push(words(project, "MAPLST_Owner_Region", &[&index, name]));
            lines.push(words(project, "MAPLST_Owner_Region_Assumed", &[]));
        } else {
            lines.push(words(project, "MAPLST_Owner_Point", &[&index, name]));
        }
    } else if info.kind != 'e' {
        return Ok((lines, None));
    }
    let Some(map) = loaded_map(project, view, name)? else {
        lines.push(words(project, "MAPLST_Owner_Not_Loaded", &[name]));
        return Ok((lines, None));
    };
    let (line, object) = match info.kind {
        'e' => spawn_point(project, map, id),
        _ => invasion_point(project, map, index, has_regions),
    };
    lines.push(line);
    Ok((lines, object))
}

fn named(project: &Project, map: &OpenMap, object: u32) -> String {
    let class = map.type_name(object).map(|class| class.to_string()).unwrap_or_default();
    words(project, "MAPLST_Owner_Is", &[&map.name_of(object).into_owned(), &class])
}

fn spawn_point(project: &Project, map: &OpenMap, id: i64) -> (String, Option<u32>) {
    let has_id = |object: &&u32| map.fields(**object).and_then(entity_id) == Some(id);
    match map.objects().iter().find(has_id) {
        Some(object) => (named(project, map, *object), Some(*object)),
        None if id % 1000 == 999 => (words(project, "MAPLST_Owner_Default", &[]), None),
        None => (words(project, "MAPLST_Owner_No_Object", &[&map.name(), &id]), None),
    }
}

fn invasion_point(project: &Project, map: &OpenMap, index: usize, has_regions: bool) -> (String, Option<u32>) {
    let points: Vec<u32> = if has_regions {
        let is_point = |id: &u32| map.type_name(*id).is_ok_and(|class| class == "InvasionPoint");
        map.of_kind(EntityKind::Region).map(|(id, _)| id).filter(is_point).collect()
    } else if map.files().iter().any(|file| file.kind == MapFileKind::AIP) {
        map.of_kind(EntityKind::AutoInvadePoint).map(|(id, _)| id).collect()
    } else {
        return (words(project, "MAPLST_Owner_No_Points", &[]), None);
    };
    let Some(point) = points.get(index).copied() else {
        return (words(project, "MAPLST_Owner_Too_Few", &[&map.name(), &points.len(), &index]), None);
    };
    let line = match map.value(point, "Position") {
        Ok(Value::Vector3(at)) if !has_regions => {
            let [x, y, z] = [at.x, at.y, at.z].map(|value| format!("{value:.2}"));
            words(project, "MAPLST_Owner_At", &[&x, &y, &z])
        }
        _ => named(project, map, point),
    };
    (line, Some(point))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "CopyMapEntryList")]
pub struct CopyList {
    pub view: u32,
    pub path: String,
    pub name: String,
}

/// `e3002960`: what the game looks for.
fn is_list_name(name: &str) -> bool {
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let Some(number) = name.strip_prefix(['e', 'i']) else { return false };
    match number.split_once('_') {
        Some((id, more)) => is_number(id) && is_number(more),
        None => is_number(number),
    }
}

/// A new list with the entries of another one, which is written with the next save (`DuplicateList`).
fn copy(project: &mut Project, args: CopyList) -> Result<()> {
    let name = args.name.trim();
    if !is_list_name(name) {
        return Err(refused(project, "MAPLST_Not_A_List_Name", &[]));
    }
    let source = VfsPath::new(&args.path)?;
    let model = project.parts.get::<ProjectModel>()?;
    let file = model.locator.find(&source).ok_or_else(|| AppError::not_found("The list is gone"))?.clone();
    let folder = source.parent();
    // Some games have a folder for each map, with the first letters of the names in it
    let folder = match folder.file_name() {
        of_all if of_all.eq_ignore_ascii_case("entryfilelist") => folder,
        _ if name.len() >= 7 => folder.parent().join(&name[..7])?,
        _ => folder,
    };
    let end = source.file_name().strip_prefix(file.name.as_str()).unwrap_or(".entryfilelist");
    let path = folder.join(&format!("{name}{end}"))?;
    if model.locator.find(&path).is_some() {
        return Err(refused(project, "MAPLST_List_Exists", &[&name]));
    }
    let contents = (*opened::<EntryList>(project, &source)?.now).clone();
    let (extension, archive) = (file.extension.clone(), file.archive.clone());
    let new = FileData { path: path.clone(), name: name.to_owned(), extension, archive, is_added: true };
    store::add(project, path.clone(), contents, Some(&source))?;
    project.parts.get_mut::<ProjectModel>()?.locator.add(vec![new.into()]);
    ViewData::get_or_default::<Picked>(project, args.view)?.0 = Some(path);
    ed_map::page::tell_all(project);
    Ok(())
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AddMapEntry")]
pub struct AddEntry {
    pub view: u32,
    /// Of the list.
    pub path: String,
    pub entry: String,
    /// Without looking for its hash.
    pub blank: bool,
}

/// Nobody knows how the hash of a path is made, so it is taken from another list that has the path. Gives what to tell
/// the user.
fn add(cx: &TaskContext, args: AddEntry) -> Result<String> {
    let (list, entry) = (VfsPath::new(&args.path)?, args.entry.trim().to_owned());
    if entry.is_empty() {
        return Err(cx.read(|project| Ok(refused(project, "MAPLST_No_Entry", &[])))?);
    }
    let has_it = |project: &Project| Ok(opened::<EntryList>(project, &list)?.now.position(&entry).is_some());
    if cx.read(has_it)? {
        return Err(cx.read(|project| Ok(refused(project, "MAPLST_Has_Entry", &[&entry])))?);
    }
    let found = if args.blank { None } else { Some(find_hash(cx, &list, &entry)?) };
    cx.edit(|project| {
        if has_it(project)? {
            return Err(refused(project, "MAPLST_Has_Entry", &[&entry]));
        }
        let found = match found {
            Some(None) => return Err(refused(project, "MAPLST_No_Hash", &[&entry])),
            Some(found) => found,
            None => None,
        };
        let told = match &found {
            Some(found) => words(project, "MAPLST_Entry_Added", &[&found.entry, &found.list]),
            None => words(project, "MAPLST_Entry_Added_Blank", &[&entry]),
        };
        let name = words(project, "MAPLST_Edit_Entry_List", &[&list.file_name()]);
        store::edit(project, args.view, &list, name, |list: &mut EntryList| {
            let hash = found.as_ref().map_or(0, |found| found.hash);
            list.enfl.struct2s.push(EnflEntry { unk1: hash });
            match found {
                Some(found) => {
                    list.enfl.strings.push(found.entry.clone());
                    list.copied.insert(found.entry, found.list);
                }
                None => {
                    list.enfl.strings.push(entry.clone());
                    list.blank.insert(entry.clone());
                }
            }
            Ok(())
        })?;
        Ok(told)
    })
}

struct Hash {
    hash: i64,
    /// As the other list spells it.
    entry: String,
    /// Its name.
    list: String,
}

/// Looks in the open lists first, then in those of the same map.
fn find_hash(cx: &TaskContext, list: &VfsPath, entry: &str) -> Result<Option<Hash>> {
    let (model, mut others) = cx.read(|project| {
        let infos = infos(project)?;
        let map = infos.iter().find(|info| info.path == *list).and_then(|info| info.map.clone());
        let others = infos.into_iter().filter(|info| info.path != *list).map(|info| {
            let file = find::<EntryList>(project, &info.path).map(|file| file.ok().map(|file| file.now.clone()));
            let is_near = map.is_some() && info.map == map;
            ((file.is_none(), !is_near), info, file)
        });
        Ok((project.parts.get::<ProjectModel>()?.clone(), others.collect::<Vec<_>>()))
    })?;
    others.sort_by_key(|(order, ..)| *order);
    let count = others.len();
    for (done, (_, info, file)) in others.into_iter().enumerate() {
        cx.check()?;
        cx.progress(done, count)?;
        let file = match file {
            Some(file) => file,
            // Without a line in the log: nobody asked for this one
            None => store::read::<EntryList>(&model, &info.path).ok().map(|(file, _)| Arc::new(file)),
        };
        let found = file.as_ref().and_then(|file| Some((file, file.position(entry)?)));
        if let Some((file, at)) = found {
            let hash = file.enfl.struct2s.get(at).map_or(0, |entry| entry.unk1);
            return Ok(Some(Hash { hash, entry: file.enfl.strings[at].clone(), list: info.name }));
        }
    }
    Ok(None)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "DeleteMapEntry")]
pub struct DeleteEntry {
    pub view: u32,
    pub path: String,
    pub entry: usize,
}

fn delete(project: &mut Project, args: DeleteEntry) -> Result<()> {
    let path = VfsPath::new(&args.path)?;
    let name = words(project, "MAPLST_Edit_Entry_List", &[&path.file_name()]);
    store::edit(project, args.view, &path, name, |list: &mut EntryList| {
        if args.entry >= list.enfl.strings.len() {
            return Err(AppError::not_found("The entry is gone"));
        }
        let entry = list.enfl.strings.remove(args.entry);
        if args.entry < list.enfl.struct2s.len() {
            list.enfl.struct2s.remove(args.entry);
        }
        list.copied.remove(&entry);
        list.blank.remove(&entry);
        Ok(())
    })
}

fn parsed<T: serde::de::DeserializeOwned>(args: &Json) -> Result<T> {
    serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))
}

/// `map/entry-lists`: all lists by name. A click picks one.
struct Lists;

#[derive(Debug, Clone, Deserialize)]
struct ListsArgs {
    view: u32,
    search: String,
}

impl ListSource for Lists {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListsArgs = parsed(args)?;
        let is_shown = |info: &Info| {
            contains(&info.name, &args.search) || info.map.as_deref().is_some_and(|map| contains(map, &args.search))
        };
        let infos = infos(project)?;
        let rows = (0..).zip(&infos).filter(|(_, info)| is_shown(info)).map(|(id, _)| id).collect();
        Ok(ListContent { rows, docs: Vec::new() })
    }

    /// The name, the map, `*` when it is unsaved, and the path.
    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListsArgs = parsed(args)?;
        let infos = infos(project)?;
        let picked = picked(project, args.view, &infos)?.map(|info| &info.path);
        let row = |id: &u32| {
            let Some(info) = infos.get(*id as usize) else { return ListRow::gone(*id) };
            let mark = if is_unsaved::<EntryList>(project, &info.path) { "*" } else { "" };
            let map = info.map.clone().unwrap_or_default();
            let cells = vec![info.name.clone(), map, mark.to_owned(), info.path.to_string()];
            ListRow { selected: picked == Some(&info.path), ..ListRow::new(*id, cells) }
        };
        Ok(ids.iter().map(row).collect())
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListsArgs = parsed(args)?;
        let row = selection.active.or(selection.ids.first().copied());
        let path = row.and_then(|row| Some(infos(project).ok()?.get(row as usize)?.path.clone()));
        ViewData::get_or_default::<Picked>(project, args.view)?.0 = path;
        ed_map::page::tell(project, args.view);
        Ok(())
    }
}

/// `map/entry-lists/entries`: the paths of a list, with their place in it as id.
struct Entries;

#[derive(Debug, Clone, Deserialize)]
struct EntriesArgs {
    path: Option<String>,
    search: String,
    exact: bool,
}

fn list<'a>(project: &'a Project, args: &EntriesArgs) -> Result<Option<&'a EntryList>> {
    let Some(path) = &args.path else { return Ok(None) };
    let file = find::<EntryList>(project, &VfsPath::new(path)?).and_then(Result::ok);
    Ok(file.map(|file| &*file.now))
}

impl ListSource for Entries {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: EntriesArgs = parsed(args)?;
        let filter = (!args.search.is_empty()).then(|| Filter::parse(&args.search, args.exact));
        let is_shown = |entry: &str| filter.as_ref().is_none_or(|filter| filter.matches(&Candidate::new(entry)));
        let entries = list(project, &args)?.map_or(&[][..], |list| list.enfl.strings.as_slice());
        let rows = (0..).zip(entries).filter(|(_, entry)| is_shown(entry)).map(|(id, _)| id).collect();
        Ok(ListContent { rows, docs: super::docs::<EntryList>(project, args.path.as_deref())? })
    }

    /// The index, the path, the hash, the whole value, then `copied` or `blank`, and the list it was copied from.
    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: EntriesArgs = parsed(args)?;
        let Some(list) = list(project, &args)? else { return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect()) };
        let row = |id: &u32| {
            let Some(entry) = list.enfl.strings.get(*id as usize) else { return ListRow::gone(*id) };
            let value = list.enfl.struct2s.get(*id as usize).map_or(0, |entry| entry.unk1);
            let from = list.copied.get(entry);
            let mark = match from {
                Some(_) => "copied",
                None if list.blank.contains(entry) => "blank",
                None => "",
            };
            let (hash, value) = (format!("{:08X}", value as u32), format!("{value:016X}"));
            let from = from.cloned().unwrap_or_default();
            ListRow::new(*id, vec![id.to_string(), entry.clone(), hash, value, mark.to_owned(), from])
        };
        Ok(ids.iter().map(row).collect())
    }
}
