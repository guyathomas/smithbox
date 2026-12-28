//! Writing the containers (`EsdBank.SaveAllDirty`). A binder is read again and only its ESDs are replaced, so that what
//! isn't one, and an ESD that couldn't be read, stays as it is.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

use sb_containers::{write_file, DcxType, ReadOptions};
use sb_contract::{AppError, DocId, Project, ProjectType, Result};
use sb_edit::{Edit, PendingFile, Replaced, SaveFiles};
use sb_fx::esd::binder::{apply, entry_name, WantedEsd};
use sb_io::SoulsFile;
use sb_project::project_model::{compress_for_save, containers_game, read_options, save_compression, ProjectModel};
use sb_project::vfs::{Text, VfsPath};
use sb_settings::{Localization, Settings};

use super::containers::{is_same_name, unsaved, BinderImage, Contents, DiskImage, Scripts, Template};
use super::loading::AnyBinder;
use super::{explained, text_of, Container, EsdBank, EsdFile, Origin};
use crate::esd_core::EsdModel;

/// What all files of a save are written with.
struct Save {
    game: ProjectType,
    options: ReadOptions,
    settings: Arc<Settings>,
    text: Text,
}

/// The files of everything that is unsaved: containers, and comments that wait for nothing else.
pub fn pending_files(project: &Project) -> Result<Vec<PendingFile>> {
    let Ok(bank) = project.parts.get::<EsdBank>() else { return Ok(Vec::new()) };
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let settings = project.shared.get::<Settings>();
    let options = read_options(containers_game(game)?, &settings);
    let save = Arc::new(Save { game, options, settings, text: text_of(project.shared.get::<Localization>()) });

    let (new, others): (Vec<_>, _) = unsaved(project, bank).partition(|container| container.is_new());
    // First, because they are made from the files of others, which may be about to be deleted
    let mut jobs = new.into_iter().map(|container| write_job(&save, bank, container)).collect::<Result<Vec<_>>>()?;
    for container in others {
        let doc = container.doc;
        if bank.deleted.contains(&doc) {
            jobs.push(remove_job(&save, container).on_saved(move |project| {
                if let Err(error) = project.close_doc(doc) {
                    tracing::error!("{error}");
                }
                if let Ok(bank) = project.parts.get_mut::<EsdBank>() {
                    bank.drop_container(doc);
                }
            }));
        } else if container.is_reverting {
            jobs.push(remove_job(&save, container).on_saved(move |project| {
                if let Err(error) = project.replace(&[doc], |project| reset_to_game(project, doc)) {
                    tracing::error!("{error}");
                }
            }));
        } else if project.documents().is_unsaved(doc) {
            jobs.push(write_job(&save, bank, container)?);
        } else {
            jobs.extend(comments_file(project, doc)?);
        }
    }
    Ok(jobs)
}

/// Moves the project's file into its backup folder.
fn remove_job(save: &Arc<Save>, container: &Container) -> PendingFile {
    let (doc, path, disk) = (container.doc, container.path.clone(), container.disk);
    let save = save.clone();
    let text = save.text.clone();
    PendingFile::new(path.to_string(), vec![doc], vec![path.clone()], move |files| {
        let review = files.files().review_write(std::slice::from_ref(&path))?;
        let current = files.files().project().try_read(&path)?;
        if let Some(bytes) = current {
            if disk.map(|old| old.whole) != Some(Scripts::file(&bytes)) {
                return Err(save.changed(&path));
            }
        }
        let moved = files
            .remove_reviewed(review, &path)
            .map_err(|error| explained(text("ESD_Data_Log_Move_To_Backup_Failed", &[path.as_str()]), error))?;
        if let Some(moved) = moved {
            tracing::info!("{}", text("ESD_Data_Log_Moved_To_Backup", &[path.as_str(), &moved.display().to_string()]));
        }
        Ok(())
    })
}

/// The project's file is gone: the game's is read when it is opened next.
fn reset_to_game(project: &mut Project, doc: DocId) -> Result<Replaced> {
    let bank = project.parts.get_mut::<EsdBank>()?;
    if let Some(container) = bank.containers.get_mut(&doc) {
        container.origin = Origin::Game;
        container.is_reverting = false;
        container.contents = Contents::NotRead;
        container.disk = None;
        container.comments = Default::default();
        bank.files.retain(|_, file| file.container != doc);
    }
    Ok(Replaced::AsSaved)
}

/// The file with the comments of a container that is saved otherwise. `None` when it is up to date.
pub(super) fn comments_file(project: &Project, doc: DocId) -> Result<Option<PendingFile>> {
    let bank = project.parts.get::<EsdBank>()?;
    if project.documents().is_unsaved(doc) {
        return Ok(None);
    }
    let Some(comments) = bank.comments_to_save(bank.container(doc)?)? else { return Ok(None) };
    let text = text_of(project.shared.get::<Localization>());
    let (path, comments) = (comments.path.clone(), Arc::new(comments));
    let written = comments.clone();
    let job = PendingFile::new(path.to_string(), Vec::new(), vec![path.clone()], move |files| {
        let failed = |error| explained(text("ESD_Comments_Failed_Save", &[path.as_str()]), error);
        comments.write(files).map_err(failed)
    });
    Ok(Some(job.on_saved(move |project| {
        let bank = project.parts.get_mut::<EsdBank>();
        if let Some(container) = bank.ok().and_then(|bank| bank.containers.get_mut(&doc)) {
            written.note_saved(&mut container.comments);
        }
    })))
}

/// An ESD as it was when the save began.
struct EsdToSave {
    entry_name: Option<String>,
    /// `None` for one that couldn't be read.
    model: Option<Arc<EsdModel>>,
    unreadable: Option<Arc<[u8]>>,
    unchanged: bool,
    is_dlse: bool,
}

impl EsdToSave {
    fn new(file: &EsdFile) -> Self {
        let (entry_name, model) = (file.entry_name.clone(), file.content.as_ref().ok().cloned());
        let unchanged = file.saved == Some(file.revision);
        Self { entry_name, model, unreadable: file.unreadable.clone(), unchanged, is_dlse: file.is_dlse }
    }

    fn into_wanted(self, recovering: bool) -> Result<Option<WantedEsd>> {
        let Some(entry_name) = self.entry_name else { return Ok(None) };
        let bytes = match self.model {
            // Only recovery can rebuild from a changed binder. Keep external
            // changes to scripts that weren't edited in this session.
            Some(_) if recovering && self.unchanged => None,
            Some(model) if self.is_dlse => Some(model.to_dlse()?.to_bytes()?),
            Some(model) => Some(write_file(&model.to_esd(), model.compression)?),
            None if recovering && !self.unchanged => self.unreadable.map(|bytes| bytes.to_vec()),
            None => None,
        };
        Ok(Some(WantedEsd { entry_name, bytes }))
    }
}

fn write_job(save: &Arc<Save>, bank: &EsdBank, container: &Container) -> Result<PendingFile> {
    let (doc, path) = (container.doc, container.path.clone());
    if !container.is_read() {
        // Nothing of it was changed. It is unsaved because steps were undone in another order than they were done
        return Ok(PendingFile::new(path.as_str(), vec![doc], Vec::new(), |_| Ok(())));
    }
    let files: Vec<_> = bank.files_of(container).map(EsdToSave::new).collect();
    let snapshots: HashMap<_, _> = bank.files_of(container).map(|file| (file.id, file.revision)).collect();
    let template = match &container.origin {
        Origin::New(template) => template.clone(),
        _ => None,
    };
    let comments = bank.comments_to_save(container)?.map(Arc::new);
    let mut paths = vec![path.clone()];
    paths.extend(template.iter().map(|template| template.path.clone()));
    paths.extend(comments.iter().map(|comments| comments.path.clone()));

    let (save, is_binder) = (save.clone(), container.is_binder);
    let expected = container.disk;
    let saved = Arc::new(OnceLock::new());
    let on_disk = saved.clone();
    let (name, are_comments_written) = (path.to_string(), Arc::new(AtomicBool::new(false)));
    let (written, new_comments) = (are_comments_written.clone(), comments.clone());
    let job = PendingFile::new(name, vec![doc], paths, move |out| {
        // Start the review before reading the binder. A sidecar added during
        // encoding must not be lost when the rebuilt binder is published.
        let review = expected.map(|_| out.files().review_write(std::slice::from_ref(&path))).transpose()?;
        let (data, compression, scripts) = if is_binder {
            let (data, compression, scripts) = save.binder(out, &path, template.as_ref(), files, expected)?;
            (data, compression, Some(scripts))
        } else {
            if let Some(expected) = expected.filter(|_| !out.files().writes_redirected()) {
                let current = out.files().fs().try_read(&path)?;
                if current.as_deref().map(Scripts::file) != Some(expected.whole) {
                    return Err(save.changed(&path));
                }
            }
            let (data, compression) = save.loose(&path, files.into_iter().next())?;
            (data, compression, None)
        };
        let compression = save_compression(save.game, &save.settings, compression);
        let failed = |error| explained((save.text)("ESD_Data_Log_Failed_to_Write_File", &[path.as_str()]), error);
        let data = compress_for_save(data, compression, &save.text).map_err(failed)?;
        match review {
            Some(review) => out.write_reviewed(review, &[(&path, &data)]),
            None => out.write_new(&path, &data),
        }
        .map_err(failed)?;
        let _ = on_disk.set(DiskImage::new(&data, scripts));
        // Only now do they fit the file
        if let Some(comments) = new_comments {
            match comments.write(out) {
                Ok(()) => written.store(true, Relaxed),
                Err(error) => {
                    let message = (save.text)("ESD_Comments_Failed_Save", &[comments.path.as_str()]);
                    out.warn(format!("{message} {error}"));
                }
            }
        }
        Ok(())
    });
    Ok(job.on_saved(move |project| {
        let Ok(bank) = project.parts.get_mut::<EsdBank>() else { return };
        let Some(container) = bank.containers.get_mut(&doc) else { return };
        // Undo can bring back an entry removed by this save. Even if another
        // script took its name, the removed script is no longer on disk.
        for file in bank.files.values_mut().filter(|file| file.container == doc) {
            file.saved = snapshots.get(&file.id).copied();
        }
        container.origin = Origin::Project;
        container.disk = saved.get().copied();
        match comments {
            Some(comments) if are_comments_written.load(Relaxed) => comments.note_saved(&mut container.comments),
            // So that the next save tries it again
            Some(_) => container.comments.mark_unsaved(),
            None => {}
        }
    }))
}

impl Save {
    fn changed(&self, path: &VfsPath) -> AppError {
        AppError::conflict((self.text)("ESD_Core_Changed_On_Disk", &[path.as_str()]))
    }

    /// The binder without its compression, and which one that is.
    fn binder(
        &self,
        out: &SaveFiles,
        path: &VfsPath,
        template: Option<&Template>,
        files: Vec<EsdToSave>,
        expected: Option<DiskImage>,
    ) -> Result<(Vec<u8>, DcxType, BinderImage)> {
        let text = &self.text;
        let source = template.map_or(path, |template| &template.path);
        let missing = || AppError::not_found(text("ESD_Data_Log_Failed_to_Find_File", &[source.as_str()]));
        let failed = |error| explained(text("ESD_Data_Log_Failed_to_Write_File", &[path.as_str()]), error);
        let data = out.files().fs().try_read(source)?.ok_or_else(missing)?;
        let (mut binder, compression) = AnyBinder::read(&data, &self.options).map_err(failed)?;
        if let Some(expected) = expected {
            let current = Scripts::binder(binder.files_mut());
            if !expected.members.is_some_and(|old| old.matches(current, out.files().writes_redirected())) {
                return Err(self.changed(path));
            }
        }
        let recovering = expected.is_some() && out.files().writes_redirected();
        if !recovering {
            // A normal rebuild refuses an unreadable entry restored by undo.
            // If a replacement took its name, keeping those bytes would
            // instead count the wrong script as saved.
            let entries = binder.files_mut();
            let restored = files.iter().filter(|file| !file.unchanged && file.unreadable.is_some());
            for name in restored.filter_map(|file| file.entry_name.as_deref()) {
                if entries.iter().any(|entry| is_same_name(entry_name(entry), name)) {
                    return Err(self.changed(path));
                }
            }
        }
        let wanted = files.into_iter().filter_map(|file| file.into_wanted(recovering).transpose());
        let wanted = wanted.collect::<Result<_>>().map_err(failed)?;
        let retarget = template.map(|template| (&*template.stem, &*template.new_stem));
        apply(binder.files_mut(), wanted, retarget).map_err(|error| {
            let error = error.to_string();
            AppError::refused(text("ESD_Data_Log_Binder_Rebuild_Failed", &[&error, path.as_str()]))
        })?;
        // A binder can omit IDs or encode its names as Shift-JIS. Check the
        // representation that the next save will read from the file.
        let bytes = binder.to_bytes().map_err(failed)?;
        let names: Vec<_> = binder.files_mut().iter_mut().map(|f| f.name.take()).collect();
        drop(binder);
        let (mut encoded, _) = AnyBinder::read(&bytes, &self.options).map_err(failed)?;
        if !names.iter().eq(encoded.files_mut().iter().map(|f| &f.name)) {
            return Err(AppError::refused(text("ESD_Core_Unsupported_Name", &[path.as_str()])));
        }
        Ok((bytes, compression, Scripts::binder(encoded.files_mut())))
    }

    /// The ESD without its compression, and which one that is.
    fn loose(&self, path: &VfsPath, file: Option<EsdToSave>) -> Result<(Vec<u8>, DcxType)> {
        let text = &self.text;
        let Some(EsdToSave { model: Some(model), is_dlse, .. }) = file else {
            return Err(AppError::refused(text("ESD_Data_Log_Failed_to_Read_File", &[path.as_str()])));
        };
        let written = match is_dlse {
            true => model.to_dlse().and_then(|dlse| dlse.to_bytes()),
            false => model.to_esd().to_bytes(),
        };
        let failed = |error| explained(text("ESD_Data_Log_Failed_to_Write_File", &[path.as_str()]), error);
        let compression = match &model.dlse {
            Some(origin) => origin.compression,
            // A new one: Demon's Souls reads both, by the name
            None if is_dlse && path.has_extension(".dcx") => DcxType::DcxEdge,
            None if is_dlse => DcxType::None,
            None => model.compression,
        };
        Ok((written.map_err(|error| failed(error.into()))?, compression))
    }
}
