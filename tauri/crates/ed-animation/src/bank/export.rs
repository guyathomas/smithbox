//! Puts the work into the anibnds.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use parking_lot::Mutex;
use rayon::prelude::*;
use sb_anim::ClipFormat;
use sb_clip::editable::EditableClip;
use sb_containers::{Binder, BinderFile, Bnd3, Bnd4, DcxType};
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_edit::{Edit, PendingFile, Replaced, SaveFiles};
use sb_io::SoulsFile;
use sb_project::project_model::compress_for_save;
use sb_project::vfs::{Text, VfsPath};
use sb_resources::animation_data::{find_nested_anibnd, uses_legacy_binders, ModelKind};
use sb_settings::localization::Argument;

use super::character::{AnimationCharacter, ClipSource, Origin};
use super::opening::{open, Open};
use super::{opened, saving, AnimationBank, OpenCharacter, Version};

/// What an export did.
#[derive(Debug, Clone, Default)]
pub struct Exported {
    /// The files that were written.
    pub binders: Vec<VfsPath>,
    /// Messages for the user.
    pub failures: Vec<String>,
    /// Such as clips that a spline holds less exactly.
    pub warnings: Vec<String>,
}

/// The work on the clips of one file.
struct Job {
    character: Arc<AnimationCharacter>,
    path: VfsPath,
    clips: Vec<Version>,
    deleted: Vec<Arc<ClipSource>>,
    text: Text,
}

/// What came of it.
#[derive(Default)]
struct Outcome {
    exported: Vec<(u32, Arc<EditableClip>)>,
    failures: Vec<String>,
}

/// Puts the work of every clip that wasn't exported yet into its anibnd, with the keys baked in, and takes the deleted clips
/// out. The anibnds are read again before, so that what others changed in them stays. The work files are saved too, so that the
/// keys can still be edited. Then the character is opened again, unless something failed. Nothing before it can be undone.
pub fn export(cx: &TaskContext) -> Result<Exported> {
    let outcome = Arc::new(Mutex::new(Outcome::default()));
    let shared = outcome.clone();
    let written = Arc::new(Mutex::new(Vec::new()));
    let noted = written.clone();
    let report = sb_edit::save(cx, move |project| {
        let open = opened(project)?;
        let binders = open.unexported_binders().into_iter();
        Ok(binders.map(|path| pending_file(open, path, &shared, &noted)).collect())
    })?;
    // From here on the anibnds are written, and the work files have to say so
    let cx = &cx.uncancellable();
    let binders = std::mem::take(&mut *written.lock());
    let mut failures = std::mem::take(&mut outcome.lock().failures);
    let warnings = report.warnings;
    let whole = |error: &AppError| match &error.details {
        Some(details) => format!("{}: {details}", error.message),
        None => error.message.clone(),
    };
    failures.extend(report.failed.iter().map(|file| whole(&file.error)));
    if binders.is_empty() {
        return Ok(Exported { binders, failures, warnings });
    }

    // Undoing a deletion would list a clip that isn't in any file
    cx.edit(|project| {
        let doc = opened(project)?.doc;
        project.replace(&[doc], |_| Ok(Replaced::Unsaved))
    })?;
    let saved = sb_edit::save(cx, |project| saving::pending_files(project, true))?;
    failures.extend(saved.failed.iter().map(|file| whole(&file.error)));
    if failures.is_empty() {
        let again = cx.read(|project| {
            let open = opened(project)?;
            let (name, kind) = (open.character.name.clone(), Some(open.character.kind));
            Ok(Open { name, kind, discard: false, clip: None })
        })?;
        match open(cx, &again) {
            // The user went on editing meanwhile
            Err(error) if error.code == sb_contract::ErrorCode::Conflict => {}
            result => result?,
        }
    }
    Ok(Exported { binders, failures, warnings })
}

fn pending_file(
    open: &OpenCharacter,
    path: VfsPath,
    outcome: &Arc<Mutex<Outcome>>,
    written: &Arc<Mutex<Vec<VfsPath>>>,
) -> PendingFile {
    let words = open.character.format.words.clone();
    let text: Text = Arc::new(move |key, arguments| {
        let arguments: Vec<_> = arguments.iter().map(|argument| argument as &dyn Argument).collect();
        words.format(key, &arguments)
    });
    let is_here = |source: &ClipSource| source.binder == path;
    let is_wanted = |version: &&Version| is_here(&version.source) && open.state(version.source.id).is_unexported;
    let job = Job {
        character: open.character.clone(),
        clips: open.edited.values().filter(is_wanted).cloned().collect(),
        deleted: open.deleted.iter().filter(|source| is_here(source)).cloned().collect(),
        path: path.clone(),
        text,
    };
    let (doc, name) = (open.doc, path.as_str().to_owned());
    let removed: HashSet<_> = job.deleted.iter().map(|source| source.id).collect();
    let (outcome, written, noted) = (outcome.clone(), written.clone(), path.clone());
    let shared = outcome.clone();
    // The document stays unsaved: it is about the work files
    PendingFile::new(name, Vec::new(), vec![path], move |files| {
        // A held export must run again to update the work manifest and retire obsolete undo steps.
        let review = files.files().review_write(std::slice::from_ref(&job.path))?;
        let (data, done) = job.build(files).map_err(|error| {
            let message = (job.text)("ANIM_Save_Failed", &[job.path.as_str()]);
            AppError { message, ..error.clone().with_details(error.to_string()) }
        })?;
        if let Some(data) = data {
            files.write_reviewed(review, &[(&job.path, &data)])?;
            written.lock().push(noted);
        }
        let mut outcome = shared.lock();
        outcome.exported.extend(done.exported);
        outcome.failures.extend(done.failures);
        Ok(())
    })
    .on_saved(move |project| note(project, doc, &outcome, &removed))
}

fn note(project: &mut Project, doc: sb_contract::DocId, outcome: &Mutex<Outcome>, removed: &HashSet<u32>) {
    AnimationBank::sources_changed(project);
    let Ok(bank) = project.parts.get_mut::<AnimationBank>() else { return };
    if let Some(open) = bank.open.as_mut().filter(|open| open.doc == doc) {
        open.exported.extend(std::mem::take(&mut outcome.lock().exported));
        open.deleted.retain(|source| !removed.contains(&source.id));
    }
}

impl Job {
    /// The file with the work in it. `None` when it has no anibnd any more, or nothing could be put in.
    fn build(&self, files: &SaveFiles) -> Result<(Option<Vec<u8>>, Outcome)> {
        let fs = files.files().fs();
        let path = self.path.as_str();
        let failed =
            |key: &str| Ok((None, Outcome { failures: vec![(self.text)(key, &[path])], ..Outcome::default() }));
        let Some(data) = fs.try_read(&self.path)? else { return failed("ANIM_Save_Missing_Binder") };
        if self.character.kind == ModelKind::Character {
            let mut binder = self.open(&data)?;
            let outcome = self.change(&mut binder, files)?;
            let data = if self.has_changed(&outcome) { Some(self.write(&binder)?) } else { None };
            return Ok((data, outcome));
        }
        let mut container = self.open(&data)?;
        let names = container.files().iter().map(|file| file.name.as_deref().unwrap_or_default());
        let Some(nested) = find_nested_anibnd(names, &self.character.name) else {
            return failed("ANIM_Save_Missing_Nested");
        };
        let mut binder = self.open(&container.files()[nested].bytes)?;
        let outcome = self.change(&mut binder, files)?;
        if !self.has_changed(&outcome) {
            return Ok((None, outcome));
        }
        container.files_mut()[nested].bytes = self.write(&binder)?;
        Ok((Some(self.write(&container)?), outcome))
    }

    fn has_changed(&self, outcome: &Outcome) -> bool {
        !outcome.exported.is_empty() || !self.deleted.is_empty()
    }

    fn change(&self, binder: &mut Whole, files: &SaveFiles) -> Result<Outcome> {
        let mut outcome = Outcome::default();
        let options = &self.character.format.options;
        let by_id: HashMap<_, _> = {
            let files = binder.files().iter().enumerate().rev();
            files.map(|(index, file)| (file.id, index)).collect()
        };
        let base_of = |source: &ClipSource| by_id.get(&source.in_file().binder_id).map(|index| &binder.files()[*index]);
        let write = |version: &Version| -> Result<Option<(BinderFile, ClipFormat, usize, f64)>> {
            let source = &version.source;
            let Some(base) = base_of(source) else { return Ok(None) };
            let (plain, compression) = sb_containers::unwrap_dcx(&base.bytes, options)?;
            let Origin::File(index) = source.in_file().origin else { return Ok(None) };
            let compendium = self.character.package.compendium(index);
            let reader = &self.character.format.reader;
            let (data, written) = version.clip.write(reader, &plain, compendium, ClipFormat::Auto, None)?;
            let size = data.len();
            let data = compress_for_save(data, compression, &self.text)?;
            let file = BinderFile::new(base.flags, source.binder_id, Some(source.file_name.clone()), data);
            Ok(Some((file, written.format, size, written.worst_error_ratio)))
        };
        let written: Vec<_> = self.clips.par_iter().map(write).collect::<Result<_>>()?;

        let path = self.path.as_str();
        let mut ids = HashSet::new();
        for (version, file) in self.clips.iter().zip(written) {
            let name = version.source.name.as_str();
            let Some((file, format, size, error)) = file else {
                outcome.failures.push((self.text)("ANIM_Save_Missing_File", &[name, path]));
                continue;
            };
            ids.insert(file.id);
            match by_id.get(&file.id) {
                Some(index) => binder.files_mut()[*index].bytes = file.bytes,
                // Behind the others, so that the indices still fit
                None => binder.files_mut().push(file),
            }
            outcome.exported.push((version.source.id, version.clip.clone()));
            let format_name = if format == ClipFormat::Spline { "Spline" } else { "Interleaved" };
            tracing::info!("{}", (self.text)("ANIM_Save_Clip_Written", &[name, format_name, &size.to_string()]));
            // Some games only have splines, and one that is less exact is written all the same
            if format == ClipFormat::Spline && error > 1.0 {
                files.warn((self.text)("ANIM_Save_Clip_Over_Tolerance", &[name, &format!("{error:.2}")]));
            }
        }
        // Last, because a renamed clip is made from the file of the old one. A new clip can have the ID of a deleted one
        for source in &self.deleted {
            let count = binder.files().len();
            binder.files_mut().retain(|file| file.id != source.binder_id || ids.contains(&file.id));
            if binder.files().len() < count {
                tracing::info!("{}", (self.text)("ANIM_Save_Clip_Removed", &[&source.name, path]));
            }
        }
        if ids.iter().any(|id| !by_id.contains_key(id)) {
            binder.files_mut().sort_by_key(|file| file.id);
        }
        Ok(outcome)
    }

    fn open(&self, data: &[u8]) -> Result<Whole> {
        let format = &self.character.format;
        let (plain, compression) = sb_containers::unwrap_dcx(data, &format.options)?;
        let content = if uses_legacy_binders(format.game) {
            Content::Bnd3(sb_containers::read_file_with(&plain, &format.options)?.0)
        } else {
            Content::Bnd4(sb_containers::read_file_with(&plain, &format.options)?.0)
        };
        Ok(Whole { content, compression })
    }

    /// With the compression it had.
    fn write(&self, binder: &Whole) -> Result<Vec<u8>> {
        let data = match &binder.content {
            Content::Bnd3(binder) => binder.to_bytes()?,
            Content::Bnd4(binder) => binder.to_bytes()?,
        };
        compress_for_save(data, binder.compression, &self.text)
    }
}

/// A binder with all of its files, to be changed.
struct Whole {
    content: Content,
    compression: DcxType,
}

enum Content {
    Bnd3(Bnd3),
    Bnd4(Bnd4),
}

impl Whole {
    fn files(&self) -> &[BinderFile] {
        match &self.content {
            Content::Bnd3(binder) => binder.files(),
            Content::Bnd4(binder) => binder.files(),
        }
    }

    fn files_mut(&mut self) -> &mut Vec<BinderFile> {
        match &mut self.content {
            Content::Bnd3(binder) => binder.files_mut(),
            Content::Bnd4(binder) => binder.files_mut(),
        }
    }
}
