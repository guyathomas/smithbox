//! Which event files a project has, and the editor as the host knows it (`Data/EmevdData.cs`, `Data/EmevdBank.cs`).

use std::collections::HashMap;
use std::fs;
use std::sync::Arc;

use parking_lot::Mutex;
use sb_containers::ReadOptions;
use sb_contract::{
    AppError, Availability, Descriptor, Editor, Project, ProjectType, Result, SaveReport, SaveScope, TaskContext,
    UnsavedFile,
};
use sb_edit::{wait_for_saves, Edit};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{self, containers_game, FileEntry, ProjectModel};
use sb_project::vfs::{FileSystem, ProjectFiles, Text, VfsPath};
use sb_scripts::emevd::EmevdCatalog;
use sb_settings::settings::json;
use sb_settings::{Assets, Settings};

use super::data::{EmevdData, EventFile, GameCopy, InRegulation, RegulationMember, Source};
use super::reading::{ids_for, in_parallel, open, options_of, Job};
use super::{saving, text_of, words};
use crate::ui::EmevdViews;

/// The editor's id, also for the keys of its documents.
pub(super) const EDITOR: &str = "emevd";

/// Dark Souls II has its event files in here.
pub(crate) const REGULATION: &str = "enc_regulation.bnd.dcx";

/// Finds the event files and reads the shared ones, so that links to their events work at once. The others are read by
/// [`read_files`](super::read_files). A second call replaces everything, also what is unsaved.
pub fn load(cx: &TaskContext) -> Result<()> {
    wait_for_saves(cx)?;
    let (model, options, text) = cx.read(|project| {
        let model = project.parts.get::<ProjectModel>()?.clone();
        let options = options_of(model.descriptor.project_type, &project.shared.get::<Settings>())?;
        Ok((model, options, text_of(words(project))))
    })?;
    let game = model.descriptor.project_type;
    let catalog = load_catalog(game, &text)?;
    cx.progress(1, 4)?;

    let files = match game {
        ProjectType::DS2 | ProjectType::DS2S => {
            in_regulation(&model.files, game, &options, &text).inspect_err(|_| {
                tracing::error!("{}", text("EMEVD_Data_Setup_Primary_Bank_FAIL", &[]));
            })?
        }
        _ => loose(model.locator.files(), &model.files),
    };
    tracing::info!("{}", text("EMEVD_Data_Setup_Primary_Bank_PASS", &[&files.len().to_string()]));
    cx.progress(2, 4)?;

    let data = EmevdData::new(Arc::new(catalog), game, files);
    let shared = EmevdData::shared_files(game).iter().filter_map(|name| data.file_named(name)).map(|file| file.id);
    let shared: Vec<_> = shared.collect();
    let jobs: Vec<_> = shared
        .iter()
        .filter_map(|id| Some((*id, Job::of(data.file(*id).ok()?, &model.files, options, &text))))
        .collect();
    let read = in_parallel(&jobs, |(_, job)| job.read());
    cx.progress(3, 4)?;

    let mut read = Some((data, jobs.into_iter().zip(read).collect::<Vec<_>>()));
    cx.edit(|project| {
        if project.is_saving() {
            return Err(AppError::conflict("The project is being saved"));
        }
        let (mut data, read) = read.take().ok_or_else(|| AppError::internal("Event files were loaded twice"))?;
        unload(project)?;
        // Until here they had the numbers of their places
        let ids: HashMap<u32, u32> = data.files.iter().map(|file| (file.id, project.new_id())).collect();
        for file in &mut data.files {
            file.id = ids[&file.id];
        }
        for ((place, job), read) in read {
            let id = ids[&place];
            match read {
                Ok(read) => {
                    let (doc, ids) = (open(project, &job.path)?, ids_for(project, &read)?);
                    data.fill(id, doc, read, &ids);
                }
                Err(error) => {
                    if let Some(file) = data.file_mut(id) {
                        file.problem = Some(error);
                    }
                }
            }
        }
        project.parts.insert(data);
        project.parts.insert(EmevdViews::default());
        crate::tools::prepare(project);
        Ok(())
    })?;
    cx.progress(4, 4)
}

/// Closes the event files with all that is unsaved in them. Undo steps that touched them are dropped.
pub fn unload(project: &mut Project) -> Result<()> {
    let open: Vec<_> = match EmevdData::of(project) {
        Ok(data) => data.files().iter().filter_map(EventFile::doc).collect(),
        Err(_) => Vec::new(),
    };
    for doc in open {
        project.close_doc(doc)?;
    }
    project.parts.remove::<EmevdData>();
    project.parts.remove::<EmevdViews>();
    crate::tools::forget_all(project);
    crate::merge::unload(project);
    Ok(())
}

pub(crate) fn load_catalog(game: ProjectType, text: &Text) -> Result<EmevdCatalog> {
    let path = Assets::path(&format!("EMEVD/Layouts/{game:?}.json"));
    let read = || -> Result<_> { Ok(EmevdCatalog::from_json(&json::decode(&fs::read(&path)?))?) };
    read().map_err(|error| {
        let message = text("EMEVD_Data_Failed_Load_Layouts", &[&path.display().to_string()]);
        tracing::error!("{message} {error}");
        let reason = error.message.clone();
        AppError { message, ..error.with_details(reason) }
    })
}

fn new_file(id: usize, name: &str, path: VfsPath, source: Source, in_project: bool) -> EventFile {
    EventFile {
        id: id as u32,
        name: name.to_owned(),
        path,
        source,
        in_project,
        content: None,
        problem: None,
        reading: Arc::new(Mutex::new(())),
    }
}

/// The files of the event folder.
fn loose(entries: &[FileEntry], files: &ProjectFiles) -> Vec<EventFile> {
    let is_event = |entry: &&FileEntry| to_lower_invariant(entry.folder()).starts_with("/event");
    let mut names: HashMap<String, &FileEntry> = HashMap::new();
    for entry in entries.iter().filter(|entry| &*entry.extension == "emeld").filter(is_event) {
        names.entry(to_lower_invariant(&entry.name)).or_insert(entry);
    }
    // One for each name. DS1R has some of them compressed and not
    let mut found: Vec<(String, &FileEntry)> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    let is_compressed = |entry: &FileEntry| entry.path.has_extension(".dcx");
    for entry in entries.iter().filter(|entry| &*entry.extension == "emevd").filter(is_event) {
        let name = to_lower_invariant(&entry.name);
        match places.get(&name) {
            Some(place) if is_compressed(entry) && !is_compressed(found[*place].1) => found[*place].1 = entry,
            Some(_) => {}
            None => {
                places.insert(name.clone(), found.len());
                found.push((name, entry));
            }
        }
    }
    found.sort_by_cached_key(|(name, entry)| (group_of(name), ordinal_key(&entry.name)));
    let file = |(index, (name, entry)): (usize, (String, &FileEntry))| {
        let source = Source::Loose { names: names.get(&name).map(|names| names.path.clone()) };
        new_file(index, &entry.name, entry.path.clone(), source, files.project().exists(&entry.path))
    };
    found.into_iter().enumerate().map(file).collect()
}

/// `common`, `common_func`, their like, then the maps.
fn group_of(name: &str) -> u8 {
    match name {
        "common" => 0,
        "common_func" => 1,
        _ if name.starts_with("common") => 2,
        _ => 3,
    }
}

/// `StringComparer.OrdinalIgnoreCase`: in upper case.
fn ordinal_key(name: &str) -> Vec<u16> {
    name.to_uppercase().encode_utf16().collect()
}

/// A regulation of Dark Souls II with its event files: their names, and what is in them.
pub(crate) fn read_regulation(
    fs: &dyn FileSystem,
    game: ProjectType,
    options: &ReadOptions,
    text: &Text,
) -> Result<Vec<(String, Arc<[u8]>)>> {
    Ok(selected_entries(fs, game, options, text)?.into_iter().map(|file| (file.name, file.data)).collect())
}

struct Selected {
    name: String,
    data: Arc<[u8]>,
    member: RegulationMember,
}

fn selected_entries(
    fs: &dyn FileSystem,
    game: ProjectType,
    options: &ReadOptions,
    text: &Text,
) -> Result<Vec<Selected>> {
    let path = VfsPath::new(REGULATION)?;
    let read = || -> Result<_> {
        let data = fs.try_read(&path)?;
        let data =
            data.ok_or_else(|| AppError::not_found(text("EMEVD_Data_Log_Failed_to_Find_File", &[path.as_str()])))?;
        Ok(sb_containers::decrypt_regulation(&data, containers_game(game)?, options)?.0)
    };
    let binder = read().inspect_err(|error| {
        tracing::error!("{} {error}", text("EMEVD_Data_Log_Failed_to_Read_File", &[path.as_str()]));
    })?;
    let mut seen = HashMap::<String, usize>::new();
    let mut entries = Vec::<Selected>::new();
    for entry in binder.files {
        let Some(path) = entry.name else { continue };
        let Some(name) = entry_name(&path) else { continue };
        let key = to_lower_invariant(name);
        if let Some(&first) = seen.get(&key) {
            entries[first].member.occurrences += 1;
            continue;
        }
        seen.insert(key, entries.len());
        let name = name.to_owned();
        let member = RegulationMember { path, id: entry.id, occurrences: 1 };
        entries.push(Selected { name, data: entry.bytes.into(), member });
    }
    Ok(entries)
}

/// The name of an event file in the regulation, without its folder. `None` for other files.
pub(super) fn entry_name(path: &str) -> Option<&str> {
    to_lower_invariant(path).ends_with(".emevd").then(|| path.rsplit(['/', '\\']).next())?
}

fn in_regulation(
    files: &ProjectFiles,
    game: ProjectType,
    options: &ReadOptions,
    text: &Text,
) -> Result<Vec<EventFile>> {
    let path = VfsPath::new(REGULATION)?;
    let mut entries = selected_entries(files.fs(), game, options, text)?;
    // Without a regulation of the project all are the game's
    let vanilla = files.project().exists(&path).then(|| read_regulation(files.vanilla(), game, options, text));
    let vanilla: Option<Result<HashMap<_, _>>> =
        vanilla.map(|entries| Ok(entries?.into_iter().map(|(name, data)| (to_lower_invariant(&name), data)).collect()));
    entries.sort_by_cached_key(|entry| ordinal_key(stem_of(&entry.name)));
    let file = |(index, Selected { name, data, member }): (usize, Selected)| {
        let vanilla = match &vanilla {
            None => GameCopy::Found(data.clone()),
            Some(Err(_)) => GameCopy::Unreadable,
            Some(Ok(entries)) => match entries.get(&to_lower_invariant(&name)) {
                // They share their memory when they are the same
                Some(vanilla) if *vanilla == data => GameCopy::Found(data.clone()),
                Some(vanilla) => GameCopy::Found(vanilla.clone()),
                None => GameCopy::Missing,
            },
        };
        let is_ours = match &vanilla {
            GameCopy::Missing => true,
            GameCopy::Found(vanilla) => *vanilla != data,
            GameCopy::Unreadable => false,
        };
        let path = path.join(&name)?;
        let stem = stem_of(&name).to_owned();
        Ok(new_file(index, &stem, path, Source::Regulation(InRegulation { data, vanilla, member }), is_ours))
    };
    entries.into_iter().enumerate().map(file).collect()
}

/// `Path.GetFileNameWithoutExtension`
fn stem_of(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

pub struct EmevdEditor;

impl Editor for EmevdEditor {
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
            tracing::error!("The event files weren't closed: {error}");
        }
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(data) = EmevdData::of(project) else { return Vec::new() };
        let documents = project.documents();
        let unsaved = data.files().iter().filter_map(|file| {
            let content = file.content()?;
            let doc = content.doc;
            if !documents.is_unsaved(doc) && !content.pending_comments() {
                return None;
            }
            Some(UnsavedFile { editor: EDITOR.to_owned(), name: file.path.as_str().to_owned(), doc: Some(doc) })
        });
        unsaved.collect()
    }

    /// `Current` saves everything unsaved too, as in C#.
    fn save(&self, cx: &TaskContext, scope: SaveScope) -> Result<SaveReport> {
        sb_edit::save(cx, |project| saving::pending_files(project, scope))
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let Ok(data) = EmevdData::of(project) else { return };
        let docs: Vec<_> = data.files().iter().filter_map(EventFile::doc).collect();
        for doc in docs {
            project.mark_unsaved(doc);
        }
    }

    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]) {
        // The view can have been closed meanwhile
        if let Err(error) = EmevdViews::show(project, view, objects) {
            tracing::debug!("An event isn't shown: {error}");
        }
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        EmevdViews::navigate(project, command)
    }
}

/// The source of one event file, including the game's copy where this is a binder entry. Cloned
/// under the project lock. Unopened files are then read without holding up other editors.
#[derive(Clone)]
pub(crate) struct Input {
    path: VfsPath,
    source: Source,
}

impl Input {
    pub fn of(file: &EventFile) -> Self {
        Self { path: file.path.clone(), source: file.source.clone() }
    }

    /// The game locator may list a file from its manifest which is absent in this installation.
    pub fn exists(&self, files: &ProjectFiles) -> bool {
        matches!(&self.source, Source::Regulation(_)) || files.fs().exists(&self.path)
    }

    pub fn stored(&self, files: &ProjectFiles) -> Result<Arc<[u8]>> {
        match &self.source {
            Source::Loose { .. } => files.fs().read(&self.path),
            Source::Regulation(entry) => Ok(entry.data.clone()),
        }
    }

    pub fn vanilla(&self, files: &ProjectFiles) -> Result<Option<Arc<[u8]>>> {
        match &self.source {
            Source::Loose { .. } => files.vanilla().try_read(&self.path),
            Source::Regulation(entry) => match &entry.vanilla {
                GameCopy::Found(bytes) => Ok(Some(bytes.clone())),
                GameCopy::Missing => Ok(None),
                GameCopy::Unreadable => Err(AppError::invalid("Could not read the game's regulation")),
            },
        }
    }
}

/// Adds only this file. Reloading the editor would lose changes in its other documents.
pub(crate) fn add_loose(project: &mut Project, path: &VfsPath) -> Result<()> {
    let (name, _) = sb_core::merge::source::parts(path.file_name());
    let file = new_file(project.new_id() as usize, name, path.clone(), Source::Loose { names: None }, true);
    let data = project.parts.get_mut::<EmevdData>()?;
    data.files.push(file);
    data.files.sort_by_cached_key(|file| (group_of(&to_lower_invariant(&file.name)), ordinal_key(&file.name)));
    EmevdViews::files_changed(project)
}
