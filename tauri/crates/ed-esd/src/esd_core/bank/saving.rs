//! Writing the containers (`EsdBank.SaveAllDirty`). A binder is read again and only its ESDs are replaced, so that what
//! isn't one, and an ESD that couldn't be read, stays as it is.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

use sb_containers::{write_file, DcxType, ReadOptions};
use sb_contract::{AppError, DocId, Project, ProjectType, Result};
use sb_edit::{Edit, PendingFile, Replaced, SaveFiles};
use sb_fx::esd::binder::{apply, WantedEsd};
use sb_io::SoulsFile;
use sb_project::project_model::{compress_for_save, containers_game, read_options, save_compression, ProjectModel};
use sb_project::vfs::{Text, VfsPath};
use sb_settings::{Localization, Settings};

use super::comments::CommentsFile;
use super::containers::{unsaved, Contents, Template};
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
        let (doc, path) = (container.doc, container.path.clone());
        if bank.deleted.contains(&doc) {
            jobs.push(remove_job(&save, doc, path).on_saved(move |project| {
                if let Err(error) = project.close_doc(doc) {
                    tracing::error!("{error}");
                }
                if let Ok(bank) = project.parts.get_mut::<EsdBank>() {
                    bank.drop_container(doc);
                }
            }));
        } else if container.is_reverting {
            jobs.push(remove_job(&save, doc, path).on_saved(move |project| {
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
fn remove_job(save: &Arc<Save>, doc: DocId, path: VfsPath) -> PendingFile {
    let text = save.text.clone();
    PendingFile::new(path.to_string(), vec![doc], vec![path.clone()], move |files| {
        let moved = files
            .files()
            .remove(&path)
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
    Ok(Some(job.on_saved(move |project| note_comments(project, doc, &written))))
}

fn note_comments(project: &mut Project, doc: DocId, comments: &CommentsFile) {
    let bank = project.parts.get_mut::<EsdBank>();
    if let Some(container) = bank.ok().and_then(|bank| bank.containers.get_mut(&doc)) {
        comments.note_saved(&mut container.comments);
    }
}

/// An ESD as it was when the save began.
struct EsdToSave {
    entry_name: Option<String>,
    /// `None` for one that couldn't be read.
    model: Option<Arc<EsdModel>>,
    is_dlse: bool,
}

impl EsdToSave {
    fn new(file: &EsdFile) -> Self {
        let (entry_name, model) = (file.entry_name.clone(), file.content.as_ref().ok().cloned());
        Self { entry_name, model, is_dlse: file.is_dlse }
    }

    fn into_wanted(self) -> Result<Option<WantedEsd>> {
        let Some(entry_name) = self.entry_name else { return Ok(None) };
        let bytes = match self.model {
            Some(model) if self.is_dlse => Some(model.to_dlse()?.to_bytes()?),
            Some(model) => Some(write_file(&model.to_esd(), model.compression)?),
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
    let template = match &container.origin {
        Origin::New(template) => template.clone(),
        _ => None,
    };
    let comments = bank.comments_to_save(container)?.map(Arc::new);
    let mut paths = vec![path.clone()];
    paths.extend(template.iter().map(|template| template.path.clone()));
    paths.extend(comments.iter().map(|comments| comments.path.clone()));

    let (save, is_binder) = (save.clone(), container.is_binder);
    let (name, are_comments_written) = (path.to_string(), Arc::new(AtomicBool::new(false)));
    let (written, new_comments) = (are_comments_written.clone(), comments.clone());
    let job = PendingFile::new(name, vec![doc], paths, move |out| {
        let (data, compression) = match is_binder {
            true => save.binder(out, &path, template.as_ref(), files)?,
            false => save.loose(&path, files.into_iter().next())?,
        };
        let compression = save_compression(save.game, &save.settings, compression);
        let failed = |error| explained((save.text)("ESD_Data_Log_Failed_to_Write_File", &[path.as_str()]), error);
        compress_for_save(data, compression, &save.text).and_then(|data| out.write(&path, &data)).map_err(failed)?;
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
        if let Ok(bank) = project.parts.get_mut::<EsdBank>() {
            if let Some(container) = bank.containers.get_mut(&doc) {
                container.origin = Origin::Project;
            }
        }
        if let Some(comments) = comments.filter(|_| are_comments_written.load(Relaxed)) {
            note_comments(project, doc, &comments);
        }
    }))
}

impl Save {
    /// Without its compression, which is that of the file that is there.
    fn binder(
        &self,
        out: &SaveFiles,
        path: &VfsPath,
        template: Option<&Template>,
        files: Vec<EsdToSave>,
    ) -> Result<(Vec<u8>, DcxType)> {
        let text = &self.text;
        let source = template.map_or(path, |template| &template.path);
        let missing = || AppError::not_found(text("ESD_Data_Log_Failed_to_Find_File", &[source.as_str()]));
        let failed = |error| explained(text("ESD_Data_Log_Failed_to_Write_File", &[path.as_str()]), error);
        let data = out.files().fs().try_read(source)?.ok_or_else(missing)?;
        let (mut binder, compression) = AnyBinder::read(&data, &self.options).map_err(failed)?;
        let wanted = files.into_iter().filter_map(|file| file.into_wanted().transpose());
        let wanted = wanted.collect::<Result<_>>().map_err(failed)?;
        let retarget = template.map(|template| (&*template.stem, &*template.new_stem));
        apply(binder.files_mut(), wanted, retarget).map_err(|error| {
            let error = error.to_string();
            AppError::refused(text("ESD_Data_Log_Binder_Rebuild_Failed", &[&error, path.as_str()]))
        })?;
        Ok((binder.to_bytes().map_err(failed)?, compression))
    }

    /// Without its compression, which is that it was read with.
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
