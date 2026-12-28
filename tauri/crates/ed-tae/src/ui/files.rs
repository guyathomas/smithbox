//! Duplicated time acts, and time acts and animations from and to files (`TimeActSelectionWindow.cs`,
//! `TimeActAnimationSelectionWindow.cs`).
//!
//! A task that would replace something asks first: its answer says what about, and it does nothing until it is started again
//! with the user's word for it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sb_contract::{Action, AppError, Project, Registry, Result, TaskContext};
use sb_edit::{Compound, Edit};
use sb_project::project_model::ProjectModel;
use sb_scripts::tae::{AnimMiniHeader, Tae};
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::lists::listed;
use super::{info, words};
use crate::tae_data::{
    prepare_files, with_ids, Animation, AnimationFiles, AnimationFilesOf, BinderFormat, DuplicatedFiles, MovedFiles,
    ParsedTimeAct, PendingAnimationFile, Reading, TimeAct, TimeActBanks, TimeActEntry, TimeActFile, TimeActSource,
};
use crate::tae_edit::actions::{described, AddTimeAct, ImportAnimationFile, ReplaceTimeAct};
use crate::tae_edit::{history, TimeActViews};

pub(super) fn register(r: &mut Registry) {
    r.task("tae/time-act/duplicate", |cx: TaskContext, args: DuplicateTimeAct| duplicate(&cx, args));
    r.task("tae/time-act/import", |cx: TaskContext, args: ImportTimeAct| import_time_act(&cx, &args));
    r.task("tae/time-act/export", |cx: TaskContext, args: ExportTimeAct| export_time_act(&cx, args));
    r.task("tae/animation/import", |cx: TaskContext, args: ImportAnimation| import_animation(&cx, &args));
    r.task("tae/animation/export", |cx: TaskContext, args: ExportAnimations| export_animations(&cx, &args));
}

fn run(project: &mut Project, view: u32, action: Box<dyn Action>) -> Result<()> {
    project.take_back()?;
    project.parts.get::<TimeActViews>()?.get(view)?;
    project.execute(history(view), action).map(drop)
}

/// The error with what failed before it, for the user.
fn because(message: String, error: &AppError) -> AppError {
    AppError { message: format!("{message}\n{}", error.message), ..error.clone() }
}

/// Reading the files of a source takes a while, so it is done outside of the lock.
pub(crate) struct Files {
    of: AnimationFilesOf,
    project: sb_project::vfs::ProjectFiles,
    format: BinderFormat,
}

impl Files {
    pub(crate) fn of(project: &Project, source: &TimeActSource) -> Result<Self> {
        let files = project.parts.get::<ProjectModel>()?.files.clone();
        Ok(Self { of: AnimationFilesOf::new(source), project: files, format: Reading::of(project)?.format })
    }

    pub(crate) fn open(self, with_shared_sets: bool) -> Result<AnimationFiles> {
        self.of.open(self.project.fs(), &self.format, with_shared_sets)
    }
}

fn no_category() -> AppError {
    AppError::conflict("The source has changed since. Please try again")
}

/// A time act that isn't in the binder yet.
fn new_entry(project: &Project, file: TimeActFile, parsed: Option<ParsedTimeAct>) -> Result<TimeActEntry> {
    with_ids(project, TimeActEntry::id_count(parsed.as_ref()), |ids| {
        let uid = ids.take();
        TimeActEntry::added(uid, file, parsed.map(|parsed| TimeAct::new(parsed, ids)))
    })
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateTimeAct {
    pub view: u32,
    pub time_act: u32,
}

/// Adds a copy in the next free category. The animation files it uses go with it, renamed to its category, so that it has
/// animations of its own.
fn duplicate(cx: &TaskContext, args: DuplicateTimeAct) -> Result<()> {
    let (file, mut parsed, category, files, (rules, source_name)) = cx.read(|project| {
        let (source, entry) = project.parts.get::<TimeActBanks>()?.find_entry(args.time_act)?;
        let category = source.free_category(entry);
        let file = entry.file.sibling(&source.rules.time_act_name(category), category, entry.bytes()?);
        let parsed = entry.time_act.as_ref();
        let parsed =
            parsed.map(|time_act| ParsedTimeAct { data: time_act.to_file(), compression: time_act.compression });
        let files = Files::of(project, source)?;
        Ok((file, parsed, (entry.file.category, category), files, (source.rules, source.name.clone())))
    })?;
    let moved = parsed.as_mut().map(|parsed| MovedFiles::retarget(&mut parsed.data, rules, category.0, category.1));
    let moved = moved.unwrap_or_default();
    let with_files = match moved.is_empty() {
        true => Ok(DuplicatedFiles::default()),
        false => files.open(false).and_then(|files| prepare_files(&moved, &files)),
    };
    let mut made = Some((file, parsed));
    cx.uncancellable().edit(|project| {
        let files = with_files.as_ref();
        if let Err(error) = files {
            let message = words(project, "TAE_AnimationWindow_Read_Failed", &[&source_name]);
            tracing::error!("{message}: {error}");
        }
        let nothing = DuplicatedFiles::default();
        let files = files.unwrap_or(&nothing);
        let (source, entry) = project.parts.get::<TimeActBanks>()?.find_entry(args.time_act)?;
        let (source, old) = (source.uid, entry.file.name.clone());
        let is_free = project.parts.get::<TimeActBanks>()?.source(source)?;
        if is_free.entries().iter().any(|entry| entry.file.category == category.1) {
            return Err(no_category());
        }
        let (file, parsed) = made.take().ok_or_else(no_category)?;
        let new = file.name.clone();
        let entry = new_entry(project, file, parsed)?;
        let add = Box::new(AddTimeAct::new(project, args.view, source, entry)?);
        if files.files.is_empty() {
            run(project, args.view, add)?;
        } else {
            // One undo takes back the time act and its files
            let name = words(project, "TAE_History_Duplicate_TimeAct_Files", &[&old, &new, &files.files.len()]);
            let mut actions: Vec<Box<dyn Action>> = Vec::new();
            for file in &files.files {
                actions.push(Box::new(ImportAnimationFile::new(project, args.view, source, file.clone())?));
            }
            actions.push(add);
            let description = described(project, name, [source]);
            run(project, args.view, Box::new(Compound::new(description, actions)))?;
        }
        info(project, "TAE_SelectionWindow_Duplicated", &[&old, &new]);
        let (copied, kept, missing, retargeted) = (files.files.len(), files.kept, files.missing, moved.retargeted);
        if files.is_shared_set {
            info(project, "TAE_Duplicate_Files_Shared_Set", &[&source_name]);
        } else if copied + kept + missing + retargeted > 0 {
            info(project, "TAE_Duplicate_Files_Done", &[&new, &copied, &retargeted, &kept, &missing]);
        }
        Ok(())
    })
}

/// What to do when the source has a time act with the name of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(rename = "ExistingTimeAct")]
pub enum Existing {
    Replace,
    /// The new one gets the next free category.
    Keep,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportTimeAct {
    pub view: u32,
    /// One of the source. The new one gets its folder, flags and compression.
    pub time_act: u32,
    /// A `.tae` file. One that is named like a time act gets that name.
    pub path: PathBuf,
    /// Null: it asks.
    pub existing: Option<Existing>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct AskedTimeActImport {
    /// The time act that the file would replace.
    pub replaces: String,
}

/// `None` when it was imported.
fn import_time_act(cx: &TaskContext, args: &ImportTimeAct) -> Result<Option<AskedTimeActImport>> {
    let shown = args.path.display().to_string();
    let read = fs::read(&args.path).map_err(AppError::from);
    let options = cx.read(|project| Ok(*Reading::of(project)?.format.options()))?;
    let read = read.and_then(|bytes| {
        let (data, compression) = sb_containers::read_file_with::<Tae>(&bytes, &options)?;
        Ok((bytes, ParsedTimeAct { data, compression }))
    });
    let mut made = Some(read);
    cx.edit(|project| {
        let failed = |error| because(words(project, "TAE_SelectionWindow_Import_Failed", &[&shown]), &error);
        let (bytes, parsed) = made.take().ok_or_else(no_category)?.map_err(failed)?;
        let banks = project.parts.get::<TimeActBanks>()?;
        let (source, entry) = banks.find_entry(args.time_act)?;
        // One of another game wouldn't be read by this one
        if let Some(time_act) = &entry.time_act {
            let (old, new) = (&time_act.data, &parsed.data);
            if (old.format, old.big_endian) != (new.format, new.big_endian) {
                let formats = (format!("{:?}", new.format), format!("{:?}", old.format));
                let key = "TAE_SelectionWindow_Import_Wrong_Format";
                return Err(AppError::invalid(words(project, key, &[&shown, &formats.0, &formats.1])));
            }
        }
        let name = args.path.file_stem().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        let named = source.rules.category_of_name(&name);
        let existing = named.and_then(|category| source.entries().iter().find(|entry| entry.file.category == category));
        let bytes: Arc<[u8]> = bytes.into();
        let sibling =
            |of: &TimeActEntry, category| of.file.sibling(&source.rules.time_act_name(category), category, bytes);
        let (source_id, view) = (source.uid, args.view);
        let (action, name): (Box<dyn Action>, _) = match (existing, args.existing) {
            (Some(existing), None) => {
                return Ok(Some(AskedTimeActImport { replaces: existing.file.name.clone() }));
            }
            (Some(existing), Some(Existing::Replace)) => {
                let file =
                    TimeActFile { name: existing.file.name.clone(), ..sibling(existing, existing.file.category) };
                let (old, name) = (existing.uid, file.name.clone());
                (Box::new(ReplaceTimeAct::new(project, view, old, new_entry(project, file, Some(parsed))?)?), name)
            }
            (existing, _) => {
                let category = match (existing, named) {
                    (None, Some(category)) => category,
                    (existing, _) => source.free_category(existing.unwrap_or(entry)),
                };
                let file = sibling(entry, category);
                let name = file.name.clone();
                (Box::new(AddTimeAct::new(project, view, source_id, new_entry(project, file, Some(parsed))?)?), name)
            }
        };
        run(project, view, action)?;
        info(project, "TAE_SelectionWindow_Imported", &[&shown, &name]);
        Ok(None)
    })
}

/// What came of an export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind")]
pub enum Exported {
    /// The folder of the settings isn't there. The user has to choose one.
    NoFolder,
    /// These files are there already. With `overwrite` they are written over. `path` is the file, or the folder of several.
    Exists {
        count: usize,
        path: String,
    },
    Done {
        count: usize,
    },
}

/// Where a source's files go: every character has an `a000`.
fn export_folder(project: &Project, source: &TimeActSource) -> Option<PathBuf> {
    let settings = project.shared.get::<Settings>();
    let folder = Path::new(&settings.time_act_editor.TimeActEditor_Export_Directory);
    (!folder.as_os_str().is_empty() && folder.is_dir()).then(|| folder.join(&source.name))
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)?;
    Ok(fs::write(path, bytes)?)
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExportTimeAct {
    pub time_act: u32,
    pub overwrite: bool,
}

/// Writes a time act as it is now, saved or not.
fn export_time_act(cx: &TaskContext, args: ExportTimeAct) -> Result<Exported> {
    let found = cx.read(|project| {
        let (source, entry) = project.parts.get::<TimeActBanks>()?.find_entry(args.time_act)?;
        let folder = export_folder(project, source);
        let path = folder.map(|folder| folder.join(format!("{}.tae", entry.file.name)));
        path.map(|path| Ok((path, entry.bytes()?))).transpose()
    })?;
    let Some((path, bytes)) = found else { return Ok(Exported::NoFolder) };
    let shown = path.display().to_string();
    if !args.overwrite && path.exists() {
        return Ok(Exported::Exists { count: 1, path: shown });
    }
    let written = write(&path, &bytes);
    cx.uncancellable().read(|project| {
        written.map_err(|error| because(words(project, "TAE_SelectionWindow_Export_Failed", &[&shown]), &error))?;
        info(project, "TAE_SelectionWindow_Exported", &[&shown]);
        Ok(Exported::Done { count: 1 })
    })
}

/// What the import of an animation asks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum AskedImport {
    /// The animation has a file.
    Replace,
    /// The file needs types that the character doesn't have.
    OtherTypes,
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ImportAnimation {
    pub view: u32,
    pub animation: u32,
    /// A `.hkx` file.
    pub path: PathBuf,
    /// What the user said yes to.
    pub confirmed: Vec<AskedImport>,
}

/// Imports a file as the motion of an animation, under the animation's own ID. The next save writes it. `None` when it was
/// imported.
fn import_animation(cx: &TaskContext, args: &ImportAnimation) -> Result<Option<AskedImport>> {
    let (files, id, name, source, source_name) = cx.read(|project| {
        let (source, entry, animation) = project.parts.get::<TimeActBanks>()?.find_animation(args.animation)?;
        let (id, name) = (entry.full_id(source.rules, animation), source.animation_name(entry, animation));
        Ok((Files::of(project, source)?, id, name, source.uid, source.name.clone()))
    })?;
    let say = |key: &str, arguments: &[&dyn sb_settings::localization::Argument]| {
        cx.read(|project| Ok(words(project, key, arguments)))
    };
    let shown = args.path.display().to_string();
    let failed = say("TAE_AnimationWindow_Import_Failed", &[&shown])?;
    let bytes = fs::read(&args.path).map_err(|error| because(failed.clone(), &error.into()))?;
    if bytes.is_empty() {
        return Err(AppError::invalid(failed));
    }
    let failed = say("TAE_AnimationWindow_Read_Failed", &[&source_name])?;
    let failed = |error: AppError| because(failed.clone(), &error);
    let files = files.open(false).map_err(failed)?;
    // A variant that plays the animations of another character would stop doing so with one of its own
    if files.is_of_character() && files.is_empty() {
        return Err(AppError::refused(say("TAE_AnimationWindow_Import_Shared_Set", &[&source_name])?));
    }
    let asks = |question| !args.confirmed.contains(&question);
    if files.contains(id) && asks(AskedImport::Replace) {
        return Ok(Some(AskedImport::Replace));
    }
    let binders = files.home_of(id);
    if asks(AskedImport::OtherTypes) && files.lacks_types(&bytes, &binders).map_err(failed)? {
        return Ok(Some(AskedImport::OtherTypes));
    }
    let places: Vec<_> = binders.iter().map(ToString::to_string).collect();
    let file = Arc::new(PendingAnimationFile { id, bytes, binders });
    cx.edit(|project| {
        let action = ImportAnimationFile::new(project, args.view, source, file.clone())?;
        run(project, args.view, Box::new(action))?;
        info(project, "TAE_AnimationWindow_Imported", &[&shown, &name, &places.join(", ")]);
        // The game plays the motion that the animation points to, which can be another
        let (source, entry, animation) = project.parts.get::<TimeActBanks>()?.find_animation(args.animation)?;
        let target = played(source, entry, animation, None);
        if target != id {
            let other = source.rules.animation_name(target);
            info(project, "TAE_AnimationWindow_Import_Uses_Other", &[&name, &other]);
        }
        Ok(None)
    })
}

/// Animations can import ones that import others, but not without end.
const MOST_IMPORTS: usize = 8;

/// The full ID of the file that an animation plays. Without the files only its own import is followed.
fn played(source: &TimeActSource, entry: &TimeActEntry, animation: &Animation, files: Option<&AnimationFiles>) -> i64 {
    let (mut entry, mut animation) = (entry, animation);
    let mut first = None;
    for _ in 0..MOST_IMPORTS {
        let id = entry.full_id(source.rules, animation);
        let clip = match &animation.data.mini_header {
            AnimMiniHeader::Standard(header) if header.imports_hkx => header.import_hkx_source_anim_id.into(),
            AnimMiniHeader::Standard(_) => id,
            AnimMiniHeader::ImportOtherAnim { import_from_anim_id, .. } => (*import_from_anim_id).into(),
        };
        // C# takes a negative one for none
        first = first.filter(|first| *first >= 0).or(Some(clip));
        if files.is_none_or(|files| files.contains(clip)) {
            return clip;
        }
        let next = source.find_animation(clip).filter(|_| clip != id);
        let Some(next) = next else { break };
        (entry, animation) = (next.0, next.1);
    }
    first.unwrap_or_default()
}

#[derive(Debug, Clone, Deserialize, TS)]
pub struct ExportAnimations {
    pub view: u32,
    /// Null: all of the view's time act that the filter leaves.
    pub animation: Option<u32>,
    pub filter: String,
    pub exact: bool,
    pub overwrite: bool,
}

/// Writes the files that animations play, imported ones too. Those that play the same share its file.
fn export_animations(cx: &TaskContext, args: &ExportAnimations) -> Result<Exported> {
    let found = cx.read(|project| {
        let animations = match args.animation {
            Some(animation) => vec![animation],
            None => listed(project, args.view, &args.filter, args.exact)?,
        };
        let Some(first) = animations.first() else { return Ok(None) };
        let source = project.parts.get::<TimeActBanks>()?.find_animation(*first)?.0;
        let failed = words(project, "TAE_AnimationWindow_Read_Failed", &[&source.name]);
        Ok(Some((animations, export_folder(project, source), Files::of(project, source)?, failed)))
    })?;
    let Some((animations, folder, files, failed)) = found else { return Ok(Exported::Done { count: 0 }) };
    let Some(folder) = folder.map(|folder| folder.join("hkx")) else { return Ok(Exported::NoFolder) };
    let files = files.open(true).map_err(|error| because(failed, &error))?;
    cx.check()?;

    let (ids, missing) = cx.read(|project| {
        let banks = project.parts.get::<TimeActBanks>()?;
        let (mut ids, mut missing) = (indexmap::IndexSet::new(), Vec::new());
        for animation in &animations {
            // It can have been deleted meanwhile
            let Ok((source, entry, animation)) = banks.find_animation(*animation) else { continue };
            let id = played(source, entry, animation, Some(&files));
            match files.contains(id) {
                true => drop(ids.insert(id)),
                false => missing.push(source.animation_name(entry, animation)),
            }
        }
        let messages = missing.iter().map(|name| words(project, "TAE_AnimationWindow_No_Animation_File", &[name]));
        Ok((ids, messages.collect::<Vec<_>>()))
    })?;
    let exports: Vec<_> = ids.into_iter().map(|id| (folder.join(files.file_name(id)), id)).collect();
    let existing = exports.iter().filter(|(path, _)| path.exists()).count();
    if existing > 0 && !args.overwrite {
        let path = if exports.len() == 1 { &exports[0].0 } else { &folder };
        return Ok(Exported::Exists { count: existing, path: path.display().to_string() });
    }
    match (&missing[..], &exports[..]) {
        // For one it is the answer
        ([message], []) if animations.len() == 1 => return Err(AppError::not_found(message.clone())),
        _ => missing.iter().for_each(|message| tracing::error!("{message}")),
    }
    let mut count = 0;
    for (at, (path, id)) in exports.iter().enumerate() {
        cx.progress(at, exports.len())?;
        let written = files.read(*id).and_then(|bytes| bytes.map(|bytes| write(path, &bytes)).transpose());
        match written {
            Ok(written) => count += usize::from(written.is_some()),
            Err(error) => {
                let shown = path.display().to_string();
                let message = cx.read(|project| Ok(words(project, "TAE_AnimationWindow_Export_Failed", &[&shown])))?;
                if exports.len() == 1 {
                    return Err(because(message, &error));
                }
                tracing::error!("{message}: {error}");
            }
        }
    }
    cx.read(|project| {
        match &exports[..] {
            [] => {}
            [(path, _)] => info(project, "TAE_AnimationWindow_Exported", &[&path.display().to_string()]),
            _ => info(project, "TAE_AnimationWindow_Exported_All", &[&count, &folder.display().to_string()]),
        }
        Ok(Exported::Done { count })
    })
}
