//! Writes the project's containers (`TextBank.PrepareContainer`). A binder is read again and only the FMGs in it are replaced,
//! so that everything else in it stays.

use std::sync::Arc;

use sb_containers::DcxType;
use sb_contract::{AppError, DocId, ErrorCode, Project, Result, SaveReport, TaskContext};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_io::SoulsFile;
use sb_project::project_model::{FileEntry, ProjectModel};
use sb_project::vfs::Text;
use sb_scripts::fmg::Fmg;
use sb_settings::{Localization, Settings};

use super::reading::{fmg_name, in_parallel, AnyBinder, Reader};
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
    fmg: Arc<Fmg>,
    is_unsaved: bool,
}

impl Doc {
    fn new(fmg: &FmgDoc, is_unsaved: bool) -> Self {
        Self { id: fmg.id, fmg_id: fmg.fmg_id, name: fmg.name.clone(), fmg: fmg.fmg().clone(), is_unsaved }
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
        let plain = if self.is_loose { self.loose()? } else { self.binder(files)? };
        let data = match self.compression {
            DcxType::None => plain,
            compression => {
                let data = sb_containers::compress(&plain, compression)?;
                // Another program's library did it
                let is_kraken = matches!(compression, DcxType::DcxKrak | DcxType::DcxKrakMax);
                if is_kraken && sb_containers::decompress(&data)?.0 != plain {
                    return Err(AppError::internal((self.text)("TEXT_Save_Compression_Failed", &[])));
                }
                data
            }
        };
        files.write(&self.file.path, &data)?;
        tracing::info!("{}", (self.text)("EDITOR_Data_Save_File", &[&self.file.name]));
        Ok(())
    }

    fn loose(&self) -> Result<Vec<u8>> {
        match self.docs.first() {
            Some(doc) => doc.bytes(),
            None => Err(self.missing("EDITOR_Data_Failed_Locate_External_File")),
        }
    }

    fn missing(&self, key: &str) -> AppError {
        AppError::not_found((self.text)(key, &[self.file.path.as_str()]))
    }

    fn binder(&self, files: &SaveFiles) -> Result<Vec<u8>> {
        let path = &self.file.path;
        let data = files.files().fs().try_read(path)?;
        let data = data.ok_or_else(|| self.missing("EDITOR_Data_Failed_Locate_Container"))?;
        let (mut binder, _) =
            AnyBinder::read(self.reader.game, &data, &self.reader.options).map_err(|error| AppError {
                message: format!("{}: {}", self.missing("EDITOR_Data_Failed_Read_Container").message, error.message),
                ..error
            })?;

        // Of FMGs with the same ID each keeps its own texts. C# writes those of the first one into all of them
        let mut taken = vec![false; self.docs.len()];
        let mut places = Vec::with_capacity(self.docs.len());
        for (index, file) in binder.files().iter().enumerate().filter(|(_, file)| fmg_name(file).is_some()) {
            let found = self.docs.iter().enumerate().find(|(at, doc)| !taken[*at] && doc.fmg_id == file.id);
            if let Some((at, doc)) = found {
                taken[at] = true;
                places.push((index, doc));
            }
        }
        // C# doesn't notice, and the changes are lost
        if let Some((_, doc)) = taken.iter().zip(&self.docs).find(|(taken, doc)| !**taken && doc.is_unsaved) {
            return Err(AppError::new(ErrorCode::Conflict, (self.text)("TEXT_Save_FMG_Gone", &[&doc.name])));
        }
        for ((index, _), bytes) in places.iter().zip(in_parallel(&places, 8, |(_, doc)| doc.bytes())) {
            binder.files_mut()[*index].bytes = bytes?;
        }
        binder.to_bytes()
    }
}
