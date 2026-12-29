//! Writing the cutscenes. The binder is read again and only what the editor has is replaced in it.
//!
//! The clips of cameras with keys are made here, in what is written and not in the content.

use std::sync::{Arc, OnceLock};

use sb_contract::{AppError, DocId, Project, Result};
use sb_edit::{Edit, PendingFile, Replaced};
use sb_io::SoulsFile;
use sb_project::project_model::compress_for_save;
use sb_project::vfs::Text;
use sb_resources::animation_data::AnimationReader;
use sb_settings::Settings;

use super::binder::{rebuild, AnyBinder, HavokEntries, Stored};
use super::cutscenes::unsaved;
use super::loading::Reading;
use super::{animation_reader, explained, Contents, Cutscene, CutsceneBank, Origin};
use crate::core::camera::{bake, keys_path, parse, to_json, Axes};
use crate::core::Content;

/// What all files of a save are written with.
struct Save {
    reading: Reading,
    reader: AnimationReader,
    axes: Axes,
}

/// The files of everything that is unsaved.
pub fn pending_files(project: &Project) -> Result<Vec<PendingFile>> {
    let Ok(bank) = project.parts.get::<CutsceneBank>() else { return Ok(Vec::new()) };
    let save = Arc::new(Save {
        reading: Reading::new(project)?,
        reader: animation_reader(project)?,
        axes: Axes::from_settings(&project.shared.get::<Settings>()),
    });
    let mut jobs = Vec::new();
    for cutscene in unsaved(project, bank) {
        let doc = cutscene.doc;
        jobs.push(if bank.deleted.contains(&doc) {
            remove_job(&save, cutscene)?.on_saved(move |project| {
                if let Err(error) = project.close_doc(doc) {
                    tracing::error!("{error}");
                }
                if let Ok(bank) = project.parts.get_mut::<CutsceneBank>() {
                    bank.drop_cutscene(doc);
                }
            })
        } else if cutscene.is_reverting {
            remove_job(&save, cutscene)?.on_saved(move |project| {
                if let Err(error) = project.replace(&[doc], |project| reset_to_game(project, doc)) {
                    tracing::error!("{error}");
                }
            })
        } else {
            write_job(&save, cutscene)?
        });
    }
    Ok(jobs)
}

/// Moves the project's file and its camera keys into the backup folder.
fn remove_job(save: &Arc<Save>, cutscene: &Cutscene) -> Result<PendingFile> {
    let text = save.reading.text.clone();
    let paths = vec![cutscene.path.clone(), keys_path(&cutscene.name)?];
    let moved = paths.clone();
    Ok(PendingFile::new(cutscene.path.to_string(), vec![cutscene.doc], paths, move |out| {
        for path in &moved {
            let failed = |error| explained(text("CUTSCENE_File_Move_To_Backup_Failed", &[path.as_str()]), error);
            // A recovery copy cannot express a deletion. Keep the job pending
            // so the crash report names this cutscene instead of dropping it.
            let review = out.files().review_write(std::slice::from_ref(path)).map_err(failed)?;
            if let Some(backup) = out.remove_reviewed(review, path).map_err(failed)? {
                let backup = backup.display().to_string();
                tracing::info!("{}", text("CUTSCENE_File_Moved_To_Backup", &[path.as_str(), &backup]));
            }
        }
        Ok(())
    }))
}

/// The project's file is gone: the game's is read when it is opened next.
fn reset_to_game(project: &mut Project, doc: DocId) -> Result<Replaced> {
    if let Some(cutscene) = project.parts.get_mut::<CutsceneBank>()?.cutscenes.get_mut(&doc) {
        cutscene.origin = Origin::Game;
        cutscene.is_reverting = false;
        cutscene.contents = Contents::NotRead;
        cutscene.stored = None;
    }
    Ok(Replaced::AsSaved)
}

fn write_job(save: &Arc<Save>, cutscene: &Cutscene) -> Result<PendingFile> {
    let (doc, path, name) = (cutscene.doc, cutscene.path.clone(), cutscene.name.clone());
    let Some(content) = cutscene.content().filter(|_| !cutscene.is_as_in_game()).cloned() else {
        // It only counts as unsaved until the save, because steps touched it
        return Ok(PendingFile::new(path.as_str(), vec![doc], Vec::new(), |_| Ok(())));
    };
    let template = match &cutscene.origin {
        Origin::New(template) => Some(template.clone()),
        _ => None,
    };
    let (save, keys_path) = (save.clone(), keys_path(&name)?);
    let paths = vec![path.clone(), keys_path.clone()];
    let previous = cutscene.stored.clone();
    let saved = Arc::new(OnceLock::new());
    let written = saved.clone();
    let job = PendingFile::new(path.to_string(), vec![doc], paths, move |out| {
        let text = &save.reading.text;
        let failed = |error| explained(text("CUTSCENE_Save_Failed", &[path.as_str()]), error);
        let recovering = out.files().writes_redirected();
        let old_keys = previous.as_ref().and_then(|old| old.keys.clone());
        // An unreadable key file isn't replaced by nothing.
        let write_keys = content.cameras.iter().any(|(_, keys)| keys.is_used())
            || old_keys.as_deref().is_some_and(|data| parse(data).is_ok());
        let mut targets = vec![path.clone()];
        if write_keys {
            targets.push(keys_path.clone());
        }
        let review = out.files().review_write(&targets).map_err(failed)?;
        if template.is_some() && !review.is_vacant() {
            return Err(failed(AppError::conflict(format!("A file for {name} already exists"))));
        }
        if write_keys && !recovering && out.files().project().try_read(&keys_path)? != old_keys {
            return Err(failed(AppError::conflict(format!("{keys_path} changed outside this editor"))));
        }
        let template = template.map_or_else(|| save.reading.data(&path), |template| Ok(template.to_vec()));
        let (data, mut stored) = template
            .and_then(|template| save.binder(template, &name, &content, previous.as_deref(), recovering))
            .map_err(failed)?;
        // Publish the baked clips and the matching keys together.
        if write_keys {
            let keys = to_json(content.cameras.iter())?;
            out.write_reviewed(review, &[(&path, &data), (&keys_path, keys.as_bytes())]).map_err(failed)?;
            stored.keys = Some(keys.into_bytes().into());
        } else {
            out.write_reviewed(review, &[(&path, &data)]).map_err(failed)?;
            stored.keys = old_keys;
        }
        let _ = written.set(Arc::new(stored));
        tracing::info!("{}", text("CUTSCENE_Saved", &[path.as_str()]));
        Ok(())
    });
    Ok(job.on_saved(move |project| {
        let bank = project.parts.get_mut::<CutsceneBank>();
        if let Some(cutscene) = bank.ok().and_then(|bank| bank.cutscenes.get_mut(&doc)) {
            cutscene.origin = Origin::Project;
            cutscene.stored = saved.get().cloned();
        }
    }))
}

impl Save {
    fn binder(
        &self,
        template: Vec<u8>,
        name: &str,
        content: &Content,
        previous: Option<&Stored>,
        recovering: bool,
    ) -> Result<(Vec<u8>, Stored)> {
        let Reading { game, options, text, .. } = &self.reading;
        let (mut binder, compression, _) = AnyBinder::read(&template, *game, options)?;
        let havok = self.havok(name, content, text)?;
        rebuild(binder.files_mut(), name, content.to_mqb().to_bytes()?, &havok, options, previous, recovering)?;
        // Store our snapshot, including untouched buffers. If a sibling changed
        // externally, a later local edit of that old buffer still needs a reload.
        let stored = binder.stored(havok, None)?;
        Ok((compress_for_save(binder.to_bytes()?, compression, text)?, stored))
    }

    /// The Havok files with the cameras that have keys. One whose cameras had some, but have none now, gets its clips back
    /// from before there were any.
    fn havok(&self, name: &str, content: &Content, text: &Text) -> Result<HavokEntries> {
        let cameras = &content.cameras;
        let file_of = |id: &str| id.rsplit_once('/').map_or("", |(file, _)| file).to_ascii_lowercase();
        let mut files = content.havok.iter().map(|(key, file)| (key.clone(), (file.working.clone(), file.compression)));
        let mut written: HavokEntries = files.by_ref().collect();
        let keyed = cameras.iter().filter(|(_, keys)| keys.applies());
        let mut changed: Vec<_> =
            keyed.map(|(id, _)| file_of(id)).chain(cameras.baked.iter().map(|id| file_of(id))).collect();
        changed.sort_unstable();
        changed.dedup();
        for key in changed {
            let Some(file) = content.havok.get(&key).filter(|_| content.animation_of(&key).is_some()) else {
                tracing::error!("{}", text("CUTSCENE_Keys_No_Hkt", &[&key]));
                continue;
            };
            let keyed = cameras.iter().filter(|(id, keys)| keys.applies() && file_of(id) == key);
            let keyed = keyed.map(|(id, keys)| (id.rsplit('/').next().unwrap_or(id), &**keys));
            let keyed: Vec<_> = keyed.collect();
            let bytes = if keyed.is_empty() {
                file.base.clone()
            } else {
                let (bytes, baked) = bake(&self.reader, &file.base, &keyed, &self.axes)?;
                for baked in baked {
                    tracing::info!("{name} {key}: {}", written_text(&baked, text));
                }
                bytes.into()
            };
            written.insert(key, (bytes, file.compression));
        }
        Ok(written)
    }
}

fn written_text(baked: &crate::core::camera::Baked, text: &Text) -> String {
    let (camera, clip) = (&*baked.camera, &baked.clip);
    let size = clip.data_bytes.to_string();
    match clip.format {
        sb_anim::ClipFormat::Spline => {
            let spline = text("CUTSCENE_Camera_Format_Spline", &[]);
            let (frames, error) = (clip.max_frames_per_block.to_string(), format!("{:.2}", clip.worst_error_ratio));
            text("CUTSCENE_Camera_Written", &[camera, &spline, &size, &frames, &error])
        }
        _ => text("CUTSCENE_Camera_Written_Interleaved", &[camera, &size]),
    }
}
