//! The scripts that were read, which belong to a behavior by their names, and saving them (`HavokScriptIndex.cs`).

use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::{unwrap_dcx, DcxType};
use sb_contract::event::ViewChange;
use sb_contract::{AppError, DocId, HistoryId, Part, Project, Registry, Result, TaskContext};
use sb_edit::{wait_for_saves, DocKey, Edit, PendingFile, UnsavedRule};
use sb_lua::lua_lang::decompile::{is_bytecode, is_incomplete};
use sb_lua::lua_lang::shift_jis;
use sb_lua::luadec_core::LuaFile;
use sb_lua::luadec_hks;
use sb_project::project_model::{compress_for_save, save_compression, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::{Localization, Settings};
use serde::Deserialize;
use ts_rs::TS;

use super::{Annotations, ScriptText};
use crate::bank::{file_name, HavokBank, Source, BEHAVIOR};
use crate::behavior_core::lock;
use crate::editor_ui::{emit, text, HavokViews};

pub(super) fn register(r: &mut Registry) {
    r.task("behavior/scripts/load", |cx, args: LoadBehaviorScripts| load(&cx, args));
}

/// Reads the scripts that go with the file of a view, unless that was done.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
pub(super) struct LoadBehaviorScripts {
    view: u32,
    /// All that have no unsaved change are read again. Their steps can't be undone any more.
    again: bool,
}

/// The scripts of a project that were read.
#[derive(Debug, Default)]
pub struct Scripts {
    scripts: BTreeMap<VfsPath, Script>,
    /// Held while some are read.
    reading: Arc<Mutex<()>>,
}

impl Part for Scripts {}

#[derive(Debug)]
pub struct Script {
    /// 0 for one that couldn't be read.
    pub doc: DocId,
    pub path: VfsPath,
    /// `c0000.hks`
    pub name: String,
    /// Why it couldn't be read. It has no text then.
    pub error: Option<String>,
    /// The project has its own copy.
    pub from_project: bool,
    /// The file has the source, and no bytecode.
    pub is_text: bool,
    /// The numbers of `env` and `act` were named.
    pub is_annotated: bool,
    /// The decompiler left something out.
    is_incomplete: bool,
    compression: DcxType,
    uses_crlf: bool,
    pub(super) text: Arc<ScriptText>,
    pub(super) saved: Arc<ScriptText>,
    /// Goes up with every change of the text.
    pub(super) revision: u32,
}

impl Script {
    pub fn text(&self) -> &Arc<ScriptText> {
        &self.text
    }

    /// Reads one, off the project's lock.
    fn read(path: &VfsPath, source: &Source, from_project: bool, names: Option<&Annotations>, failed: &str) -> Self {
        let mut script = Self {
            doc: DocId(0),
            path: path.clone(),
            name: file_name(path.as_str()).to_owned(),
            error: None,
            from_project,
            is_text: false,
            is_annotated: false,
            is_incomplete: false,
            compression: DcxType::None,
            uses_crlf: false,
            text: Arc::default(),
            saved: Arc::default(),
            revision: 0,
        };
        match script.read_text(source, names) {
            Ok(text) => {
                script.text = Arc::new(ScriptText::new(text));
                script.saved = script.text.clone();
            }
            Err(error) => {
                tracing::error!("{failed} {error}");
                script.error = Some(error.message);
            }
        }
        script
    }

    fn read_text(&mut self, source: &Source, names: Option<&Annotations>) -> Result<String> {
        let data = source.files().fs().try_read(&self.path)?;
        let data = data.ok_or_else(|| AppError::not_found(format!("There is no file {}", self.path)))?;
        let (data, compression) = unwrap_dcx(&data, source.options())?;
        self.compression = compression;
        if !is_bytecode(&data) {
            self.is_text = true;
            let text = shift_jis::decode(&data);
            self.uses_crlf = text.contains("\r\n");
            return Ok(text.replace("\r\n", "\n"));
        }
        let text = luadec_hks::decompile(&LuaFile::read(&data)?)?;
        self.is_incomplete = is_incomplete(&text);
        let annotated = names.and_then(|names| names.apply(&text));
        self.is_annotated = annotated.is_some();
        Ok(annotated.unwrap_or(text))
    }

    /// Why it can't be saved.
    pub fn problem(&self, words: &Localization) -> Option<String> {
        // Whoever puts back what is missing takes away the warning of the decompiler
        if self.is_incomplete && is_incomplete(self.text.as_str()) {
            return Some(words.format("HAVOK_Script_Save_Incomplete", &[&self.name]));
        }
        let bad = self.text.unencodable()?;
        let character = bad.character.to_string();
        Some(words.format("HAVOK_Script_Save_Unencodable", &[&self.name, &bad.line, &bad.column, &character]))
    }
}

/// The scripts that belong to a file with a behavior, the character's own first: `c9997.hkx` of `c4000` has `c4000.hks`, `c9997.hks`
/// and every `c4000_….hks`.
fn entries_of(project: &Project, file: u32) -> Vec<FileEntry> {
    let Some((character, behavior)) = names_of(project, file) else { return Vec::new() };
    let Ok(model) = project.parts.get::<ProjectModel>() else { return Vec::new() };
    let place = |entry: &&FileEntry| {
        let name = entry.name.split('.').next().unwrap_or_default().to_lowercase();
        if name == character {
            Some(0)
        } else if name == behavior {
            Some(1)
        } else {
            name.strip_prefix(&character).is_some_and(|rest| rest.starts_with('_')).then_some(2)
        }
    };
    let entries = model.locator.list(FileKind::HavokScripts).iter();
    let mut found: Vec<_> = entries.filter_map(|entry| Some((place(&entry)?, entry))).collect();
    found.sort_by_cached_key(|(place, entry)| (*place, entry.name.to_uppercase()));
    found.into_iter().map(|(_, entry)| entry.clone()).collect()
}

/// Of a file: the binder's name and its own, both without extensions and in lower case.
fn names_of(project: &Project, file: u32) -> Option<(String, String)> {
    let (binder, entry) = project.parts.get::<HavokBank>().ok()?.file(file).ok()?;
    let own = file_name(&entry.name).split('.').next().unwrap_or_default();
    Some((binder.name.to_lowercase(), own.to_lowercase()))
}

/// The scripts of a file with a behavior.
pub struct Paired<'a> {
    /// In their order, those that weren't read too.
    pub entries: Vec<FileEntry>,
    scripts: Option<&'a Scripts>,
}

impl<'a> Paired<'a> {
    pub fn with(project: &'a Project, file: u32) -> Self {
        Self { entries: entries_of(project, file), scripts: project.parts.get::<Scripts>().ok() }
    }

    /// Those of the file that a view of the Behavior Editor shows.
    pub fn of(project: &'a Project, view: u32) -> Result<Self> {
        let view = HistoryId { editor: BEHAVIOR, view };
        let file = project.parts.get::<HavokViews>()?.get(view)?.file();
        Ok(file.map_or(Self { entries: Vec::new(), scripts: None }, |file| Self::with(project, file)))
    }

    pub fn get(&self, path: &VfsPath) -> Option<&'a Script> {
        self.scripts?.scripts.get(path)
    }

    /// Those that have a text.
    pub fn read(&self) -> impl Iterator<Item = &'a Script> + '_ {
        self.entries.iter().filter_map(|entry| self.get(&entry.path)).filter(|script| script.error.is_none())
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether all were read, or can't be.
    pub fn is_read(&self) -> bool {
        self.entries.iter().all(|entry| self.get(&entry.path).is_some())
    }

    /// The names of all, for a message.
    pub fn names(&self) -> String {
        let names: Vec<_> = self.entries.iter().map(|entry| file_name(entry.path.as_str())).collect();
        names.join(", ")
    }
}

impl Scripts {
    pub fn iter(&self) -> impl Iterator<Item = &Script> {
        self.scripts.values()
    }

    /// `NotFound` when it was closed, or couldn't be read.
    pub fn get(&self, doc: DocId) -> Result<&Script> {
        self.iter().find(|script| script.doc == doc && script.error.is_none()).ok_or_else(closed)
    }

    pub(super) fn get_mut(&mut self, doc: DocId) -> Result<&mut Script> {
        self.scripts.values_mut().find(|script| script.doc == doc && script.error.is_none()).ok_or_else(closed)
    }

    /// Closes those that `is_due`, with what is unsaved in them and the steps that changed them.
    fn close(project: &mut Project, is_due: impl Fn(&Project, &Script) -> bool) -> Result<()> {
        let Ok(scripts) = project.parts.get::<Self>() else { return Ok(()) };
        let due: Vec<_> = scripts.iter().filter(|script| is_due(project, script)).collect();
        let due: Vec<_> =
            due.into_iter().map(|script| (script.path.clone(), script.doc, script.error.is_none())).collect();
        for (path, doc, is_open) in due {
            if is_open {
                project.close_doc(doc)?;
            }
            project.parts.get_mut::<Self>()?.scripts.remove(&path);
        }
        Ok(())
    }

    pub(crate) fn close_all(project: &mut Project) -> Result<()> {
        Self::close(project, |_, _| true)?;
        project.parts.remove::<Self>();
        Ok(())
    }
}

fn closed() -> AppError {
    AppError::not_found("The script isn't open any more")
}

/// The views show what depends on the scripts anew.
pub(super) fn announce(project: &Project) {
    let Ok(views) = project.parts.get::<HavokViews>() else { return };
    for (view, _) in views.open_views(BEHAVIOR) {
        emit(project, HistoryId { editor: BEHAVIOR, view }, ViewChange::Filter);
    }
}

fn load(cx: &TaskContext, LoadBehaviorScripts { view, again }: LoadBehaviorScripts) -> Result<()> {
    load_selected(cx, again, |project| Paired::of(project, view))
}

/// Read scripts for a specific behavior without changing the active view.
pub fn load_paired(cx: &TaskContext, file: u32) -> Result<()> {
    load_selected(cx, false, |project| Ok(Paired::with(project, file)))
}

fn load_selected(cx: &TaskContext, again: bool, select: impl Fn(&Project) -> Result<Paired<'_>>) -> Result<()> {
    let reading = cx.edit(|project| Ok(project.parts.get_or_default::<Scripts>().reading.clone()))?;
    let _reading = lock(cx, &reading)?;
    if again {
        wait_for_saves(cx)?;
        cx.edit(|project| {
            project.take_back()?;
            Scripts::close(project, |project, script| {
                script.error.is_some() || !project.documents().is_unsaved(script.doc)
            })?;
            announce(project);
            Ok(())
        })?;
    }
    let (due, source, names, words) = cx.read(|project| {
        let paired = select(project)?;
        let due = paired.entries.iter().filter(|entry| paired.get(&entry.path).is_none());
        let due: Vec<_> = due.map(|entry| entry.path.clone()).collect();
        let is_annotated = project.shared.get::<Settings>().behavior_editor.BehaviorEditor_Script_Annotate;
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let names = is_annotated.then(|| Annotations::of(game)).flatten();
        Ok((due, Source::of(project)?, names, project.shared.get::<Localization>()))
    })?;
    for (done, path) in due.iter().enumerate() {
        cx.message(words.format("HAVOK_Script_Loading", &[&file_name(path.as_str())]));
        cx.progress(done, due.len())?;
        let failed = words.format("HAVOK_Script_Read_Failed", &[&path.as_str()]);
        let from_project = source.files().project().exists(path);
        let mut script = Script::read(path, &source, from_project, names.as_deref(), &failed);
        cx.edit(|project| {
            if script.error.is_none() {
                script.doc = project.open_doc(DocKey::new(BEHAVIOR, path.as_str()), UnsavedRule::Differs)?;
            }
            project.parts.get_or_default::<Scripts>().scripts.insert(path.clone(), script);
            announce(project);
            Ok(())
        })?;
    }
    Ok(())
}

/// The files of the scripts with unsaved changes: all, or those of a file.
pub(crate) fn pending_files(project: &Project, of: Option<u32>) -> Result<Vec<PendingFile>> {
    let Ok(scripts) = project.parts.get::<Scripts>() else { return Ok(Vec::new()) };
    let documents = project.documents();
    let is_unsaved = |script: &&Script| script.error.is_none() && documents.is_unsaved(script.doc);
    let due: Vec<_> = match of {
        Some(file) => Paired::with(project, file).read().filter(is_unsaved).collect(),
        None => scripts.iter().filter(is_unsaved).collect(),
    };
    due.into_iter().map(|script| pending_file(project, script)).collect()
}

fn pending_file(project: &Project, script: &Script) -> Result<PendingFile> {
    let words = project.shared.get::<Localization>();
    let (doc, name, path) = (script.doc, script.name.clone(), script.path.clone());
    if let Some(problem) = script.problem(&words) {
        let refused = words.format("HAVOK_Script_Save_Refused", &[&name, &problem]);
        return Ok(PendingFile::failed(name, vec![doc], AppError::refused(refused)));
    }
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let compression = save_compression(game, &project.shared.get::<Settings>(), script.compression);
    let (saved, uses_crlf, say) = (script.text.clone(), script.uses_crlf, Source::of(project)?.text().clone());
    let done = saved.clone();
    let file = PendingFile::new(path.to_string(), vec![doc], vec![path.clone()], move |files| {
        let failed = |error: AppError| {
            let message = words.format("HAVOK_Script_Save_Failed", &[&name]);
            AppError { message: format!("{message} {}", error.message), ..error }
        };
        let text = if uses_crlf { saved.as_str().replace('\n', "\r\n") } else { saved.as_str().to_owned() };
        let bytes = shift_jis::encode(&text).map_err(|bad| AppError::refused(bad.to_string()))?;
        let bytes = compress_for_save(bytes, compression, &say).map_err(failed)?;
        files.write(&path, &bytes).map_err(failed)?;
        tracing::info!("{}", words.format("HAVOK_Script_Saved", &[&name]));
        Ok(())
    });
    Ok(file.on_saved(move |project| {
        if let Ok(script) = project.parts.get_mut::<Scripts>().and_then(|scripts| scripts.get_mut(doc)) {
            script.saved = done;
            script.is_text = true;
            script.from_project = true;
        }
        announce(project);
    }))
}

/// A text in the user's language, with the name of a script.
pub(super) fn said(project: &Project, key: &str, script: &Script) -> String {
    text(project, key, &[&script.name])
}
