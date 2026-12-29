//! Writes the project's containers (`TextBank.PrepareContainer`). Apply edits to the current binder
//! so that another writer's changes to unrelated FMGs and other members survive.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use sb_containers::DcxType;
use sb_contract::{AppError, DocId, Project, ProjectType, Result, SaveReport, TaskContext};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_io::SoulsFile;
use sb_project::project_model::{compress_for_save, FileEntry, ProjectModel};
use sb_project::vfs::{ProjectFiles, Text, VfsPath};
use sb_scripts::fmg::Fmg;
use sb_settings::{Localization, Settings};

use super::doc::{LooseFile, SavedLoose, SavedOccurrence};
use super::reading::{fmg_path, in_parallel, AnyBinder, Reader};
use super::{text_of, Container, FmgDoc, TextBanks};

/// The files of these containers of the project that have something unsaved, or of all. With
/// `TextEditor_Allow_Unmodified_Save` those that were asked for are written in any case.
pub fn pending_files(project: &Project, containers: Option<&[u32]>) -> Result<Vec<PendingFile>> {
    let banks = project.parts.get::<TextBanks>()?;
    let settings = project.shared.get::<Settings>();
    let text = text_of(project.shared.get::<Localization>());
    let reader = Reader::new(project.parts.get::<ProjectModel>()?.descriptor.project_type, &settings)?;
    let documents = project.documents();
    let always = settings.text_editor.TextEditor_Allow_Unmodified_Save;

    let mut jobs = Vec::new();
    for container in banks.primary.containers().iter().filter(|container| container.is_read()) {
        let is_asked = containers.is_some_and(|wanted| wanted.contains(&container.id));
        if !is_asked && containers.is_some() {
            continue;
        }
        if !container.fmgs().iter().any(|fmg| documents.is_unsaved(fmg.id)) && !(always && is_asked) {
            if is_asked {
                tracing::info!("{}", text("EDITOR_Data_Skip_File_Save", &[&container.file.name]));
            }
            continue;
        }
        let docs = container.fmgs().iter().map(|fmg| Doc::new(fmg, documents.is_unsaved(fmg.id))).collect();
        jobs.push(Save::new(container, docs, reader, text.clone()).into_job());
    }
    Ok(jobs)
}

/// Saves containers of the project that a view shows, or a tool has changed. The mark of an FMG goes when its file is written.
pub fn save_containers(cx: &TaskContext, containers: &[u32]) -> Result<SaveReport> {
    sb_edit::save(cx, |project| pending_files(project, Some(containers)))
}

/// An FMG as it was when the save began.
struct Doc {
    id: DocId,
    fmg_id: i32,
    name: String,
    member_path: String,
    occurrence: Option<SavedOccurrence>,
    loose: Option<SavedLoose>,
    fmg: Arc<Fmg>,
    is_unsaved: bool,
}

impl Doc {
    fn new(fmg: &FmgDoc, is_unsaved: bool) -> Self {
        Self {
            id: fmg.id,
            fmg_id: fmg.fmg_id,
            name: fmg.name.clone(),
            member_path: fmg.member_path.clone(),
            occurrence: fmg.occurrence.clone(),
            loose: fmg.loose.clone(),
            fmg: fmg.fmg().clone(),
            is_unsaved,
        }
    }

    /// Sorted by ID, whatever the order in the editor is. That one stays as it is; in C# a save sorts it, too.
    fn bytes(&self) -> Result<Vec<u8>> {
        self.fmg.to_bytes().map_err(|error| {
            let error = AppError::from(error);
            AppError { message: format!("{}: {}", self.name, error.message), ..error }
        })
    }
}

struct Save {
    file: FileEntry,
    is_loose: bool,
    compression: DcxType,
    docs: Vec<Doc>,
    reader: Reader,
    text: Text,
}

impl Save {
    fn new(container: &Container, docs: Vec<Doc>, reader: Reader, text: Text) -> Self {
        let (file, compression) = (container.file.clone(), container.compression);
        Self { file, is_loose: container.is_loose, compression, docs, reader, text }
    }

    fn into_job(self) -> PendingFile {
        let ids = self.docs.iter().map(|doc| doc.id).collect();
        let path = self.file.path.clone();
        PendingFile::new(path.clone().as_str(), ids, vec![path], move |files| self.write(files))
    }

    fn write(&self, files: &SaveFiles) -> Result<()> {
        let path = &self.file.path;
        let loose = if self.is_loose {
            Some(self.docs.first().ok_or_else(|| self.missing("EDITOR_Data_Failed_Locate_External_File"))?)
        } else {
            None
        };
        // Retrying a forced loose save or a repeated member must recheck the
        // original bytes and record the new ones in the editor on success.
        let conditional =
            loose.is_some_and(|doc| !doc.is_unsaved) || self.docs.iter().any(|doc| doc.occurrence.is_some());
        let review = if conditional {
            files.files().review_write(std::slice::from_ref(path))?
        } else {
            files.files().review_save(path)?
        };
        let mut written = Vec::new();
        let plain = match loose {
            Some(doc) => doc.bytes()?,
            None => self.binder(files, &mut written)?,
        };
        // That of the file. In C#, too, the setting for another one isn't for texts
        let data = compress_for_save(plain, self.compression, &self.text)?;
        let redirected = files.files().writes_redirected();
        if let Some(doc) = loose {
            if redirected && !review.is_vacant() {
                return Err(self.loose_changed());
            }
            if !doc.is_unsaved {
                self.check_loose(files.files(), doc)?;
            }
        }
        files.write_reviewed(review, &[(path, &data)])?;
        // Failed and recovery saves leave the project's last known contents alone.
        if !redirected {
            if let Some(saved) = loose.and_then(|doc| doc.loose.as_ref()) {
                *saved.lock() = LooseFile { in_project: true, bytes: data.into() };
            }
            for (occurrence, bytes) in written {
                *occurrence.lock() = bytes;
            }
        }
        tracing::info!("{}", (self.text)("EDITOR_Data_Save_File", &[&self.file.name]));
        Ok(())
    }

    fn loose_changed(&self) -> AppError {
        AppError::conflict((self.text)("TEXT_Save_Loose_Changed", &[self.file.path.as_str()]))
    }

    /// A forced save can still sort an unchanged file or create its first project copy.
    fn check_loose(&self, files: &ProjectFiles, doc: &Doc) -> Result<()> {
        let saved = doc.loose.as_ref().ok_or_else(|| self.loose_changed())?.lock().clone();
        let path = &self.file.path;
        let unchanged = match files.project().try_read(path)? {
            Some(current) => saved.in_project && current == saved.bytes,
            None => !saved.in_project && files.fs().try_read(path)?.as_deref() == Some(saved.bytes.as_ref()),
        };
        if !unchanged {
            return Err(self.loose_changed());
        }
        Ok(())
    }

    fn missing(&self, key: &str) -> AppError {
        AppError::not_found((self.text)(key, &[self.file.path.as_str()]))
    }

    fn binder(&self, files: &SaveFiles, written: &mut Vec<(SavedOccurrence, Vec<u8>)>) -> Result<Vec<u8>> {
        let path = &self.file.path;
        let data = files.files().fs().try_read(path)?;
        let data = data.ok_or_else(|| self.missing("EDITOR_Data_Failed_Locate_Container"))?;
        // DES hides the plain twin and mirrors a compressed save to both paths. The review
        // guards both against later writes. Check for independent project edits already there.
        let data = if self.reader.game == ProjectType::DES
            && self.compression != DcxType::None
            && path.has_extension(".dcx")
            && !files.files().writes_redirected()
        {
            let twin = VfsPath::new(&path.as_str()[..path.as_str().len() - 4])?;
            let (plain, _) = sb_containers::unwrap_dcx(&data, &self.reader.options)?;
            if files.files().project().try_read(&twin)?.is_some_and(|copy| *copy != *plain) {
                let message = (self.text)("TEXT_Save_Twin_Conflict", &[twin.as_str(), path.as_str()]);
                return Err(AppError::conflict(message));
            }
            plain
        } else {
            Cow::Borrowed(data.as_ref())
        };
        let (mut binder, _) =
            AnyBinder::read(self.reader.game, &data, &self.reader.options).map_err(|error| AppError {
                message: format!("{}: {}", self.missing("EDITOR_Data_Failed_Read_Container").message, error.message),
                ..error
            })?;

        // The same ID can name distinct FMGs, and the binder may have been reordered.
        let mut members: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (index, file) in binder.files().iter().enumerate() {
            if let Some(name) = fmg_path(file) {
                members.entry((file.id, name)).or_default().push(index);
            }
        }
        let mut loaded: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for doc in &self.docs {
            loaded.entry((doc.fmg_id, doc.member_path.as_str())).or_default().push(doc);
        }
        let unmodified_save = !self.docs.iter().any(|doc| doc.is_unsaved);
        let mut places = Vec::new();
        for (key, docs) in loaded {
            let dirty = docs.iter().any(|doc| doc.is_unsaved);
            if !dirty && !unmodified_save {
                continue;
            }
            let slots = members.get(&key).map(Vec::as_slice).unwrap_or_default();
            let ambiguous = || AppError::conflict((self.text)("TEXT_Save_FMG_Ambiguous", &[key.1, path.as_str()]));
            if slots.len() != docs.len() {
                if !dirty {
                    continue;
                }
                return Err(if slots.len() < docs.len() {
                    AppError::conflict((self.text)("TEXT_Save_FMG_Gone", &[&docs[0].name]))
                } else {
                    ambiguous()
                });
            }
            for (&index, doc) in slots.iter().zip(docs) {
                let bytes = &binder.files()[index].bytes;
                // Equal IDs and full paths leave only the saved bytes to identify a slot.
                // Check dirty occurrences too, even when all of them have edits.
                if doc.occurrence.as_ref().is_some_and(|saved| *saved.lock() != *bytes) {
                    if !dirty {
                        continue;
                    }
                    return Err(ambiguous());
                }
                if doc.is_unsaved {
                    places.push((index, doc));
                    continue;
                }
                // A requested unmodified save still sorts the FMGs that haven't changed.
                if unmodified_save
                    && Fmg::from_bytes_with(bytes, self.reader.options.ignore_asserts)
                        .is_ok_and(|current| current == *doc.fmg)
                {
                    places.push((index, doc));
                }
            }
        }
        for ((index, _), bytes) in places.iter().zip(in_parallel(&places, 8, |(_, doc)| doc.bytes())) {
            binder.files_mut()[*index].bytes = bytes?;
        }
        let data = binder.to_bytes()?;
        for (index, doc) in places {
            if let Some(occurrence) = &doc.occurrence {
                written.push((occurrence.clone(), std::mem::take(&mut binder.files_mut()[index].bytes)));
            }
        }
        Ok(data)
    }
}
