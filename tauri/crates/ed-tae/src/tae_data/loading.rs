//! Finding the sources, opening them, and the editor as the host knows it.

use std::collections::{HashMap, HashSet};
use std::thread;
use std::time::{Duration, Instant};

use sb_contract::event::{Cause, DocChanged};
use sb_contract::{
    AppError, Availability, Call, ChangedIds, Descriptor, DocId, Editor, Event, Project, Result, SaveReport, SaveScope,
    TaskContext, UnsavedFile,
};
use sb_edit::{wait_for_saves, DocKey, Edit, UnsavedRule};
use sb_io::encoding::to_lower_invariant;
use sb_project::project_model::{self, uses_bhv_behaviors, FileEntry, FileKind, ProjectModel};
use sb_project::vfs::{ProjectFiles, VfsPath, Warning};
use sb_settings::{Localization, Settings};

use super::assets::TimeActAssets;
use super::binders::paths_of;
use super::model::{Ids, TimeActEntry};
use super::reading::{has_time_acts, read_time_acts, ReadSource, Reading};
use super::rules::{SourceKind, SourceRules};
use super::saving::save_issues;
use super::sources::{with_ids, OpenSource, Scan, TimeActBanks, TimeActSource};
use super::vanilla::VanillaSource;
use super::{pending_files, text_of};
use crate::tae_edit::{self, TimeActFinds, TimeActViews};
use crate::ui;

/// The editor's id, also for the keys of its documents.
pub(crate) const EDITOR: &str = "tae";

/// How often a scan shows what it found.
const SCAN_STEP: Duration = Duration::from_millis(100);

/// Reads [`TimeActAssets`] and starts the search for time acts, which goes on in the background.
pub fn load(cx: &TaskContext) -> Result<()> {
    wait_for_saves(cx)?;
    let (model, settings, text) = cx.read(|project| {
        let shared = &project.shared;
        let model = project.parts.get::<ProjectModel>()?.clone();
        Ok((model, shared.get::<Settings>(), text_of(shared.get::<Localization>())))
    })?;
    let (assets, warnings) = TimeActAssets::load(model.descriptor.project_type, &settings, &text);
    log(&warnings);
    let total = Candidate::all(&model).len();
    let mut assets = Some(assets);
    cx.edit(|project| {
        if project.is_saving() {
            return Err(AppError::conflict("The project is being saved"));
        }
        unload(project)?;
        project.parts.insert(assets.take().unwrap_or_default());
        let scan = Scan { number: project.new_id(), is_taken: false, done: 0, total };
        project.parts.insert(TimeActBanks::new(scan));
        project.parts.insert(TimeActViews::default());
        TimeActViews::announce(project);
        Ok(())
    })?;
    let call = Call { name: "tae/scan".to_owned(), project: Some(cx.project()?), args: ().into() };
    cx.host().call(call).map(drop)
}

/// Closes all sources with everything that is unsaved in them.
pub fn unload(project: &mut Project) -> Result<()> {
    crate::merge::unload(project);
    let docs: Vec<_> = project.documents().of(EDITOR).map(|(doc, _)| doc).collect();
    for doc in docs {
        project.close_doc(doc)?;
    }
    ui::forget(project);
    project.parts.remove::<TimeActFinds>();
    project.parts.remove::<TimeActViews>();
    project.parts.remove::<TimeActBanks>();
    project.parts.remove::<TimeActAssets>();
    Ok(())
}

fn log(warnings: &[Warning]) {
    for warning in warnings {
        match &warning.error {
            Some(error) => tracing::error!("{}: {error}", warning.message),
            None => tracing::error!("{}", warning.message),
        }
    }
}

/// A file that may have time acts.
struct Candidate {
    file: FileEntry,
    kind: SourceKind,
    model: Option<VfsPath>,
}

impl Candidate {
    /// In the order they are searched: the behbnds last, so that a character's anibnd is listed before.
    fn all(model: &ProjectModel) -> Vec<Self> {
        let list = |kind| model.locator.list(kind).iter();
        let mut models = HashMap::new();
        for file in list(FileKind::Characters) {
            models.entry(file.name.as_str()).or_insert(&file.path);
        }
        // The files named after a variant of a character only have animations
        let is_character =
            |file: &&FileEntry| to_lower_invariant(file.folder()).starts_with("/chr") && !file.name.contains('_');
        let character = |kind| {
            let models = &models;
            move |file: &FileEntry| {
                let model = models.get(file.name.as_str()).map(|path| (*path).clone());
                Self { file: file.clone(), kind, model }
            }
        };
        let asset =
            |file: &FileEntry| Self { file: file.clone(), kind: SourceKind::Asset, model: Some(file.path.clone()) };
        let has_behaviors = uses_bhv_behaviors(model.descriptor.project_type);
        let behaviors = list(FileKind::HavokBehaviors).filter(|_| has_behaviors).filter(is_character);
        let characters = list(FileKind::TimeActs).filter(is_character).map(character(SourceKind::Character));
        characters
            .chain(list(FileKind::Assets).map(asset))
            .chain(behaviors.map(character(SourceKind::Behavior)))
            .collect()
    }
}

/// Looks into every file that may have time acts. A project of Elden Ring takes minutes, so the sources are listed as they
/// are found: the task's progress events say when to look again.
pub(super) fn scan(cx: &TaskContext) -> Result<()> {
    let start = cx.edit(|project| {
        let banks = project.parts.get_mut::<TimeActBanks>()?;
        // It belongs to `load`, which starts it once
        let is_new = !std::mem::replace(&mut banks.scan.is_taken, true);
        let number = banks.scan.number;
        let model = project.parts.get::<ProjectModel>()?.clone();
        Ok(is_new.then_some((number, model, Reading::of(project)?)))
    })?;
    let Some((number, model, reading)) = start else { return Ok(()) };

    let game = model.descriptor.project_type;
    let candidates = Candidate::all(&model);
    let mut names = HashSet::new();
    let mut found = Vec::new();
    let mut shown = Instant::now();
    for (at, candidate) in candidates.iter().enumerate() {
        cx.check()?;
        // Some projects have a file both compressed and not
        if names.insert((candidate.kind, candidate.file.name.as_str())) {
            match has_time_acts(model.files.fs(), &candidate.file.path, &reading.format) {
                Ok(true) => found.push(candidate),
                Ok(false) => {}
                Err(error) => {
                    let path = candidate.file.path.as_str();
                    tracing::error!("{}: {error}", (reading.text)("TAE_Data_Failed_To_Read_Source", &[path]));
                }
            }
        }
        let done = at + 1;
        if done == candidates.len() || shown.elapsed() >= SCAN_STEP {
            shown = Instant::now();
            let is_current = cx.edit(|project| {
                let sources: Vec<_> = found
                    .drain(..)
                    .map(|candidate| {
                        let (name, path) = (candidate.file.name.clone(), candidate.file.path.clone());
                        let rules = SourceRules { game, kind: candidate.kind };
                        TimeActSource::new(project.new_id(), name, path, rules, candidate.model.clone())
                    })
                    .collect();
                // Another load may have begun meanwhile, or the editor was closed
                let banks = project.parts.get_mut::<TimeActBanks>().ok().filter(|banks| banks.scan.number == number);
                let Some(banks) = banks else { return Ok(false) };
                sources.into_iter().for_each(|source| banks.add(source, None));
                banks.scan.done = done;
                if done == candidates.len() {
                    announce(project, Vec::new());
                }
                Ok(true)
            })?;
            if !is_current {
                return Ok(());
            }
            cx.progress(done, candidates.len())?;
        }
    }
    Ok(())
}

/// Lists an anibnd of a character that was added to the project since the search. `None` when it has no time acts or its
/// character is listed already.
pub fn add_character_source(cx: &TaskContext, path: &VfsPath) -> Result<Option<u32>> {
    let name = project_model::names::pure_file_name(path.file_name()).to_owned();
    let lower = to_lower_invariant(&name);
    let is_listed =
        |banks: &TimeActBanks| banks.sources(SourceKind::Character).any(|s| to_lower_invariant(&s.name) == lower);
    let (model, reading) = cx
        .read(|project| {
            if is_listed(project.parts.get::<TimeActBanks>()?) {
                return Ok(None);
            }
            Ok(Some((project.parts.get::<ProjectModel>()?.clone(), Reading::of(project)?)))
        })?
        .unzip();
    let (Some(model), Some(reading)) = (model, reading) else { return Ok(None) };
    if !has_time_acts(model.files.fs(), path, &reading.format)? {
        return Ok(None);
    }
    cx.edit(|project| register_character_source(project, path))
}

/// The binder has been validated before publishing it. Register its source while holding the
/// same short project lock as the locator update, without another file read.
pub(crate) fn register_character_source(project: &mut Project, path: &VfsPath) -> Result<Option<u32>> {
    let name = project_model::names::pure_file_name(path.file_name()).to_owned();
    let lower = to_lower_invariant(&name);
    let is_listed =
        |banks: &TimeActBanks| banks.sources(SourceKind::Character).any(|s| to_lower_invariant(&s.name) == lower);
    let model = project.parts.get::<ProjectModel>()?;
    let models = model.locator.list(FileKind::Characters).iter();
    let model_path = models.clone().find(|file| to_lower_invariant(&file.name) == lower).map(|file| file.path.clone());
    let rules = SourceRules { game: model.descriptor.project_type, kind: SourceKind::Character };
    let uid = project.new_id();
    let banks = project.parts.get_mut::<TimeActBanks>()?;
    if is_listed(banks) {
        return Ok(None);
    }
    let mut others = banks.sources(SourceKind::Character);
    let at = others.position(|other| other.name.to_ascii_uppercase() > name.to_ascii_uppercase());
    drop(others);
    let source = TimeActSource::new(uid, name.clone(), path.clone(), rules, model_path.clone());
    banks.add(source, at);
    Ok(Some(uid))
}

/// Reads the time acts of a source, unless it is open already. Fails when its binder can't be read.
///
/// The game's own version is read with it. When that fails, there is nothing to compare with.
pub fn open_source(cx: &TaskContext, source: u32) -> Result<()> {
    let waiting = cx.read(|project| {
        let source = project.parts.get::<TimeActBanks>()?.source(source)?;
        if source.open().is_some() {
            return Ok(None);
        }
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        Ok(Some((files, Reading::of(project)?, source.path.clone(), source.rules, source.name.clone())))
    })?;
    let Some((files, reading, path, rules, name)) = waiting else { return Ok(()) };
    let (merged, game) = (files.fs(), files.vanilla());
    // The project has a copy, or a loose file in the game's folder comes before the archives
    let is_other = paths_of(&path)?.iter().any(|path| merged.source(path) != game.source(path));
    let check = || cx.check();
    let (read, vanilla) = thread::scope(|scope| {
        let vanilla = is_other.then(|| scope.spawn(|| read_vanilla(&files, &path, rules, &reading)));
        let read = ReadSource::read(merged, &path, rules, &reading, &check);
        let broke = |_| Err(AppError::internal("Reading the game's time acts broke off"));
        (read, vanilla.map(|vanilla| vanilla.join().unwrap_or_else(broke)))
    });
    let failed = |error: AppError| {
        let message = (reading.text)("TAE_Data_Failed_To_Read_Source", &[path.as_str()]);
        AppError { details: Some(format!("{message}\n{}", error.details.unwrap_or_default())), ..error }
    };
    let read = read.map_err(failed)?;
    // It was there when it was listed. A save would take an empty list for the wish to remove every time act
    if read.is_empty() && !merged.exists(&path) {
        return Err(failed(merged.missing(&path)));
    }
    let vanilla = match vanilla {
        // What was read is the game's
        None => Some(VanillaSource::new(read.files(), *reading.format.options())),
        Some(Ok(vanilla)) => {
            // A list asks for this under a lock
            vanilla.prepare(&read.files(), &check)?;
            Some(vanilla)
        }
        Some(Err(error)) => {
            tracing::error!("{}: {error}", (reading.text)("TAE_Vanilla_Read_Failed", &[&name]));
            None
        }
    };
    let entries = cx.read(|project| with_ids(project, read.id_count(), |ids| read.into_entries(ids)))?;
    let mut opened = Some((entries, vanilla));
    cx.edit(|project| {
        if project.parts.get::<TimeActBanks>()?.source(source)?.open().is_some() {
            return Ok(());
        }
        let (entries, vanilla) = opened.take().ok_or_else(|| AppError::internal("A source was opened twice"))?;
        let doc = project.open_doc(DocKey::new(EDITOR, path.as_str()), UnsavedRule::AnyEdit)?;
        let mut open = OpenSource::new(doc, entries);
        if let Some(vanilla) = vanilla {
            open.set_vanilla(vanilla.into());
        }
        project.parts.get_mut::<TimeActBanks>()?.set_open(source, open);
        announce(project, vec![doc]);
        Ok(())
    })
}

/// More is known now, for the fields of other editors that name an animation.
fn announce(project: &Project, docs: Vec<DocId>) {
    let (project_id, version) = (project.id, project.next_version());
    let changed = DocChanged { project: project_id, cause: Cause::Replace, version, docs, ids: ChangedIds::All };
    project.emit(Event::DocChanged(changed));
}

/// The time acts of a source as they are in the project, without opening it. Their ids are none of the project.
pub(crate) fn read_copy(
    files: &ProjectFiles,
    path: &VfsPath,
    rules: SourceRules,
    reading: &Reading,
    check: &(dyn Fn() -> Result<()> + Sync),
) -> Result<Vec<TimeActEntry>> {
    let read = ReadSource::read(files.fs(), path, rules, reading, check)?;
    let count = u32::try_from(read.id_count()).map_err(|error| AppError::internal(error.to_string()))?;
    Ok(read.into_entries(&mut Ids::new(0..count)))
}

fn read_vanilla(files: &ProjectFiles, path: &VfsPath, rules: SourceRules, reading: &Reading) -> Result<VanillaSource> {
    if !files.vanilla().exists(path) {
        return Ok(VanillaSource::default());
    }
    let read = read_time_acts(files.vanilla(), path, rules, &reading.format)?;
    Ok(VanillaSource::new(read, *reading.format.options()))
}

/// Lets go of a source that no view shows any more. One with unsaved changes stays open, and one that was ever edited too,
/// because the undo history needs its objects. Gives whether it was closed.
pub fn release_source(project: &mut Project, source: u32) -> Result<bool> {
    let banks = project.parts.get::<TimeActBanks>()?;
    let doc = banks.source(source)?.open().map(|open| open.doc);
    let Some(doc) = doc.filter(|_| banks.can_close(source)) else { return Ok(false) };
    // Also while a save runs: it copes with a document that is gone
    project.close_doc(doc)?;
    project.parts.get_mut::<TimeActBanks>()?.set_closed(source);
    Ok(true)
}

/// After a save of one source, for the edits in others, such as those of a mass edit.
fn others_unsaved(editor: &TimeActEditor, project: &Project) -> Option<String> {
    let unsaved = editor.unsaved(project);
    if unsaved.is_empty() {
        return None;
    }
    let mut names: Vec<_> = unsaved.iter().take(5).map(|file| file.name.as_str()).collect();
    if unsaved.len() > names.len() {
        names.push("...");
    }
    let text = text_of(project.shared.get::<Localization>());
    Some(text("TAE_Editor_Save_Other_Sources_Unsaved", &[&unsaved.len().to_string(), &names.join(", ")]))
}

pub struct TimeActEditor;

impl Editor for TimeActEditor {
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
            tracing::error!("The time acts weren't closed: {error}");
        }
    }

    fn unsaved(&self, project: &Project) -> Vec<UnsavedFile> {
        let Ok(banks) = project.parts.get::<TimeActBanks>() else { return Vec::new() };
        let text = text_of(project.shared.get::<Localization>());
        let documents = project.documents();
        let open = banks.all_sources().filter_map(|source| Some((source, source.open()?.doc)));
        open.filter(|(_, doc)| documents.is_unsaved(*doc))
            .map(|(source, doc)| UnsavedFile {
                editor: EDITOR.to_owned(),
                name: source.display_name(&text),
                doc: Some(doc),
            })
            .collect()
    }

    fn reveal(&self, project: &mut Project, view: u32, objects: &[u32]) {
        tae_edit::reveal(project, view, objects);
    }

    fn navigate(&self, project: &mut Project, command: &[&str]) -> Result<()> {
        tae_edit::navigate(project, command)
    }

    fn save(&self, cx: &TaskContext, scope: SaveScope) -> Result<SaveReport> {
        let mut issues = Vec::new();
        let mut report = sb_edit::save(cx, |project| {
            issues = save_issues(project, scope)?;
            pending_files(project, scope)
        })?;
        report.warnings.extend(issues.into_iter().map(|issue| issue.message));
        if let SaveScope::Current { .. } = scope {
            report.warnings.extend(cx.read(|project| Ok(others_unsaved(self, project)))?);
        }
        Ok(report)
    }

    fn mark_unsaved(&self, project: &mut Project) {
        let docs: Vec<_> = project.documents().of(EDITOR).map(|(doc, _)| doc).collect();
        if let Ok(banks) = project.parts.get_mut::<TimeActBanks>() {
            banks.touch_all();
        }
        for doc in docs {
            project.mark_unsaved(doc);
        }
    }
}
