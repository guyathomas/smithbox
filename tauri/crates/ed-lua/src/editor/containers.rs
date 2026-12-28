//! The binders and their scripts (`LuaBank.cs`).

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use sb_contract::list::VanillaStatus;
use sb_contract::{AppError, DocId, Part, Result};
use sb_edit::Edit;
use sb_io::encoding::to_lower_invariant;
use sb_lua::lua_lang::shift_jis::{self, LuaUnencodable};
use sb_lua::lua_lang::{parse, LuaParseResult};
use sb_project::vfs::VfsPath;
use sb_scripts::luainfo::Goal;

use super::files::UsersCache;
use super::library::LibraryCache;

/// The groups of the list, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[ts(rename = "LuaBinderKind")]
pub enum BinderKind {
    Battle,
    Logic,
    /// The library that all scripts use: `aicommon`.
    Common,
    /// The binder of a map (`m10_00_00_00`), or of a world in Demon's Souls (`m01`), with the scripts of its characters. Those of
    /// Demon's Souls also have their own copy of the library.
    Map,
    Other,
}

impl BinderKind {
    pub fn of(name: &str) -> Self {
        let name = to_lower_invariant(name);
        if name.ends_with("_battle") {
            Self::Battle
        } else if name.ends_with("_logic") {
            Self::Logic
        } else if name == "aicommon" {
            Self::Common
        } else if is_map(&name) {
            Self::Map
        } else {
            Self::Other
        }
    }

    pub fn name_key(self) -> &'static str {
        match self {
            Self::Battle => "LUA_FileList_Kind_Battle",
            Self::Logic => "LUA_FileList_Kind_Logic",
            Self::Common => "LUA_FileList_Kind_Common",
            Self::Map => "LUA_FileList_Kind_Map",
            Self::Other => "LUA_FileList_Kind_Other",
        }
    }

    /// Several scripts, each with a goal of its own.
    pub fn holds_many_goals(self) -> bool {
        matches!(self, Self::Map | Self::Common)
    }
}

/// `m10_00_00_00` or `m01`
fn is_map(name: &str) -> bool {
    let is_pair = |part: &str| part.len() == 2 && part.bytes().all(|digit| digit.is_ascii_digit());
    let parts: Vec<_> = name.strip_prefix('m').unwrap_or_default().split('_').collect();
    matches!(parts.len(), 1 | 4) && parts.into_iter().all(is_pair)
}

/// The number in front of the first `_` of a name: 430000 of `430000_battle`.
pub(super) fn goal_id_of(name: &str) -> Option<i32> {
    name.split_once('_').and_then(|(id, _)| id.parse().ok())
}

/// The character that a battle goal belongs to, by the first four of its six digits: `c4300` for 430000.
fn character_of(kind: BinderKind, goal: Option<i32>) -> Option<String> {
    let goal = goal.filter(|goal| kind == BinderKind::Battle && (100_000..=999_999).contains(goal))?;
    Some(format!("c{:04}", goal / 100))
}

/// The Lua binders of an open project.
#[derive(Default)]
pub struct LuaBank {
    /// Also those that were deleted, as long as an undo can bring them back.
    pub(super) containers: HashMap<DocId, Container>,
    /// In the order of the list: by kind, then by name.
    pub(super) listed: Vec<DocId>,
    /// Files of the project that the next save moves into its backup folder. They aren't listed any more.
    pub(super) deleted: Vec<DocId>,
    /// By id, also those that were deleted.
    pub(super) scripts: HashMap<u32, Script>,
    pub(super) library: LibraryCache,
    pub(super) users: Mutex<UsersCache>,
}

impl Part for LuaBank {}

/// One `.luabnd`.
#[derive(Debug)]
pub struct Container {
    pub doc: DocId,
    pub path: VfsPath,
    /// `430000_battle`
    pub name: String,
    pub kind: BinderKind,
    pub origin: Origin,
    /// The game has this file too, so that it can't be deleted, only reverted to.
    pub in_game: bool,
    /// The next save moves the project's file into the backup folder, and the game's is used again.
    pub is_reverting: bool,
    pub contents: Contents,
    pub goals: Goals,
    /// The table as the file has it.
    pub(super) saved_goals: Goals,
    pub(super) disk: Option<Arc<super::revision::Revision>>,
    /// The scripts of the game's own binder by their names in lower case. `None` when it has none, or couldn't be read.
    pub(super) vanilla: Option<HashMap<String, Arc<[u8]>>>,
}

/// Where a binder comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Game,
    /// The project has its own copy.
    Project,
    /// Made here and not saved yet.
    New(Template),
}

/// The binder that a new one is a copy of, but for its scripts and goals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub path: VfsPath,
    /// Its name. Where it is in the names of the entries, the new one's takes its place.
    pub stem: String,
}

/// The table of goals (`.luainfo`): those of the logic scripts, and of the battle scripts with global functions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Goals {
    /// `None` without a table.
    pub list: Option<Arc<Vec<Goal>>>,
    pub big_endian: bool,
    /// 64-bit offsets and UTF-16 names.
    pub long_format: bool,
}

impl Default for Goals {
    fn default() -> Self {
        Self { list: None, big_endian: false, long_format: true }
    }
}

#[derive(Debug, Default)]
pub enum Contents {
    #[default]
    NotRead,
    /// It isn't tried again.
    Failed(AppError),
    /// The ids of its scripts, in the order of the binder.
    Read(Vec<u32>),
}

/// A script's text, and what is found out about it when it is asked for.
#[derive(Debug)]
pub struct LuaText {
    text: String,
    parse: OnceLock<Arc<LuaParseResult>>,
    unencodable: OnceLock<Option<LuaUnencodable>>,
}

impl LuaText {
    pub fn new(text: String) -> Arc<Self> {
        Arc::new(Self { text, parse: OnceLock::new(), unencodable: OnceLock::new() })
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn parse(&self) -> &LuaParseResult {
        self.parsed()
    }

    /// A simulation can retain this exact revision while the editor changes.
    pub(crate) fn parsed(&self) -> &Arc<LuaParseResult> {
        self.parse.get_or_init(|| Arc::new(parse(self.text.as_str())))
    }

    /// The first character that Shift-JIS doesn't have.
    pub fn unencodable(&self) -> Option<&LuaUnencodable> {
        self.unencodable.get_or_init(|| shift_jis::find_unencodable(&self.text)).as_ref()
    }
}

#[derive(Debug, Clone, Default)]
pub enum ScriptContent {
    /// It is still the bytes of the binder.
    #[default]
    NotRead,
    Failed(AppError),
    Text(Arc<LuaText>),
}

/// One Lua entry of a binder.
#[derive(Debug)]
pub struct Script {
    pub id: u32,
    pub container: DocId,
    /// `430000_battle.lua`
    pub entry_name: String,
    /// By its own name, else by its binder's.
    pub kind: BinderKind,
    /// What `NpcThinkParam` calls it.
    pub goal_id: Option<i32>,
    /// `c4300`
    pub character: Option<String>,
    /// The entry as it was read or saved last. Empty for a new one.
    pub(super) bytes: Arc<[u8]>,
    pub(super) content: ScriptContent,
    /// What `bytes` are as text. `None` for a new one.
    pub(super) saved: Option<Arc<LuaText>>,
    /// The decompiler left something out, so that the text must not be saved.
    pub is_incomplete: bool,
    /// Goes up with every change of the text.
    pub revision: u32,
}

impl Script {
    pub(super) fn new(id: u32, container: &Container, entry_name: String, bytes: Arc<[u8]>) -> Self {
        let stem = entry_name.rsplit_once('.').map_or(&*entry_name, |(stem, _)| stem);
        let kind = match BinderKind::of(stem) {
            own @ (BinderKind::Battle | BinderKind::Logic) => own,
            _ if container.kind == BinderKind::Map => BinderKind::Other,
            _ => container.kind,
        };
        let goal_id = goal_id_of(stem).or_else(|| goal_id_of(&container.name));
        let character = character_of(kind, goal_id);
        Self {
            id,
            container: container.doc,
            kind,
            goal_id,
            character,
            entry_name,
            bytes,
            content: ScriptContent::NotRead,
            saved: None,
            is_incomplete: false,
            revision: 0,
        }
    }

    /// One that was made here.
    pub(super) fn made(id: u32, container: &Container, entry_name: String, text: String) -> Self {
        let content = ScriptContent::Text(LuaText::new(text));
        Self { content, ..Self::new(id, container, entry_name, Arc::new([])) }
    }

    /// `None` before it was read, and when it can't be.
    pub fn text(&self) -> Option<&Arc<LuaText>> {
        match &self.content {
            ScriptContent::Text(text) => Some(text),
            _ => None,
        }
    }

    /// Why it can't be decompiled.
    pub(super) fn failure(&self) -> Option<&AppError> {
        match &self.content {
            ScriptContent::Failed(error) => Some(error),
            _ => None,
        }
    }

    pub fn is_goal_script(&self) -> bool {
        matches!(self.kind, BinderKind::Battle | BinderKind::Logic)
    }

    /// The binder has it as compiled Lua.
    pub fn is_bytecode(&self) -> bool {
        sb_lua::lua_lang::decompile::is_bytecode(&self.bytes)
    }

    pub fn is_unsaved(&self) -> bool {
        let is_saved = |text: &Arc<LuaText>| self.saved.as_ref().is_some_and(|saved| saved.as_str() == text.as_str());
        self.text().is_some_and(|text| !is_saved(text))
    }
}

impl Container {
    pub fn is_new(&self) -> bool {
        matches!(self.origin, Origin::New(_))
    }

    /// The ids of its scripts. None before it is read.
    pub fn scripts(&self) -> &[u32] {
        match &self.contents {
            Contents::Read(scripts) => scripts,
            _ => &[],
        }
    }

    pub fn is_read(&self) -> bool {
        matches!(self.contents, Contents::Read(_))
    }

    /// Its only script is shown with it.
    pub fn is_leaf(&self) -> bool {
        self.scripts().len() == 1
    }

    /// Of a binder with one goal.
    pub fn goal_id(&self) -> Option<i32> {
        goal_id_of(&self.name).filter(|_| !self.kind.holds_many_goals())
    }

    pub fn character(&self) -> Option<String> {
        character_of(self.kind, self.goal_id())
    }

    pub(super) fn has_new_goals(&self) -> bool {
        self.is_new() || self.goals != self.saved_goals
    }

    /// How the saved entry of a script compares with the game's. `of_file` is the answer for the whole binder.
    pub fn script_status(&self, script: &Script, of_file: VanillaStatus) -> VanillaStatus {
        if of_file != VanillaStatus::Modified {
            return of_file;
        }
        let Some(vanilla) = &self.vanilla else { return VanillaStatus::None };
        match vanilla.get(&to_lower_invariant(&script.entry_name)) {
            None => VanillaStatus::Added,
            Some(bytes) if *bytes == script.bytes => VanillaStatus::Unchanged,
            Some(_) => VanillaStatus::Modified,
        }
    }

    /// Equal names stay in the order in which they were found.
    pub(super) fn order(&self, other: &Self) -> Ordering {
        let upper = |name: &str| name.to_uppercase();
        (self.kind.cmp(&other.kind))
            .then_with(|| upper(&self.name).cmp(&upper(&other.name)))
            .then(self.doc.cmp(&other.doc))
    }
}

pub(super) fn is_same_name(a: &str, b: &str) -> bool {
    to_lower_invariant(a) == to_lower_invariant(b)
}

pub(super) fn no_container() -> AppError {
    AppError::not_found("The binder isn't in the list any more")
}

pub(super) fn no_script() -> AppError {
    AppError::not_found("The script isn't there any more")
}

impl LuaBank {
    /// In the order of the list.
    pub fn containers(&self) -> impl Iterator<Item = &Container> {
        self.listed.iter().filter_map(|doc| self.containers.get(doc))
    }

    /// Fails when it isn't in the list any more.
    pub fn container(&self, doc: DocId) -> Result<&Container> {
        self.containers.get(&doc).filter(|_| self.listed.contains(&doc)).ok_or_else(no_container)
    }

    /// The first with this name, in any case.
    pub fn find(&self, name: &str) -> Option<&Container> {
        self.containers().find(|container| is_same_name(&container.name, name))
    }

    /// A script that is in a binder of the list.
    pub fn script(&self, id: u32) -> Result<&Script> {
        let script = self.scripts.get(&id).ok_or_else(no_script)?;
        self.container_of(script).filter(|container| container.scripts().contains(&id)).ok_or_else(no_script)?;
        Ok(script)
    }

    pub fn container_of(&self, script: &Script) -> Option<&Container> {
        self.container(script.container).ok()
    }

    /// The scripts of a binder that was read.
    pub fn scripts_of<'a>(&'a self, container: &'a Container) -> impl Iterator<Item = &'a Script> {
        container.scripts().iter().filter_map(|id| self.scripts.get(id))
    }

    /// Puts a binder into the list, where its name belongs.
    pub(super) fn list(&mut self, doc: DocId) {
        let Some(container) = self.containers.get(&doc) else { return };
        let is_before = |other: &DocId| self.containers.get(other).is_some_and(|other| other.order(container).is_lt());
        let place = self.listed.partition_point(is_before);
        self.listed.insert(place, doc);
    }

    /// Forgets a binder with its scripts, for good.
    pub(super) fn drop_container(&mut self, doc: DocId) {
        self.containers.remove(&doc);
        self.listed.retain(|listed| *listed != doc);
        self.deleted.retain(|deleted| *deleted != doc);
        self.scripts.retain(|_, script| script.container != doc);
    }

    /// Whether a new file can have this path as far as the list tells: a file that the next save deletes has it still.
    pub(super) fn is_free(&self, path: &VfsPath) -> bool {
        let mut taken = self.listed.iter().chain(&self.deleted).filter_map(|doc| self.containers.get(doc));
        !taken.any(|container| container.path == *path)
    }
}

/// Everything that is unsaved: the binders of the list, then the deleted ones.
pub(super) fn unsaved<'a>(project: &'a impl Edit, bank: &'a LuaBank) -> impl Iterator<Item = &'a Container> {
    let documents = project.documents();
    let is_unsaved = |container: &&Container| documents.is_unsaved(container.doc) || container.is_reverting;
    let deleted = bank.deleted.iter().filter_map(|doc| bank.containers.get(doc));
    bank.containers().filter(is_unsaved).chain(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_goals_and_characters_by_name() {
        let kind = BinderKind::of;
        assert_eq!(kind("430000_Battle"), BinderKind::Battle);
        assert_eq!(kind("430000_logic"), BinderKind::Logic);
        assert_eq!(kind("aicommon"), BinderKind::Common);
        assert_eq!(kind("aicommon_dlc01"), BinderKind::Other);
        assert_eq!([kind("m10_00_00_00"), kind("m01")], [BinderKind::Map; 2]);
        assert_eq!([kind("m10_00"), kind("m1"), kind("x"), kind("")], [BinderKind::Other; 4]);
        assert_eq!(
            [goal_id_of("011000_battle"), goal_id_of("_battle"), goal_id_of("430000")],
            [Some(11000), None, None]
        );
        assert_eq!(character_of(BinderKind::Battle, Some(214_001)).as_deref(), Some("c2140"));
        assert_eq!(character_of(BinderKind::Battle, Some(11_000)), None);
        assert_eq!(character_of(BinderKind::Logic, Some(430_000)), None);
    }
}
