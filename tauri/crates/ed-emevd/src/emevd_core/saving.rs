//! Writes event files (`EmevdFileWrapper.PrepareSave`, `EmevdBank.SaveRegulation`).

use std::sync::{Arc, OnceLock};

use sb_containers::{Bnd4, DcxType, ReadOptions};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, SaveScope, VanillaStatus};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_io::encoding::to_lower_invariant;
use sb_io::SoulsFile;
use sb_project::project_model::{compress_for_save, containers_game, ProjectModel};
use sb_project::vfs::{Text, VfsPath, WriteOptions};
use sb_scripts::emevd::{Emevd, Event};
use sb_settings::Settings;

use super::comments::{self, CommentFile};
use super::data::{Content, EmevdData, EventFile, RegulationMember, Source};
use super::loading::{entry_name, REGULATION};
use super::reading::options_of;
use super::{text_of, words};

/// An event file as it was when the save began.
struct Save {
    file: u32,
    doc: DocId,
    path: VfsPath,
    stored: Arc<[u8]>,
    member: Option<RegulationMember>,
    compression: DcxType,
    head: Emevd,
    events: Vec<Arc<Event>>,
    comments: Option<CommentFile>,
    text: Text,
    /// Set when the comments are written.
    has_comments: OnceLock<()>,
}

impl Save {
    fn new(file: &EventFile, content: &Content, text: &Text) -> Result<Self> {
        Ok(Self {
            file: file.id,
            doc: content.doc,
            path: file.path.clone(),
            stored: content.stored.clone(),
            member: match &file.source {
                Source::Regulation(entry) => Some(entry.member.clone()),
                Source::Loose { .. } => None,
            },
            compression: content.compression,
            head: content.head.clone(),
            events: content.events().iter().map(|event| event.event.clone()).collect(),
            comments: CommentFile::new(file, text)?,
            text: text.clone(),
            has_comments: OnceLock::new(),
        })
    }

    fn paths(&self) -> Vec<VfsPath> {
        [&self.path].into_iter().chain(self.comments.iter().flat_map(CommentFile::paths)).cloned().collect()
    }

    fn to_bytes(&self) -> Result<Vec<u8>> {
        let events = self.events.iter().map(|event| Event::clone(event)).collect();
        Ok(Emevd { events, ..self.head.clone() }.to_bytes()?)
    }

    fn changed(&self) -> AppError {
        AppError::conflict((self.text)("EMEVD_Save_Changed", &[self.path.as_str()]))
    }

    /// A retry may already have put the exact requested bytes on disk.
    /// Otherwise the file must still match the document we edited.
    fn check(&self, current: &[u8], intended: &[u8]) -> Result<()> {
        if current != self.stored.as_ref() && current != intended {
            return Err(self.changed());
        }
        Ok(())
    }

    /// After the event file was written, as the comments have the places of its lines.
    fn finish(&self, files: &SaveFiles) {
        tracing::info!("{}", (self.text)("EDITOR_Data_Save_File", &[self.path.as_str()]));
        if self.comments.as_ref().is_some_and(|comments| comments.write_or_warn(files)) {
            let _ = self.has_comments.set(());
        }
    }

    /// Keep the exact output of this save even if another edit arrived in the meantime.
    fn note(&self, project: &mut Project, data: &Arc<[u8]>) {
        let file = project.parts.get_mut::<EmevdData>().ok().and_then(|data| data.file_mut(self.file));
        let Some(file) = file else { return };
        let Some(content) = file.content.as_mut().filter(|content| content.doc == self.doc) else { return };
        content.stored = data.clone();
        match &mut file.source {
            Source::Regulation(entry) => {
                entry.data = data.clone();
                // In C# it is "modified" after any save
                file.in_project = entry.status() != VanillaStatus::Unchanged;
            }
            Source::Loose { .. } => file.in_project = true,
        }
        if let Some(comments) = self.comments.as_ref().filter(|_| self.has_comments.get().is_some()) {
            comments.note(project);
        } else if self.comments.is_some() {
            // A successful event save can leave only the sidecar waiting for a retry.
            content.comments.pending = true;
        }
    }
}

/// The files that a save writes: all with unsaved changes, and with `EmevdEditor_Allow_Unmodified_Save` also the one that the view
/// shows ([`EmevdData::show`]). Then the comments that wait for nothing else.
pub fn pending_files(project: &Project, scope: SaveScope) -> Result<Vec<PendingFile>> {
    let data = EmevdData::of(project)?;
    let settings = project.shared.get::<Settings>();
    let shown = match scope {
        SaveScope::Current { view } if settings.emevd_editor.EmevdEditor_Allow_Unmodified_Save => data.shown_in(view),
        _ => None,
    };
    let text = text_of(words(project));
    let mut saves = Vec::new();
    for file in data.files() {
        let Some(content) = file.content() else { continue };
        if project.documents().is_unsaved(content.doc) || shown == Some(file.id) {
            saves.push(Save::new(file, content, &text)?);
        }
    }
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let mut pending = match game {
        ProjectType::DS2 | ProjectType::DS2S if !saves.is_empty() => {
            vec![into_regulation(saves, game, options_of(game, &settings)?, text)?]
        }
        _ => saves.into_iter().map(loose).collect(),
    };
    pending.extend(comments::pending_files(project, shown)?);
    Ok(pending)
}

fn loose(save: Save) -> PendingFile {
    let (name, docs, paths) = (save.path.as_str().to_owned(), vec![save.doc], save.paths());
    let save = Arc::new(save);
    let saved = save.clone();
    let written = Arc::new(OnceLock::new());
    let saved_data = written.clone();
    let write = move |files: &SaveFiles| {
        let data = compress_for_save(save.to_bytes()?, save.compression, &save.text)?;
        let review = files.files().review_write(std::slice::from_ref(&save.path))?;
        if !files.files().writes_redirected() {
            let current = files.files().fs().try_read(&save.path)?.ok_or_else(|| save.changed())?;
            save.check(&current, &data)?;
        }
        files.write_reviewed(review, &[(&save.path, &data)])?;
        written.set(Arc::<[u8]>::from(data)).map_err(|_| AppError::internal("The event file was saved twice"))?;
        save.finish(files);
        Ok(())
    };
    PendingFile::new(name, docs, paths, write).on_saved(move |project| {
        if let Some(data) = saved_data.get() {
            saved.note(project, data);
        }
    })
}

/// Dark Souls II: all of them go into the regulation. It is read again, so that the params that the Param Editor has saved stay, and
/// only these files are replaced in it. The encrypted one of the game is written decrypted, which the game reads too, and kept
/// beside it as `.bak`.
fn into_regulation(saves: Vec<Save>, game: ProjectType, options: ReadOptions, text: Text) -> Result<PendingFile> {
    let path = VfsPath::new(REGULATION)?;
    let copy = path.with_suffix(".bak")?;
    let game = containers_game(game)?;
    let docs = saves.iter().map(|save| save.doc).collect();
    let mut paths = vec![path.clone(), copy.clone()];
    paths.extend(saves.iter().flat_map(|save| &save.comments).flat_map(CommentFile::paths).cloned());

    let saves = Arc::new(saves);
    let written = Arc::new(OnceLock::<Vec<Option<Arc<[u8]>>>>::new());
    let (saved, saved_data) = (saves.clone(), written.clone());
    let name = path.as_str().to_owned();
    let write = move |files: &SaveFiles| {
        let find_failed = |path: &VfsPath| text("EMEVD_Data_Log_Failed_to_Find_File", &[path.as_str()]);
        let mut review = files.files().review_write(std::slice::from_ref(&path))?;
        let recovery = files.files().writes_redirected();
        let data = files.files().fs().try_read(&path)?.ok_or_else(|| AppError::not_found(find_failed(&path)))?;
        let is_encrypted = !sb_containers::is_dcx(&data) && !Bnd4::is(&data);
        let (mut binder, compression) = sb_containers::decrypt_regulation(&data, game, &options)?;

        let mut replaced = Vec::with_capacity(saves.len());
        for save in saves.iter() {
            let wanted = to_lower_invariant(save.path.file_name());
            let is_wanted = |name: &str| entry_name(name).is_some_and(|name| to_lower_invariant(name) == wanted);
            let mut matching = binder.files.iter_mut().filter(|entry| entry.name.as_deref().is_some_and(is_wanted));
            let Some(entry) = matching.next() else {
                replaced.push(None);
                continue;
            };
            let member = save.member.as_ref().ok_or_else(|| save.changed())?;
            let mut occurrences = 1;
            let mut same_id = false;
            for other in matching {
                occurrences += 1;
                same_id |= other.id == member.id;
            }
            if occurrences != member.occurrences
                || entry.name.as_ref() != Some(&member.path)
                || member.occurrences > 1 && entry.id != member.id
            {
                return Err(save.changed());
            }
            let data = save.to_bytes()?;
            // Only a separate recovery copy can supersede an external edit, and
            // only for the exact, unambiguous entry that was opened.
            if !recovery || entry.id != member.id || same_id {
                save.check(&entry.bytes, &data)?;
            }
            entry.bytes = data;
            replaced.push(Some(Arc::<[u8]>::from(entry.bytes.as_slice())));
        }
        let missing: Vec<_> = saves.iter().zip(&replaced).filter(|(_, data)| data.is_none()).collect();
        if missing.len() == saves.len() {
            return Err(AppError::not_found(
                missing.first().map_or_else(String::new, |(save, _)| find_failed(&save.path)),
            ));
        }

        if !recovery && is_encrypted && files.options().prev {
            let project = files.files();
            project.check_unlinked(&copy)?;
            let backup = project.review_write(std::slice::from_ref(&copy))?;
            let earlier = project.project().try_read(&copy)?;
            if earlier.is_none() {
                project.write_reviewed(backup, &[(&copy, &data)], &WriteOptions::NO_COPIES)?;
            }
            // A previous backup can contain a different revision. Keep the first
            // one, and require it to survive until the regulation is published.
            project.protect_copy(&mut review, &copy, earlier.as_deref().unwrap_or(&data))?;
        }
        let rebuilt = compress_for_save(binder.to_bytes()?, compression, &text)?;
        files.write_reviewed(review, &[(&path, &rebuilt)])?;
        for (save, _) in missing {
            let message = find_failed(&save.path);
            tracing::error!("{message}");
            files.warn(message);
        }
        saves.iter().zip(&replaced).filter(|(_, data)| data.is_some()).for_each(|(save, _)| save.finish(files));
        written.set(replaced).map_err(|_| AppError::internal("The regulation was saved twice"))
    };
    let note = move |project: &mut Project| {
        for (save, data) in saved.iter().zip(saved_data.get().into_iter().flatten()) {
            match data {
                Some(data) => save.note(project, data),
                // The others are in the file
                None => project.mark_unsaved(save.doc),
            }
        }
    };
    Ok(PendingFile::new(name, docs, paths, write).on_saved(note))
}
