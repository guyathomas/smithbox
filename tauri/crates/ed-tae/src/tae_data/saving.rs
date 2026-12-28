//! Writes the time acts and the imported animation files (`TimeActContainerWrapper.SaveTimeActs`). A binder is read again
//! and only what changed is replaced in it.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use sb_containers::binder::FileFlags;
use sb_containers::{BinderFile, DcxType};
use sb_contract::{AppError, InFile, Project, ProjectType, Result, SaveScope};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::{Text, VfsPath};
use sb_settings::{Localization, Settings};

use super::assets::TimeActAssets;
use super::binders::{folder_of, paths_of, AnyBinder, BinderFormat};
use super::model::{TimeActEntry, TimeActFile};
use super::rules::{contains_ignoring_case, SourceRules};
use super::save_check::{check_before_save, SaveIssue};
use super::sources::{Mark, OpenSource, PendingAnimationFile, StoredActs, StoredClips, TimeActBanks, TimeActSource};
use super::text_of;

/// The open sources that a save writes: the unsaved ones. With `Current` only that which the view shows, and that one also
/// without changes when `TimeActEditor_Allow_Unmodified_Save` is on: with `All`, every anibnd would be written again.
struct Due<'a> {
    sources: Vec<(&'a TimeActSource, &'a OpenSource)>,
    always: bool,
}

impl<'a> Due<'a> {
    fn new(project: &'a Project, scope: SaveScope) -> Result<Self> {
        let banks = project.parts.get::<TimeActBanks>()?;
        let (sources, always): (Vec<_>, _) = match scope {
            SaveScope::Current { view } => {
                let shown = banks.shown(view).and_then(|source| banks.source(source).ok());
                let settings = project.shared.get::<Settings>();
                (shown.into_iter().collect(), settings.time_act_editor.TimeActEditor_Allow_Unmodified_Save)
            }
            SaveScope::All => (banks.all_sources().collect(), false),
        };
        // The document says it, and not the source: a value that was only shown while it was dragged changes the source too
        let documents = project.documents();
        let is_due = |source: &(&TimeActSource, &OpenSource)| {
            documents.is_unsaved(source.1.doc) || always && source.1.can_save_unmodified()
        };
        let open = sources.into_iter().filter_map(|source| Some((source, source.open()?)));
        Ok(Self { sources: open.filter(is_due).collect(), always })
    }
}

/// The problems in what a save is about to write, for the user. It goes on nevertheless: whoever can ask does so before, with
/// [`check_before_save`].
pub fn save_issues(project: &Project, scope: SaveScope) -> Result<Vec<SaveIssue>> {
    let groups = &project.parts.get::<TimeActAssets>()?.groups;
    let text = text_of(project.shared.get::<Localization>());
    let due = Due::new(project, scope)?.sources.into_iter();
    Ok(due.flat_map(|(source, _)| check_before_save(source, groups, &text)).collect())
}

/// The files of the sources that a save writes.
pub fn pending_files(project: &Project, scope: SaveScope) -> Result<Vec<PendingFile>> {
    let Due { sources, always } = Due::new(project, scope)?;
    let settings = project.shared.get::<Settings>();
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let deflate = game == ProjectType::ER && settings.time_act_editor.TimeActEditor_Save_Krak_As_Deflate;
    let format = BinderFormat::new(game, &settings);
    let text = text_of(project.shared.get::<Localization>());
    let jobs = sources.into_iter().map(|(source, open)| {
        let save = Save {
            source: source.uid,
            path: source.path.clone(),
            rules: source.rules,
            format,
            deflate,
            text: text.clone(),
            writes_time_acts: open.has_changed_entries() || always && open.can_save_unmodified(),
            entries: source.entries().to_vec(),
            stored: open.stored.clone(),
            reviewed: source.pending().keys().filter_map(|id| Some((*id, open.reviewed.get(id)?.clone()))).collect(),
            structure: open.structure(),
            pending: source.pending().values().cloned().collect(),
        };
        (source.display_name(&text), open.doc, save)
    });
    jobs.map(|(name, doc, save)| {
        let paths = save.paths().iter().map(paths_of).collect::<Result<Vec<_>>>()?.concat();
        let save = Arc::new(save);
        let written = Arc::new(OnceLock::new());
        let (saved, saved_bytes) = (save.clone(), written.clone());
        let write = move |files: &SaveFiles| {
            let bytes = save.write(files)?;
            written.set(bytes).map_err(|_| AppError::internal("A source was saved twice"))
        };
        let note = move |project: &mut Project| {
            if let (Some(bytes), Ok(banks)) = (saved_bytes.get(), project.parts.get_mut::<TimeActBanks>()) {
                saved.note(banks, bytes);
            }
        };
        Ok(PendingFile::new(name, vec![doc], paths, write).on_saved(note))
    })
    .collect()
}

/// A source as it was when the save began.
struct Save {
    source: u32,
    path: VfsPath,
    rules: SourceRules,
    format: BinderFormat,
    /// Elden Ring reads deflate as well as KRAK.
    deflate: bool,
    text: Text,
    writes_time_acts: bool,
    entries: Vec<TimeActEntry>,
    stored: StoredActs,
    reviewed: HashMap<i64, StoredClips>,
    structure: Mark,
    pending: Vec<Arc<PendingAnimationFile>>,
}

impl Save {
    /// The source if its time acts changed, and the binders that the imported animation files go into. For a character
    /// these can be the anibnds split off from the source.
    fn paths(&self) -> Vec<VfsPath> {
        let mut paths = Vec::new();
        let source = self.writes_time_acts.then_some(&self.path);
        for path in source.into_iter().chain(self.pending.iter().flat_map(|file| &file.binders)) {
            if !paths.contains(path) {
                paths.push(path.clone());
            }
        }
        paths
    }

    /// Gives what each time act is now.
    fn write(&self, files: &SaveFiles) -> Result<Vec<Arc<[u8]>>> {
        let bytes = |entry: &TimeActEntry| {
            entry.bytes().map_err(|error| {
                let error = AppError::from(error);
                AppError { message: format!("{}: {}", entry.file.name, error.message), ..error }
            })
        };
        let bytes = self.entries.iter().map(bytes).collect::<Result<Vec<_>>>()?;
        // One that fails doesn't hold the others. They are written again by the next save, because the source stays unsaved
        let written: Vec<_> =
            self.paths().iter().map(|path| self.write_binder(files, path, &bytes).in_file(path.as_str())).collect();
        written.into_iter().collect::<Result<()>>()?;
        Ok(bytes)
    }

    fn write_binder(&self, files: &SaveFiles, path: &VfsPath, bytes: &[Arc<[u8]>]) -> Result<()> {
        let missing = || AppError::not_found((self.text)("MODEL_Data_Failed_To_Find_Binder", &[path.as_str()]));
        let review = files.files().review_write(&paths_of(path)?)?;
        let recovery = files.files().writes_redirected();
        let mut binder = AnyBinder::open(files.files().fs(), path, &self.format)?.ok_or_else(missing)?;
        let damaged = || AppError::internal((self.text)("TAE_Save_Compression_Failed", &[]));
        binder.change(&self.format, self.deflate, &damaged, |stored| {
            if self.writes_time_acts && *path == self.path {
                self.update_time_acts(stored, bytes, recovery)?;
            }
            for file in self.pending.iter().filter(|file| file.binders.contains(path)) {
                self.update_animation_file(stored, path, file, recovery)?;
            }
            Ok(())
        })?;
        binder.write(files, path, review, &damaged)?;
        if self.writes_time_acts && *path == self.path {
            *self.stored.lock() = self
                .entries
                .iter()
                .zip(bytes)
                .map(|(entry, bytes)| TimeActFile { bytes: bytes.clone(), ..entry.file.clone() })
                .collect();
        }
        for file in self.pending.iter().filter(|file| file.binders.contains(path)) {
            if let Some(copies) = self.reviewed.get(&file.id) {
                if let Some(copy) = copies.lock().iter_mut().find(|copy| copy.binder == *path) {
                    copy.bytes = Some(file.bytes.as_slice().into());
                }
            }
        }
        Ok(())
    }

    fn changed(&self, name: &str) -> AppError {
        AppError::conflict((self.text)("TAE_Save_Changed", &[name]))
    }

    /// Only remove members the editor actually opened or wrote. Leave additions and all untouched members as found.
    fn update_time_acts(&self, files: &mut Vec<BinderFile>, bytes: &[Arc<[u8]>], recovery: bool) -> Result<()> {
        let stored = self.stored.lock();
        let mut old = HashMap::new();
        for member in stored.iter() {
            if old.insert(member.file_id, member).is_some() {
                return Err(self.changed(&member.name));
            }
        }
        let mut ids = HashSet::new();
        for entry in &self.entries {
            if !ids.insert(entry.file.file_id) {
                return Err(self.changed(&entry.file.name));
            }
        }
        let mut removed = HashSet::new();
        for member in stored.iter().filter(|member| !ids.contains(&member.file_id)) {
            let mut matching = files.iter().filter(|file| file.id == member.file_id);
            if let Some(file) = matching.next() {
                let same_slot = recovery && unique_path(files, member.path.as_deref(), member.file_id);
                if matching.next().is_some() || file.name != member.path || (!same_slot && file.bytes != *member.bytes)
                {
                    return Err(self.changed(&member.name));
                }
                removed.insert(member.file_id);
            }
        }
        files.retain(|file| !removed.contains(&file.id));
        for (entry, bytes) in self.entries.iter().zip(bytes) {
            if !entry.is_unsaved() && entry.is_stored() {
                continue;
            }
            let target = &entry.file;
            let before = old.get(&target.file_id);
            let conflict = || self.changed(&target.name);
            if let Some(path) = &target.path {
                if files.iter().any(|file| file.id != target.file_id && same_path(file, path)) {
                    return Err(conflict());
                }
            }
            let same_slot = recovery && before.is_some_and(|old| unique_path(files, old.path.as_deref(), old.file_id));
            let mut matching = files.iter_mut().filter(|file| file.id == target.file_id);
            match matching.next() {
                Some(file) => {
                    // An interrupted save can have put the exact requested bytes on disk.
                    let written = file.name == target.path && file.bytes == **bytes;
                    let original =
                        before.is_some_and(|old| file.name == old.path && (same_slot || file.bytes == *old.bytes));
                    // The game also reserves named, zero-byte slots omitted from the time act list.
                    let slot =
                        before.is_none() && file.name.is_some() && file.name == target.path && file.bytes.is_empty();
                    if matching.next().is_some() || !(original || written || slot) {
                        return Err(conflict());
                    }
                    file.name.clone_from(&target.path);
                    file.bytes = bytes.to_vec();
                }
                None if before.is_some() => return Err(conflict()),
                None => insert(files, target.to_binder(bytes.to_vec())),
            }
        }
        Ok(())
    }

    /// Replaces the file of an animation, or adds it with the folder, flags and compression of the closest one.
    fn update_animation_file(
        &self,
        files: &mut Vec<BinderFile>,
        path: &VfsPath,
        animation: &PendingAnimationFile,
        recovery: bool,
    ) -> Result<()> {
        let id = self.rules.animation_file_id(animation.id);
        let file_name = format!("{}.hkx", self.rules.animation_name(animation.id));
        let reviewed = self
            .reviewed
            .get(&animation.id)
            .and_then(|copies| copies.lock().iter().find(|copy| copy.binder == *path).cloned());
        let same_slot = recovery
            && reviewed.as_ref().is_some_and(|old| old.bytes.is_some() && unique_path(files, old.name.as_deref(), id));
        let mut matching = files.iter_mut().filter(|file| file.id == id);
        if let Some(file) = matching.next() {
            let name = file.name.as_deref().unwrap_or_default();
            if matching.next().is_some() || self.rules.animation_of_file(file.id, name) != Some(animation.id) {
                return Err(self.changed(&file_name));
            }
            if let Some(before) = reviewed {
                let expected_name = before.name.as_deref().map_or_else(
                    || name[folder_of(name).len()..].eq_ignore_ascii_case(&file_name),
                    |expected| name == expected,
                );
                if !expected_name
                    || (!same_slot && before.bytes.as_deref() != Some(&file.bytes) && file.bytes != animation.bytes)
                {
                    return Err(self.changed(&file_name));
                }
            }
            file.bytes.clone_from(&animation.bytes);
            return Ok(());
        }
        if reviewed.is_some_and(|before| before.bytes.is_some()) {
            return Err(self.changed(&file_name));
        }
        let name = |file: &BinderFile| file.name.clone().unwrap_or_default();
        let is_animation = |file: &&BinderFile| self.rules.animation_of_file(file.id, &name(file)).is_some();
        let sibling = files.iter().filter(is_animation).min_by_key(|file| i64::from(file.id).abs_diff(i64::from(id)));
        let sibling = sibling.or_else(|| files.iter().find(|file| contains_ignoring_case(&name(file), ".hkx")));

        let file_name =
            format!("{}{file_name}", sibling.map_or(String::new(), |file| folder_of(&name(file)).to_owned()));
        if files.iter().any(|file| same_path(file, &file_name)) {
            return Err(self.changed(&file_name));
        }
        let like = sibling.or(files.first());
        let (flags, compression) =
            like.map_or((FileFlags::FLAG1, DcxType::Zlib), |file| (file.flags, file.compression_type));
        let mut file = BinderFile::new(flags, id, Some(file_name), animation.bytes.clone());
        file.compression_type = compression;
        insert(files, file);
        Ok(())
    }

    /// Only this very state counts as saved: there can be edits since.
    fn note(&self, banks: &mut TimeActBanks, bytes: &[Arc<[u8]>]) {
        let Some(open) = banks.open_mut(self.source) else { return };
        // The source can have closed and been opened again while an unmodified save was running.
        if !Arc::ptr_eq(&open.stored, &self.stored) {
            return;
        }
        if self.writes_time_acts {
            for (entry, bytes) in self.entries.iter().zip(bytes) {
                if let Some(now) = open.entry_mut(entry.uid) {
                    now.note_saved(entry.changes(), bytes.clone());
                }
            }
            open.note_structure_saved(self.structure);
        }
        open.note_pending_saved(&self.pending);
    }
}

fn same_path(file: &BinderFile, path: &str) -> bool {
    file.name.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(path))
}

/// Recovery can supersede changed bytes in a separate folder only after
/// matching one member by its original full name and ID.
fn unique_path(files: &[BinderFile], path: Option<&str>, id: i32) -> bool {
    path.is_some_and(|path| !files.iter().any(|file| file.id != id && same_path(file, path)))
}

/// In the order of the IDs.
fn insert(files: &mut Vec<BinderFile>, file: BinderFile) {
    let at = files.iter().position(|other| other.id > file.id).unwrap_or(files.len());
    files.insert(at, file);
}
