use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, OnceLock};

use sb_containers::DcxType;
use sb_contract::{AppError, DocId, Project, Result};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_io::SoulsFile;
use sb_project::project_model::{compress_for_save, FileEntry};
use sb_project::vfs::Text;
use sb_scripts::gparam::{Gparam, GparamVersion};
use sb_settings::localization::Argument;
use sb_settings::{Localization, Settings};

use super::files::{find_entry, is_binder, is_gparam, is_named, GparamFiles, Member, Reader};

/// Which files a save is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// All that are unsaved.
    Unsaved,
    /// Only this one, if it is unsaved, or if `GparamEditor_Allow_Unmodified_Save` is on.
    One(DocId),
}

/// The files to write (`GparamBank.SaveGraphicsParam`), for `sb_edit::save`.
///
/// Only successful writes invalidate map lighting, fog and preview environments.
pub fn pending_files(project: &Project, which: Which) -> Result<Vec<PendingFile>> {
    let files = project.parts.get::<GparamFiles>()?;
    let documents = project.documents();
    let is_free = project.shared.get::<Settings>().gparam_editor.GparamEditor_Allow_Unmodified_Save;
    let is_due = |doc: DocId| match which {
        Which::Unsaved => documents.is_unsaved(doc),
        Which::One(one) => doc == one && (is_free || documents.is_unsaved(doc)),
    };
    let mut pending = Vec::new();
    for doc in files.docs().filter(|doc| is_due(doc.id)) {
        doc.saves.fetch_add(1, Relaxed);
        let save = Save {
            file: doc.file.clone(),
            gparam: doc.to_gparam(),
            compression: doc.origin.compression,
            member: doc.origin.member.clone(),
            stored: doc.origin.stored.clone(),
            reader: Reader::new(project)?,
            words: project.shared.get::<Localization>(),
        };
        let path = doc.file.path.clone();
        let id = doc.id;
        let previous = save.stored.clone();
        let written = Arc::new(OnceLock::new());
        let output = written.clone();
        let job = PendingFile::new(path.as_str(), vec![id], vec![path.clone()], move |files| {
            let bytes = save.write(files)?;
            written.set(bytes).map_err(|_| AppError::internal("The GPARAM file was saved twice"))
        });
        pending.push(job.on_saved(move |project| {
            let doc = project.parts.get_mut::<GparamFiles>().ok().and_then(|files| files.doc_mut(id));
            // A command could have changed the live document while the snapshot was written.
            if let Some(doc) = doc.filter(|doc| Arc::ptr_eq(&doc.origin.stored, &previous)) {
                if let Some(bytes) = output.get() {
                    doc.origin.stored = bytes.clone();
                }
            }
            ed_map::scene::rendering::invalidate(project);
        }));
    }
    Ok(pending)
}

struct Save {
    file: FileEntry,
    gparam: Gparam,
    compression: DcxType,
    member: Option<Member>,
    stored: Arc<[u8]>,
    reader: Reader,
    words: Arc<Localization>,
}

impl Save {
    fn check(&self, current: &[u8], intended: &[u8]) -> Result<()> {
        if current != self.stored.as_ref() && current != intended {
            return Err(AppError::conflict(self.words.format("GPARAM_Save_Changed", &[&self.file.path.as_str()])));
        }
        Ok(())
    }

    fn write(self, files: &SaveFiles) -> Result<Arc<[u8]>> {
        let path = &self.file.path;
        let is_binder = is_binder(&self.file);
        let gone = match is_binder {
            true => "EDITOR_Data_Failed_Locate_Container",
            false => "EDITOR_Data_Failed_Locate_External_File",
        };
        let review = files.files().review_write(std::slice::from_ref(path))?;
        let recovery = files.files().writes_redirected();
        let fs = files.files().fs();
        // C# doesn't write one that was deleted in the meantime either
        let current = || {
            fs.try_read(path)?
                .ok_or_else(|| AppError { message: self.words.format(gone, &[&path.as_str()]), ..fs.missing(path) })
        };
        check_counts(&self.gparam, &self.words)?;
        let plain = self.gparam.to_bytes()?;
        let data = self.compress(plain, self.compression)?;
        if !is_binder {
            // A loose file is self-contained, even if the live original is gone.
            if !recovery {
                self.check(&current()?, &data)?;
            }
            files.write_reviewed(review, &[(path, &data)])?;
            return Ok(data.into());
        }

        let (mut binder, compression) = self.reader.read_binder(&self.file, &current()?)?;
        let name = &self.file.name;
        let entry = find_entry(&binder, name)
            .filter(|&index| self.member.as_ref().is_some_and(|loaded| loaded.matches(&binder, index)))
            .ok_or_else(|| {
                AppError::invalid(self.words.format("EDITOR_Data_Failed_Locate_Internal_File", &[&name.as_str()]))
            })?;
        // A legacy entry without the GPARAM extension has to still contain
        // GPARAM data. A text file at the same path cannot serve as a target.
        if !is_gparam(&binder.files[entry]) {
            self.reader.read_member(&binder.files[entry])?;
        }
        // Repacking tools can leave an empty, named GPARAM slot for the editor to fill.
        let same_slot = recovery && self.member.as_ref().is_some_and(|old| old.same_slot(&binder, entry));
        if !binder.files[entry].bytes.is_empty() && !same_slot {
            self.check(&binder.files[entry].bytes, &data)?;
        }
        // The one that was loaded, and copies of it. C# replaces every file with its name before the extension
        let old = std::mem::take(&mut binder.files[entry].bytes);
        if !old.is_empty() && (!recovery || old.as_slice() == self.stored.as_ref()) {
            for copy in binder.files.iter_mut().filter(|file| is_named(file, name) && file.bytes == old) {
                copy.bytes.clone_from(&data);
            }
        }
        binder.files[entry].bytes = data;
        let archive = self.compress(binder.to_bytes()?, compression)?;
        files.write_reviewed(review, &[(path, &archive)])?;
        Ok(std::mem::take(&mut binder.files[entry].bytes).into())
    }

    fn compress(&self, plain: Vec<u8>, compression: DcxType) -> Result<Vec<u8>> {
        compress(&self.words, plain, compression)
    }
}

/// The writer would give up too, but not in words for the user.
pub(super) fn check_counts(gparam: &Gparam, words: &Localization) -> Result<()> {
    let limit = if gparam.version < GparamVersion::V6 { u8::MAX.into() } else { i16::MAX as usize };
    for group in &gparam.params {
        for field in &group.fields {
            let count = field.values.len();
            if count > limit {
                let arguments: [&dyn Argument; 4] = [&field.key, &group.key, &count, &limit];
                return Err(AppError::invalid(words.format("GPARAM_Save_Too_Many_Values", &arguments)));
            }
        }
    }
    Ok(())
}

/// As it was: `ParamEditor_CompressionOverride` isn't for these files, as in C#.
pub(super) fn compress(words: &Arc<Localization>, plain: Vec<u8>, compression: DcxType) -> Result<Vec<u8>> {
    let words = words.clone();
    // Its own text is about that setting
    let text: Text = Arc::new(move |_, _| words.get("GPARAM_Save_Compression_Failed").to_owned());
    compress_for_save(plain, compression, &text)
}
