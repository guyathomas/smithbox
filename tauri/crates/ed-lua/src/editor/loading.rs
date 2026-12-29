//! Finding the binders, reading them and their scripts, and the editor as the host knows it.

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::map::Entry;
use indexmap::IndexMap;
use sb_containers::{dcx, read_file_with, BinderFile, Bnd3, Bnd4, DcxType, ReadOptions};
use sb_contract::event::{Cause, DocChanged};
use sb_contract::{
    AppError, Availability, ChangedIds, Descriptor, DocId, Editor, Event, Project, Registry, Result, SaveReport,
    SaveScope, TaskContext, UnsavedFile,
};
use sb_edit::{wait_for_saves, DocKey, Edit, UnsavedRule};
use sb_io::encoding::to_lower_invariant;
use sb_io::SoulsFile;
use sb_lua::lua_lang::decompile::{is_bytecode, is_incomplete, to_text, LuaDecompileError};
use sb_project::project_model::{self, containers_game, read_options, FileEntry, ProjectModel};
use sb_project::vfs::{Text, VfsPath};
use sb_scripts::luainfo::LuaInfo;
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use ts_rs::TS;

use super::containers::{no_container, no_script, unsaved, ScriptContent};
use super::view::LuaView;
use super::{
    explained, text, text_of, BinderKind, Container, Contents, Goals, LuaBank, LuaText, Origin, Script, EDITOR,
};

pub(super) fn register(r: &mut Registry) {
    r.task("lua/open", |cx: TaskContext, args: OfBinder| open(&cx, args.container));
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[ts(rename = "OfLuaBinder")]
pub struct OfBinder {
    pub container: DocId,
}

/// What files are read with.
struct Reading {
    model: ProjectModel,
    options: ReadOptions,
    text: Text,
}

impl Reading {
    fn new(project: &Project) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?.clone();
        let game = containers_game(model.descriptor.project_type)?;
        let options = read_options(game, &project.shared.get::<Settings>());
        Ok(Self { model, options, text: text_of(project.shared.get::<Localization>()) })
    }
}

/// Lists the Lua binders of the project and its game, and reads those that hold the scripts of many goals, so that a search finds
/// them. A second call replaces everything, also what is unsaved.
pub fn load(cx: &TaskContext) -> Result<()> {
    wait_for_saves(cx)?;
    let reading = cx.read(Reading::new)?;
    let containers = find_containers(&reading);
    let many = cx.edit(|project| {
        if project.is_saving() {
            return Err(AppError::conflict(text(project, "LUA_Core_Being_Saved", &[])));
        }
        unload(project)?;
        let mut bank = LuaBank::default();
        for mut container in containers {
            container.doc = project.open_doc(DocKey::new(EDITOR, container.path.as_str()), UnsavedRule::Differs)?;
            bank.listed.push(container.doc);
            bank.containers.insert(container.doc, container);
        }
        tracing::info!("{}", text(project, "LUA_Data_Setup_Primary_Bank_PASS", &[&bank.listed.len()]));
        let many = bank.containers().filter(|container| container.kind.holds_many_goals());
        let many: Vec<_> = many.map(|container| container.doc).collect();
        project.parts.insert(bank);
        project.parts.insert(LuaView::default());
        crate::battle::viewport::prepare(project);
        super::search::prepare(project);
        announce_read(project, Vec::new());
        Ok(many)
    })?;
    for (done, doc) in many.iter().enumerate() {
        cx.progress(done, many.len())?;
        // The list says why one can't be read
        if open(cx, *doc).is_err() {
            cx.check()?;
        }
    }
    Ok(())
}

fn announce_read(project: &Project, docs: Vec<DocId>) {
    project.emit(Event::DocChanged(DocChanged {
        project: project.id,
        cause: Cause::Replace,
        version: project.next_version(),
        docs,
        ids: ChangedIds::All,
    }));
}

/// Closes the binders with all that is unsaved in them. Undo steps that touched them are dropped.
pub fn unload(project: &mut Project) -> Result<()> {
    let open: Vec<_> = project.documents().of(EDITOR).map(|(doc, _)| doc).collect();
    for doc in open {
        project.close_doc(doc)?;
    }
    project.parts.remove::<LuaBank>();
    project.parts.remove::<LuaView>();
    crate::battle::viewport::unload(project);
    super::search::forget(project);
    Ok(())
}

/// In the order of the list, without ids.
fn find_containers(reading: &Reading) -> Vec<Container> {
    let files = &reading.model.files;
    let mut entries: IndexMap<String, &FileEntry> = IndexMap::new();
    for entry in reading.model.locator.files().iter().filter(|entry| &*entry.extension == "luabnd") {
        // Of a file that is there both ways the compressed one counts
        let key = entry.path.key();
        match entries.entry(key.strip_suffix(".dcx").unwrap_or(key).to_owned()) {
            Entry::Vacant(place) => drop(place.insert(entry)),
            Entry::Occupied(mut place) if entry.path.has_extension(".dcx") => drop(place.insert(entry)),
            Entry::Occupied(_) => {}
        }
    }
    let container = |entry: &FileEntry| Container {
        doc: DocId(0),
        path: entry.path.clone(),
        kind: BinderKind::of(&entry.name),
        name: entry.name.clone(),
        origin: if files.project().exists(&entry.path) { Origin::Project } else { Origin::Game },
        in_game: files.vanilla().exists(&entry.path),
        is_reverting: false,
        contents: Contents::NotRead,
        goals: Goals::default(),
        saved_goals: Goals::default(),
        disk: None,
        vanilla: None,
    };
    let mut containers: Vec<_> = entries.into_values().map(container).collect();
    containers.sort_by(Container::order);
    containers
}

/// The entries of a BND3 or BND4, whichever it is.
pub(super) enum AnyBinder {
    Bnd3(Bnd3),
    Bnd4(Bnd4),
}

impl AnyBinder {
    pub fn read(data: &[u8], options: &ReadOptions) -> Result<(Self, DcxType)> {
        let (raw, compression) = dcx::unwrap_dcx(data, options)?;
        let binder = match raw.starts_with(b"BND4") {
            true => Self::Bnd4(read_file_with(&raw, options)?.0),
            false => Self::Bnd3(read_file_with(&raw, options)?.0),
        };
        Ok((binder, compression))
    }

    fn is_unicode(&self) -> bool {
        matches!(self, Self::Bnd4(binder) if binder.unicode)
    }

    pub fn files_mut(&mut self) -> &mut Vec<BinderFile> {
        match self {
            Self::Bnd3(binder) => &mut binder.files,
            Self::Bnd4(binder) => &mut binder.files,
        }
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        Ok(match self {
            Self::Bnd3(binder) => binder.to_bytes(),
            Self::Bnd4(binder) => binder.to_bytes(),
        }?)
    }
}

/// The file name of an entry, without its folder.
pub(super) fn entry_name(entry: &BinderFile) -> &str {
    entry.name.as_deref().unwrap_or_default().rsplit(['\\', '/']).next().unwrap_or_default()
}

pub(super) fn has_extension(entry: &BinderFile, extension: &str) -> bool {
    to_lower_invariant(entry.name.as_deref().unwrap_or_default()).ends_with(extension)
}

struct ReadBinder {
    scripts: Vec<(String, Arc<[u8]>)>,
    goals: Goals,
    disk: Arc<super::revision::Revision>,
}

impl ReadBinder {
    /// `None` when there is no such file.
    fn read(path: &VfsPath, data: Option<Arc<[u8]>>, reading: &Reading) -> Result<Option<Self>> {
        let Some(data) = data else { return Ok(None) };
        let (mut binder, _) = AnyBinder::read(&data, &reading.options)?;
        let mut goals = Goals { long_format: binder.is_unicode(), ..Goals::default() };
        let entries = binder.files_mut();
        if let Some(info) = entries.iter().find(|entry| has_extension(entry, ".luainfo")) {
            goals = match read_file_with::<LuaInfo>(&info.bytes, &reading.options) {
                Ok((info, _)) => Goals {
                    list: Some(Arc::new(info.goals)),
                    big_endian: info.big_endian,
                    long_format: info.long_format,
                },
                Err(error) => {
                    // An empty table can't be read. It is edited as one without goals
                    tracing::error!("{} {error}", (reading.text)("LUA_Data_Failed_To_Read_Goals", &[path.as_str()]));
                    Goals { list: Some(Arc::default()), ..goals }
                }
            };
        }
        let disk = Arc::new(super::revision::Revision::new(&data, entries));
        let scripts = entries.iter_mut().filter(|entry| has_extension(entry, ".lua"));
        let scripts = scripts.map(|entry| (entry_name(entry).to_owned(), Arc::from(std::mem::take(&mut entry.bytes))));
        Ok(Some(Self { scripts: scripts.collect(), goals, disk }))
    }

    /// By the names in lower case. Of equal ones the first.
    fn by_name(&self) -> HashMap<String, Arc<[u8]>> {
        let mut found = HashMap::new();
        for (name, bytes) in &self.scripts {
            found.entry(to_lower_invariant(name)).or_insert_with(|| bytes.clone());
        }
        found
    }
}

/// What the game's own copy has. For the comparison only, so one that can't be read is none.
fn read_vanilla(path: &VfsPath, reading: &Reading) -> Option<HashMap<String, Arc<[u8]>>> {
    let data = reading.model.files.vanilla().try_read(path);
    let read = data.and_then(|data| ReadBinder::read(path, data, reading));
    let read = read.unwrap_or_else(|error| {
        tracing::warn!("Failed to read the game's copy of {path}: {error}");
        None
    });
    read.map(|read| read.by_name())
}

/// Reads the list of the scripts of a binder, unless it was read already. Fails with the reason when it can't be read, also the
/// next time, until the binders are loaded again.
pub fn open(cx: &TaskContext, doc: DocId) -> Result<()> {
    loop {
        let wanted = cx.read(|project| {
            let container = project.parts.get::<LuaBank>()?.container(doc)?;
            let version = project.documents().version(doc);
            match &container.contents {
                Contents::Read(_) => Ok(None),
                Contents::Failed(error) => Err(error.clone()),
                Contents::NotRead => {
                    let of_project = container.origin == Origin::Project;
                    Ok(Some((container.path.clone(), of_project, container.in_game, version, Reading::new(project)?)))
                }
            }
        })?;
        let Some((path, of_project, in_game, version, reading)) = wanted else { return Ok(()) };
        let told = |key: &str| (reading.text)(key, &[path.as_str()]);
        let data = reading.model.files.fs().try_read(&path);
        let read = data.and_then(|data| ReadBinder::read(&path, data, &reading));
        let read = read
            .map_err(|error| explained(told("LUA_Data_Failed_To_Read_File"), error))
            .and_then(|read| read.ok_or_else(|| AppError::not_found(told("LUA_Data_Failed_To_Find_File"))));
        if let Err(error) = &read {
            tracing::error!("{error} {}", error.details.as_deref().unwrap_or_default());
        }
        let vanilla = match &read {
            Ok(read) if in_game && !of_project => Some(read.by_name()),
            Ok(_) if in_game => read_vanilla(&path, &reading),
            _ => None,
        };
        let result = cx.edit(|project| {
            let is_same = project.documents().version(doc) == version;
            let ids: Vec<_> = read.iter().flat_map(|read| &read.scripts).map(|_| project.new_id()).collect();
            let bank = project.parts.get_mut::<LuaBank>()?;
            let container = bank.containers.get_mut(&doc).ok_or_else(no_container)?;
            if !is_same || !matches!(container.contents, Contents::NotRead) {
                return Ok(None);
            }
            let result = match read {
                Ok(read) => {
                    let scripts = ids.iter().zip(read.scripts);
                    let scripts = scripts.map(|(id, (name, bytes))| (*id, Script::new(*id, container, name, bytes)));
                    bank.scripts.extend(scripts);
                    container.contents = Contents::Read(ids);
                    container.saved_goals = read.goals.clone();
                    container.disk = Some(read.disk);
                    container.goals = read.goals;
                    container.vanilla = vanilla;
                    Ok(())
                }
                Err(error) => {
                    container.contents = Contents::Failed(error.clone());
                    Err(error)
                }
            };
            announce_read(project, vec![doc]);
            Ok(Some(result))
        })?;
        // Without one the file can have become another meanwhile
        if let Some(result) = result {
            return result;
        }
    }
}

/// The text of a script, which is made when it is asked for the first time. That can take seconds, so no lock is held.
pub fn read_text(cx: &TaskContext, id: u32) -> Result<Arc<LuaText>> {
    loop {
        let wanted: std::result::Result<_, (Arc<[u8]>, bool)> = cx.read(|project| {
            let script = project.parts.get::<LuaBank>()?.scripts.get(&id).ok_or_else(no_script)?;
            Ok(match &script.content {
                ScriptContent::Text(text) => Ok(text.clone()),
                ScriptContent::Failed(error) => return Err(error.clone()),
                ScriptContent::NotRead => {
                    Err((script.bytes.clone(), project.shared.get::<Settings>().lua_editor.LuaEditor_Readable_Names))
                }
            })
        })?;
        let (bytes, readable_names) = match wanted {
            Ok(text) => return Ok(text),
            Err(wanted) => wanted,
        };
        let made = to_text(&bytes, readable_names);
        cx.edit(|project| {
            let words = super::words(project);
            let bank = project.parts.get_mut::<LuaBank>()?;
            let doc = bank.scripts.get(&id).ok_or_else(no_script)?.container;
            let binder = bank.containers.get(&doc).map(|container| container.name.clone()).unwrap_or_default();
            let script = bank.scripts.get_mut(&id).ok_or_else(no_script)?;
            // Somebody else was faster, or the binder was saved meanwhile
            if !matches!(script.content, ScriptContent::NotRead) || !Arc::ptr_eq(&script.bytes, &bytes) {
                return Ok(());
            }
            match made {
                Ok(text) => {
                    script.is_incomplete = is_bytecode(&bytes) && lacks_code(&text);
                    let text = LuaText::new(text);
                    script.saved = Some(text.clone());
                    script.content = ScriptContent::Text(text);
                }
                Err(error) => {
                    let detail = match &error {
                        LuaDecompileError::NotLua50(version) => {
                            words.format("LUA_Data_Not_Lua50", &[&format!("{version:?}")])
                        }
                        LuaDecompileError::Failed(error) => error.to_string(),
                    };
                    let told = words.format("LUA_Data_Failed_To_Decompile", &[&script.entry_name, &binder]);
                    tracing::error!("{told} {detail}");
                    script.content = ScriptContent::Failed(AppError::refused(told).with_details(detail));
                }
            }
            Ok(())
        })?;
    }
}

/// Whether the decompiler says that it left something out. The C# doesn't know the second warning.
fn lacks_code(text: &str) -> bool {
    is_incomplete(text) || text.contains("SSA live range interference")
}

pub struct LuaEditor;

impl Editor for LuaEditor {
    fn id(&self) -> &'static str {
        EDITOR
    }

    fn available(&self, descriptor: &Descriptor) -> Availability {
        project_model::available(EDITOR, descriptor)
    }

    fn load(&self, cx: &TaskContext) -> Result<()> {
        load(cx)
    }

    fn unload(&self, project: &mut Project) {
        if let Err(error) = unload(project) {
            tracing::error!("The Lua binders weren't closed: {error}");
        }
    }

    /// Also binders that are deleted or reverted with the next save.
    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(bank) = project.parts.get::<LuaBank>() else { return Vec::new() };
        let file = |container: &Container| UnsavedFile {
            editor: EDITOR.to_owned(),
            name: container.path.as_str().to_owned(),
            doc: Some(container.doc),
        };
        unsaved(project, bank).map(file).collect()
    }

    /// Always everything that is unsaved, as in C#.
    fn save(&self, cx: &TaskContext, _scope: SaveScope) -> Result<SaveReport> {
        sb_edit::save(cx, super::pending_files)
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let Ok(bank) = project.parts.get::<LuaBank>() else { return };
        let read: Vec<_> = bank.containers().filter(|container| container.is_read()).map(|c| c.doc).collect();
        for doc in read {
            project.mark_unsaved(doc);
        }
    }

    fn reveal(&self, project: &mut Project, _view: u32, objects: &[u32]) {
        for script in objects {
            // It can have been deleted meanwhile
            if LuaView::select_script(project, *script).is_ok() {
                return;
            }
        }
    }

    /// Follows `select/<binder>[/<entry>[/<line>]]`. The page opens a binder that isn't read, because that takes time.
    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        LuaView::navigate(project, command)
    }

    // `refuse` isn't there on purpose: a save has its own copy of what it writes, so scripts can be edited meanwhile.
    // Only what makes and removes whole binders waits for it, and does so itself.
}
