//! Writing the binders (`LuaContainer.PrepareSave`). A binder is read again; what isn't a script that was edited, the table of
//! goals or the list of global names stays as it is.

use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, DcxType, ReadOptions};
use sb_contract::{AppError, DocId, Project, ProjectType, Result};
use sb_edit::{Edit, PendingFile, Replaced, SaveFiles};
use sb_io::encoding::to_lower_invariant;
use sb_io::SoulsFile;
use sb_lua::lua_lang::{compile, decompile, parse, shift_jis};
use sb_project::project_model::{compress_for_save, containers_game, read_options, save_compression, ProjectModel};
use sb_project::vfs::{Text, VfsPath};
use sb_scripts::luagnl::LuaGnl;
use sb_scripts::luainfo::LuaInfo;
use sb_settings::{Localization, Settings};

use super::containers::{is_same_name, unsaved};
use super::loading::{entry_name, has_extension, AnyBinder};
use super::script::{first_problem, problem_text};
use super::{explained, text_of, Container, Contents, Goals, LuaBank, LuaText, Origin, Script, Template};

/// What all binders of a save are written with.
struct Save {
    game: ProjectType,
    options: ReadOptions,
    settings: Arc<Settings>,
    words: Arc<Localization>,
    text: Text,
}

/// The files of everything that is unsaved.
pub fn pending_files(project: &Project) -> Result<Vec<PendingFile>> {
    let Ok(bank) = project.parts.get::<LuaBank>() else { return Ok(Vec::new()) };
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let settings = project.shared.get::<Settings>();
    let options = read_options(containers_game(game)?, &settings);
    let words = project.shared.get::<Localization>();
    let save = Arc::new(Save { game, options, settings, text: text_of(words.clone()), words });

    let (new, others): (Vec<_>, _) = unsaved(project, bank).partition(|container| container.is_new());
    // First, because they are made from the files of others, which may be about to be deleted
    let mut jobs: Vec<_> = new.into_iter().map(|container| write_job(&save, bank, container)).collect();
    for container in others {
        let (doc, path) = (container.doc, container.path.clone());
        if bank.deleted.contains(&doc) {
            jobs.push(remove_job(&save, doc, path).on_saved(move |project| {
                if let Err(error) = project.close_doc(doc) {
                    tracing::error!("{error}");
                }
                if let Ok(bank) = project.parts.get_mut::<LuaBank>() {
                    bank.drop_container(doc);
                }
            }));
        } else if container.is_reverting {
            jobs.push(remove_job(&save, doc, path).on_saved(move |project| {
                if let Err(error) = project.replace(&[doc], |project| reset_to_game(project, doc)) {
                    tracing::error!("{error}");
                }
            }));
        } else {
            jobs.push(write_job(&save, bank, container));
        }
    }
    Ok(jobs)
}

/// Moves the project's file into its backup folder.
fn remove_job(save: &Arc<Save>, doc: DocId, path: VfsPath) -> PendingFile {
    let text = save.text.clone();
    PendingFile::new(path.to_string(), vec![doc], vec![path.clone()], move |files| {
        let moved = files
            .files()
            .remove(&path)
            .map_err(|error| explained(text("LUA_Data_Move_To_Backup_Failed", &[path.as_str()]), error))?;
        if let Some(moved) = moved {
            tracing::info!("{}", text("LUA_Data_Moved_To_Backup", &[path.as_str(), &moved.display().to_string()]));
        }
        Ok(())
    })
}

/// The project's file is gone: the game's is read when it is opened next.
fn reset_to_game(project: &mut Project, doc: DocId) -> Result<Replaced> {
    let bank = project.parts.get_mut::<LuaBank>()?;
    if let Some(container) = bank.containers.get_mut(&doc) {
        container.origin = Origin::Game;
        container.is_reverting = false;
        container.contents = Contents::NotRead;
        container.vanilla = None;
        bank.scripts.retain(|_, script| script.container != doc);
    }
    Ok(Replaced::AsSaved)
}

/// A script as it was when the save began.
struct ToSave {
    id: u32,
    entry_name: String,
    /// The text that takes the place of the entry's bytes.
    edited: Option<Arc<LuaText>>,
    is_incomplete: bool,
    bytes: Arc<[u8]>,
}

impl ToSave {
    fn new(script: &Script) -> Self {
        Self {
            id: script.id,
            entry_name: script.entry_name.clone(),
            edited: script.text().filter(|_| script.is_unsaved()).cloned(),
            is_incomplete: script.is_incomplete,
            bytes: script.bytes.clone(),
        }
    }
}

struct BinderToSave {
    path: VfsPath,
    name: String,
    template: Option<Template>,
    scripts: Vec<ToSave>,
    /// Only when they are others than in the file.
    goals: Option<Goals>,
}

/// The new bytes of the edited scripts, by their ids.
type Written = Vec<(u32, Arc<LuaText>, Arc<[u8]>)>;

fn write_job(save: &Arc<Save>, bank: &LuaBank, container: &Container) -> PendingFile {
    let (doc, path) = (container.doc, container.path.clone());
    if !container.is_read() {
        // Nothing of it was changed. It is unsaved because steps were undone in another order than they were done
        return PendingFile::new(path.as_str(), vec![doc], Vec::new(), |_| Ok(()));
    }
    let binder = BinderToSave {
        path: path.clone(),
        name: container.name.clone(),
        template: match &container.origin {
            Origin::New(template) => Some(template.clone()),
            _ => None,
        },
        scripts: bank.scripts_of(container).map(ToSave::new).collect(),
        goals: container.has_new_goals().then(|| container.goals.clone()),
    };
    let mut paths = vec![path.clone()];
    paths.extend(binder.template.iter().map(|template| template.path.clone()));

    let (save, goals) = (save.clone(), container.goals.clone());
    let written = Arc::new(Mutex::new(Written::new()));
    let done = written.clone();
    let job = PendingFile::new(path.to_string(), vec![doc], paths, move |out| {
        let (data, compression, bytes) = save.binder(out, &binder)?;
        let compression = save_compression(save.game, &save.settings, compression);
        let failed = |error| explained((save.text)("LUA_Data_Failed_To_Write_File", &[path.as_str()]), error);
        compress_for_save(data, compression, &save.text).and_then(|data| out.write(&path, &data)).map_err(failed)?;
        *done.lock() = bytes;
        Ok(())
    });
    job.on_saved(move |project| {
        let Ok(bank) = project.parts.get_mut::<LuaBank>() else { return };
        for (id, text, bytes) in written.lock().drain(..) {
            if let Some(script) = bank.scripts.get_mut(&id) {
                script.bytes = bytes;
                script.saved = Some(text);
            }
        }
        if let Some(container) = bank.containers.get_mut(&doc) {
            container.origin = Origin::Project;
            container.saved_goals = goals;
        }
    })
}

impl Save {
    fn refused(&self, binder: &BinderToSave, entry: &str, why: &str) -> AppError {
        AppError::refused(self.words.format("LUA_Data_Save_Refused", &[&binder.name, &entry, &why]))
    }

    /// The bytes of the edited scripts. Refuses all of the binder for one that can't be saved.
    fn scripts(&self, out: &SaveFiles, binder: &BinderToSave, compiles: bool) -> Result<Written> {
        let edited = || binder.scripts.iter().filter_map(|script| Some((script, script.edited.as_ref()?)));
        // First all of them, as nothing is written when one has a problem
        for (script, text) in edited() {
            let why = match script.is_incomplete {
                true => Some(self.words.get("LUA_Data_Decompile_Incomplete").to_owned()),
                false => first_problem(text).map(|problem| problem_text(&self.words, problem)),
            };
            if let Some(why) = why {
                return Err(self.refused(binder, &script.entry_name, &why));
            }
        }
        let mut written = Written::new();
        for (script, text) in edited() {
            let refused = |why: String| self.refused(binder, &script.entry_name, &why);
            let compiled = match compiles {
                true => Some(
                    compile::to_bytecode(text.as_str(), &script.entry_name)
                        .map_err(|error| refused(error.to_string()))?,
                ),
                false => None,
            };
            let can_reopen = compiled.filter(|bytes| {
                // It would open as a script that can't be edited any more
                let is_good = compile::can_reopen(bytes);
                if !is_good {
                    let arguments = [binder.name.as_str(), &script.entry_name];
                    out.warn((self.text)("LUA_Data_Compile_Kept_Text", &arguments));
                }
                is_good
            });
            let bytes = match can_reopen {
                Some(bytes) => bytes,
                None => shift_jis::encode(text.as_str()).map_err(|error| refused(error.to_string()))?,
            };
            written.push((script.id, text.clone(), bytes.into()));
        }
        Ok(written)
    }

    /// The binder without its compression, and which one that is.
    fn binder(&self, out: &SaveFiles, binder: &BinderToSave) -> Result<(Vec<u8>, DcxType, Written)> {
        let source = binder.template.as_ref().map_or(&binder.path, |template| &template.path);
        let missing = || AppError::not_found((self.text)("LUA_Data_Failed_To_Find_File", &[source.as_str()]));
        let failed = |error| explained((self.text)("LUA_Data_Failed_To_Write_File", &[binder.path.as_str()]), error);
        let data = out.files().fs().try_read(source)?.ok_or_else(missing)?;
        let (mut file, compression) = AnyBinder::read(&data, &self.options).map_err(failed)?;
        let entries = file.files_mut();

        // One without a list of global names has its scripts as text (Demon's Souls), so they stay text
        let has_names = entries.iter().any(|entry| has_extension(entry, ".luagnl"));
        let written = self.scripts(out, binder, has_names && self.settings.lua_editor.LuaEditor_Compile_On_Save)?;

        if let Some(template) = &binder.template {
            for name in entries.iter_mut().filter_map(|entry| entry.name.as_mut()) {
                *name = replace_name(name, &template.stem, &binder.name);
            }
        }
        let bytes_of = |script: &ToSave| {
            let new = written.iter().find(|(id, ..)| *id == script.id);
            new.map_or_else(|| script.bytes.clone(), |(_, _, bytes)| bytes.clone())
        };
        set_scripts(entries, binder.scripts.iter().map(|script| (&*script.entry_name, bytes_of(script))).collect());

        let mut globals = Vec::new();
        for entry in entries.iter().filter(|entry| is_script(entry)) {
            globals.extend(self.globals(binder, entry)?);
        }
        let names = entries.iter().position(|entry| has_extension(entry, ".luagnl"));
        if let Some(index) = names {
            set_names(&mut entries[index], globals, &self.options).map_err(failed)?;
        }
        if let Some(goals) = &binder.goals {
            set_goals(entries, goals, names, &binder.name).map_err(failed)?;
        }
        Ok((file.to_bytes().map_err(failed)?, compression, written))
    }

    /// The global names that a script sets.
    fn globals(&self, binder: &BinderToSave, entry: &BinderFile) -> Result<Vec<String>> {
        let refused = |why: String| self.refused(binder, entry_name(entry), &why);
        if decompile::is_bytecode(&entry.bytes) {
            return decompile::bytecode_globals(&entry.bytes).map_err(|error| refused(error.to_string()));
        }
        let parse = parse(shift_jis::decode(&entry.bytes));
        match parse.problems.first() {
            Some(problem) => Err(refused(super::script::syntax_message(&self.words, &problem.message))),
            None => Ok(parse.globals),
        }
    }
}

fn is_script(entry: &BinderFile) -> bool {
    has_extension(entry, ".lua")
}

/// `…\each\430000_battle\430000_battle.lua` for another binder. In any case, as in C#.
fn replace_name(text: &str, from: &str, to: &str) -> String {
    let (lower, from) = (to_lower_invariant(text), to_lower_invariant(from));
    // Only then are the places the same in both
    if from.is_empty() || lower.len() != text.len() {
        return text.to_owned();
    }
    let mut new = String::with_capacity(text.len());
    let mut copied = 0;
    for (place, _) in lower.match_indices(&from) {
        new.push_str(&text[copied..place]);
        new.push_str(to);
        copied = place + from.len();
    }
    new + &text[copied..]
}

/// Makes the Lua entries those of the editor. A new one goes behind the last, into its folder, with the next ID.
/// (In Demon's Souls the event scripts come first and the AI scripts last, each in a folder of their own; a goal belongs to these.)
fn set_scripts(entries: &mut Vec<BinderFile>, scripts: Vec<(&str, Arc<[u8]>)>) {
    let sample = entries.iter().rfind(|entry| is_script(entry));
    let flags = sample.map_or(FileFlags::FLAG1, |entry| entry.flags);
    let folder = sample.or(entries.first()).and_then(|entry| entry.name.as_deref()).unwrap_or_default();
    let folder = folder.rfind('\\').map_or(String::new(), |end| folder[..=end].to_owned());

    let is_wanted = |entry: &BinderFile| scripts.iter().any(|(name, _)| is_same_name(name, entry_name(entry)));
    entries.retain(|entry| !is_script(entry) || is_wanted(entry));
    for (name, bytes) in scripts {
        let is_this = |entry: &&mut BinderFile| is_script(entry) && is_same_name(name, entry_name(entry));
        if let Some(entry) = entries.iter_mut().find(is_this) {
            if *entry.bytes != *bytes {
                entry.bytes = bytes.to_vec();
            }
            continue;
        }
        let last = entries.iter().filter(|entry| is_script(entry)).map(|entry| entry.id).max();
        let id = free_id(entries, last.map_or(1000, |last| last + 1));
        let place = entries.iter().rposition(is_script).map_or(0, |last| last + 1);
        let name = Some(format!("{folder}{name}"));
        entries.insert(place, BinderFile { flags, id, name, bytes: bytes.to_vec(), ..BinderFile::default() });
    }
}

fn free_id(entries: &[BinderFile], first: i32) -> i32 {
    (first..).find(|id| entries.iter().all(|entry| entry.id != *id)).unwrap_or(first)
}

fn set_names(entry: &mut BinderFile, globals: Vec<String>, options: &ReadOptions) -> Result<()> {
    let mut seen = std::collections::HashSet::new();
    let names: Vec<_> = globals.into_iter().filter(|name| seen.insert(name.clone())).collect();
    let (mut file, _) = sb_containers::read_file_with::<LuaGnl>(&entry.bytes, options)?;
    if file.globals != names {
        file.globals = names;
        entry.bytes = file.to_bytes()?;
    }
    Ok(())
}

/// Without goals there is no table, because an empty one can't be read back. `names`: the place of the global names, which a new
/// table goes behind.
fn set_goals(entries: &mut Vec<BinderFile>, goals: &Goals, names: Option<usize>, stem: &str) -> Result<()> {
    let table = entries.iter().position(|entry| has_extension(entry, ".luainfo"));
    let Some(list) = goals.list.as_ref().filter(|list| !list.is_empty()) else {
        if let Some(table) = table {
            entries.remove(table);
        }
        return Ok(());
    };
    let info = LuaInfo { goals: list.to_vec(), ..LuaInfo::new(goals.big_endian, goals.long_format) };
    let bytes = info.to_bytes()?;
    if let Some(table) = table {
        entries[table].bytes = bytes;
        return Ok(());
    }
    let beside = names.map(|index| &entries[index]);
    let path = beside.and_then(|entry| entry.name.as_deref()).and_then(|name| name.rsplit_once('.'));
    let name = format!("{}.luainfo", path.map_or(stem, |(path, _)| path));
    let flags = beside.map_or(FileFlags::FLAG1, |entry| entry.flags);
    let id = free_id(entries, 1_000_001);
    let place = names.map_or(entries.len(), |index| index + 1);
    entries.insert(place, BinderFile { flags, id, name: Some(name), bytes, ..BinderFile::default() });
    Ok(())
}
