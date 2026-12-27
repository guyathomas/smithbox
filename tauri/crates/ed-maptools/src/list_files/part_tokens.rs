//! The tab Part Token Lists of Armored Core VI (`PartsTokenIdListTool`): one binder has a list for each map, with the ID of
//! `PartsTokenParam` of each enemy that has one.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_map::session::{EntityKind, OpenMap, ViewData};
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, Bnd4};
use sb_contract::list::{ListContent, ListRow, ListSelection, ListSource};
use sb_contract::{AppError, Project, Registry, Result};
use sb_fields::Value;
use sb_io::SoulsFile;
use sb_maps::read::{find_map, map_alias};
use sb_project::project_model::{FileKind, ProjectModel};
use sb_project::vfs::VfsPath;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use ts_rs::TS;

use super::store::{self, find, is_unsaved, opened, ListFile, Opened};
use super::{contains, is_map_name, loaded_map, move_one, refused, row_name, words};
use crate::query::scope::OfView;

const PARAM: &str = "PartsTokenParam";
const FIELD: &str = "PartsTokenParamID";
/// Where the game's files are from, for the first one in an empty binder.
const FOLDER: &str = r"W:\FNR\data\Target\INTERROOT_win64\map\PartsTokenIdList\List\";
const EXTENSION: &str = ".ptidl";

pub(super) fn register(r: &mut Registry) {
    r.list("map/part-tokens/lists", Arc::new(Lists));
    r.list("map/part-tokens/entries", Arc::new(Entries));
    r.query("map/part-tokens/state", |project, args: OfView| state(project, args.view));
    r.edit("map/part-tokens/add", add);
    r.edit("map/part-tokens/edit", edit);
}

/// The IDs of a file: one a line.
pub fn read_tokens(data: &[u8]) -> sb_io::Result<Vec<i32>> {
    let text = sb_io::encoding::decode_ascii(data);
    let lines = text.split('\n').map(str::trim).filter(|line| !line.is_empty());
    let id = |line: &str| line.parse().map_err(|_| sb_io::Error::invalid_data(format!("\"{line}\" isn't an ID.")));
    lines.map(id).collect()
}

pub fn write_tokens(ids: &[i32]) -> Vec<u8> {
    ids.iter().flat_map(|id| format!("{id}\n").into_bytes()).collect()
}

/// The lists by map, and the binder that they are written into.
#[derive(Clone)]
pub struct PartTokens {
    lists: BTreeMap<String, Vec<i32>>,
    binder: Arc<Bnd4>,
}

impl PartialEq for PartTokens {
    fn eq(&self, other: &Self) -> bool {
        self.lists == other.lists
    }
}

fn split_name(name: &str) -> (&str, &str) {
    name.split_at(name.rfind(['\\', '/']).map_or(0, |at| at + 1))
}

fn map_of(file: &BinderFile) -> String {
    let (_, name) = split_name(file.name.as_deref().unwrap_or_default());
    let end = name.len().saturating_sub(EXTENSION.len());
    match name.get(end..) {
        Some(extension) if extension.eq_ignore_ascii_case(EXTENSION) => name[..end].to_owned(),
        _ => name.to_owned(),
    }
}

impl ListFile for PartTokens {
    const TEXTS: &'static str = "MAP_Parts_Token_ID_List";

    fn read(_: &str, data: &[u8]) -> sb_io::Result<Self> {
        let binder = Bnd4::from_bytes(data)?;
        let list = |file: &BinderFile| Ok((map_of(file), read_tokens(&file.bytes)?));
        let lists = binder.files.iter().map(list).collect::<sb_io::Result<_>>()?;
        Ok(Self { lists, binder: Arc::new(binder) })
    }

    /// In the order of their names and numbered from 0, as in the game.
    fn write(&self) -> sb_io::Result<Vec<u8>> {
        let mut binder = (*self.binder).clone();
        // A new file is named and marked like the others
        let first = binder.files.first();
        let folder = first.map_or(FOLDER, |file| split_name(file.name.as_deref().unwrap_or_default()).0).to_owned();
        let flags = first.map_or(FileFlags::FLAG1, |file| file.flags);
        let known: BTreeMap<_, _> = binder.files.into_iter().map(|file| (map_of(&file), file)).collect();
        let file = |(id, (map, ids)): (i32, (&String, &Vec<i32>))| {
            let new = || BinderFile::new(flags, 0, Some(format!("{folder}{map}{EXTENSION}")), Vec::new());
            let file = known.get(map).cloned().unwrap_or_else(new);
            BinderFile { id, bytes: write_tokens(ids), ..file }
        };
        binder.files = (0..).zip(&self.lists).map(file).collect();
        binder.to_bytes()
    }
}

/// The map whose list was picked in a view.
#[derive(Default)]
struct Picked(Option<String>);

fn path(project: &Project) -> Result<Option<VfsPath>> {
    let files = project.parts.get::<ProjectModel>()?.locator.list(FileKind::PartsTokenIdLists);
    Ok(files.iter().map(|file| &file.path).min_by(|a, b| a.as_str().cmp(b.as_str())).cloned())
}

fn file(project: &Project) -> Result<Option<&Opened<PartTokens>>> {
    Ok(path(project)?.and_then(|path| find(project, &path)).and_then(Result::ok))
}

/// The one that the user picked, or else the first.
fn picked<'a>(project: &Project, view: u32, tokens: &'a PartTokens) -> Result<Option<(&'a str, &'a [i32])>> {
    let picked = ViewData::get::<Picked>(project, view)?.and_then(|picked| picked.0.as_deref());
    let list = picked.and_then(|map| tokens.lists.get_key_value(map)).or_else(|| tokens.lists.first_key_value());
    Ok(list.map(|(map, ids)| (map.as_str(), ids.as_slice())))
}

/// The enemies whose IDs are in the list of a map, in its order: those that are there, then the others.
fn enemies(map: &OpenMap) -> Vec<(u32, i32)> {
    let parts = || map.of_kind(EntityKind::Part).map(|(id, _)| id);
    let of = |class: &'static str| parts().filter(move |id| map.type_name(*id).is_ok_and(|name| name == class));
    let token = |id: u32| match map.value(id, FIELD) {
        Ok(Value::I32(token)) if token != -1 => Some((id, token)),
        _ => None,
    };
    of("Enemy").chain(of("DummyEnemy")).filter_map(token).collect()
}

fn tokens_of(map: &OpenMap) -> Vec<i32> {
    enemies(map).into_iter().map(|(_, token)| token).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapPartTokensState")]
pub struct TokensState {
    pub path: String,
    pub unsaved: bool,
    /// Why the binder couldn't be read.
    pub error: Option<String>,
    pub list: Option<TokensOfMap>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapPartTokensOfMap")]
pub struct TokensOfMap {
    pub map: String,
    pub alias: String,
    pub count: usize,
    /// Whether the project has the map. The game doesn't use a list without one.
    pub has_map: bool,
    /// How many enemies of the loaded map have an ID, and whether they are those of the list. Null while it isn't loaded.
    pub enemies: Option<TokenEnemies>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(rename = "MapPartTokenEnemies")]
pub struct TokenEnemies {
    pub count: usize,
    pub same: bool,
}

fn state(project: &Project, view: u32) -> Result<Option<TokensState>> {
    let Some(path) = path(project)? else { return Ok(None) };
    let opened = find::<PartTokens>(project, &path);
    let list = match file(project)?.map(|file| picked(project, view, &file.now)).transpose()?.flatten() {
        Some((map, ids)) => {
            let model = project.parts.get::<ProjectModel>()?;
            let enemies = loaded_map(project, view, map)?.map(tokens_of);
            Some(TokensOfMap {
                map: map.to_owned(),
                alias: map_alias(model, map).to_owned(),
                count: ids.len(),
                has_map: find_map(model, map).is_some(),
                enemies: enemies.map(|enemies| TokenEnemies { count: enemies.len(), same: enemies == ids }),
            })
        }
        None => None,
    };
    let error = opened.and_then(Result::err).map(str::to_owned);
    Ok(Some(TokensState { path: path.to_string(), unsaved: is_unsaved::<PartTokens>(project, &path), error, list }))
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "AddMapPartTokens")]
pub struct AddTokens {
    pub view: u32,
    pub map: String,
}

/// Gives what to tell the user.
fn add(project: &mut Project, args: AddTokens) -> Result<String> {
    let map = args.map.trim().to_owned();
    if !is_map_name(&map) {
        return Err(refused(project, "MAPLST_Not_A_Map", &[]));
    }
    let path = path(project)?.ok_or_else(|| AppError::not_found("There is no such file"))?;
    if opened::<PartTokens>(project, &path)?.now.lists.contains_key(&map) {
        return Err(refused(project, "MAPLST_Has_List", &[&map]));
    }
    let ids = loaded_map(project, args.view, &map)?.map(tokens_of);
    let key = match &ids {
        Some(_) => "MAPLST_Tokens_Added_From_Map",
        None if find_map(project.parts.get::<ProjectModel>()?, &map).is_some() => "MAPLST_Tokens_Added_Empty",
        None => "MAPLST_Tokens_Added_No_Map",
    };
    let (told, name) = (words(project, key, &[&map]), words(project, "MAPLST_Add_Tokens", &[&map]));
    store::edit(project, args.view, &path, name, |tokens: &mut PartTokens| {
        tokens.lists.insert(map.clone(), ids.unwrap_or_default());
        Ok(())
    })?;
    ViewData::get_or_default::<Picked>(project, args.view)?.0 = Some(map);
    ed_map::page::tell(project, args.view);
    Ok(told)
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(rename = "EditMapPartTokens")]
pub struct EditTokens {
    pub view: u32,
    /// Whose list.
    pub map: String,
    pub edit: TokensEdit,
}

/// Entries are counted from 0.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(rename = "MapPartTokensEdit")]
pub enum TokensEdit {
    /// Takes the whole list out of the binder.
    Remove,
    /// The IDs of the enemies of the loaded map.
    FromMap,
    Set {
        entry: usize,
        id: i32,
    },
    /// 0, without a place at the end.
    Insert {
        at: Option<usize>,
    },
    Duplicate {
        entry: usize,
    },
    Move {
        entry: usize,
        down: bool,
    },
    Delete {
        entry: usize,
    },
}

fn edit(project: &mut Project, EditTokens { view, map, edit }: EditTokens) -> Result<()> {
    let path = path(project)?.ok_or_else(|| AppError::not_found("There is no such file"))?;
    let of_map = match edit {
        TokensEdit::FromMap => {
            let open = loaded_map(project, view, &map)?.map(tokens_of);
            open.ok_or_else(|| refused(project, "MAPLST_Not_Loaded", &[&map]))?
        }
        _ => Vec::new(),
    };
    let name = words(project, "MAPLST_Edit_Tokens", &[&map]);
    let gone = || AppError::not_found("The entry is gone");
    store::edit(project, view, &path, name, |tokens: &mut PartTokens| {
        if matches!(edit, TokensEdit::Remove) {
            tokens.lists.remove(&map);
            return Ok(());
        }
        let ids = tokens.lists.get_mut(&map).ok_or_else(gone)?;
        match edit {
            TokensEdit::Remove => {}
            TokensEdit::FromMap => *ids = of_map,
            TokensEdit::Set { entry, id } => *ids.get_mut(entry).ok_or_else(gone)? = id,
            TokensEdit::Insert { at } => ids.insert(at.unwrap_or(ids.len()).min(ids.len()), 0),
            TokensEdit::Duplicate { entry } => ids.insert(entry + 1, *ids.get(entry).ok_or_else(gone)?),
            TokensEdit::Move { entry, down } => move_one(ids, entry, down),
            TokensEdit::Delete { entry } if entry < ids.len() => {
                ids.remove(entry);
            }
            TokensEdit::Delete { .. } => return Err(gone()),
        }
        Ok(())
    })
}

/// `map/part-tokens/lists`: the maps that have a list, by their place in the binder. A click picks one.
struct Lists;

#[derive(Debug, Clone, Deserialize)]
struct ListsArgs {
    view: u32,
    search: String,
}

fn parsed<T: serde::de::DeserializeOwned>(args: &Json) -> Result<T> {
    serde_json::from_value(args.clone()).map_err(|error| AppError::invalid(error.to_string()))
}

impl ListSource for Lists {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: ListsArgs = parsed(args)?;
        let Some(file) = file(project)? else { return Ok(ListContent { rows: Vec::new(), docs: Vec::new() }) };
        let model = project.parts.get::<ProjectModel>()?;
        let is_shown = |map: &str| contains(map, &args.search) || contains(map_alias(model, map), &args.search);
        let maps = (0..).zip(file.now.lists.keys());
        let rows = maps.filter(|(_, map)| is_shown(map)).map(|(id, _)| id).collect();
        Ok(ListContent { rows, docs: vec![file.doc] })
    }

    /// The map, its alias, `*` when its list is unsaved, and `none` without a map or `differs` from the loaded one.
    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: ListsArgs = parsed(args)?;
        let model = project.parts.get::<ProjectModel>()?;
        let Some(file) = file(project)? else { return Ok(ids.iter().map(|id| ListRow::gone(*id)).collect()) };
        let picked = picked(project, args.view, &file.now)?.map(|(map, _)| map);
        let lists: Vec<_> = file.now.lists.iter().collect();
        let row = |id: &u32| {
            let Some((map, tokens)) = lists.get(*id as usize) else { return Ok(ListRow::gone(*id)) };
            let is_same = |open: &OpenMap| tokens_of(open) == **tokens;
            let state = match loaded_map(project, args.view, map)? {
                _ if find_map(model, map).is_none() => "none",
                Some(open) if !is_same(open) => "differs",
                _ => "",
            };
            let mark = if file.saved.lists.get(*map) == Some(tokens) { "" } else { "*" };
            let cells = vec![(*map).clone(), map_alias(model, map).to_owned(), mark.to_owned(), state.to_owned()];
            Ok(ListRow { selected: picked == Some(map), ..ListRow::new(*id, cells) })
        };
        ids.iter().map(row).collect()
    }

    fn select(&self, project: &mut Project, args: &Json, selection: ListSelection) -> Result<()> {
        let args: ListsArgs = parsed(args)?;
        let row = selection.active.or(selection.ids.first().copied());
        let map = file(project)?.zip(row).and_then(|(file, row)| file.now.lists.keys().nth(row as usize).cloned());
        ViewData::get_or_default::<Picked>(project, args.view)?.0 = map;
        ed_map::page::tell(project, args.view);
        Ok(())
    }
}

/// `map/part-tokens/entries`: the list of a map.
struct Entries;

#[derive(Debug, Clone, Deserialize)]
struct EntriesArgs {
    view: u32,
    map: Option<String>,
}

fn ids_of<'a>(project: &'a Project, map: Option<&str>) -> Result<&'a [i32]> {
    let ids = file(project)?.zip(map).and_then(|(file, map)| file.now.lists.get(map));
    Ok(ids.map_or(&[], Vec::as_slice))
}

impl ListSource for Entries {
    fn build(&self, project: &Project, args: &Json) -> Result<ListContent> {
        let args: EntriesArgs = parsed(args)?;
        let docs = file(project)?.map(|file| file.doc).into_iter().collect();
        let count = ids_of(project, args.map.as_deref())?.len();
        Ok(ListContent { rows: (0..count as u32).collect(), docs })
    }

    /// - The index and the ID.
    /// - The name of its row; then `none` when there is no such row, or `param` when the param isn't loaded.
    /// - The enemy at this place of the loaded map, its ID and its number as an object. A name of nobody without an object
    ///   when there are fewer enemies; no cells at all when the map isn't loaded.
    fn rows(&self, project: &Project, args: &Json, ids: &[u32]) -> Result<Vec<ListRow>> {
        let args: EntriesArgs = parsed(args)?;
        let tokens = ids_of(project, args.map.as_deref())?;
        let map = match &args.map {
            Some(map) => loaded_map(project, args.view, map)?.map(|map| (map, enemies(map))),
            None => None,
        };
        let row = |id: &u32| {
            let Some(token) = tokens.get(*id as usize) else { return ListRow::gone(*id) };
            let (name, problem) = match row_name(project, PARAM, *token) {
                Ok(Some(name)) => (name, ""),
                Ok(None) => (String::new(), "none"),
                Err(()) => (String::new(), "param"),
            };
            let mut cells = vec![id.to_string(), token.to_string(), name, problem.to_owned()];
            if let Some((map, enemies)) = &map {
                cells.extend(match enemies.get(*id as usize) {
                    Some((enemy, token)) => [map.name_of(*enemy).into_owned(), token.to_string(), enemy.to_string()],
                    None => [String::new(), String::new(), String::new()],
                });
            }
            ListRow::new(*id, cells)
        };
        Ok(ids.iter().map(row).collect())
    }
}
