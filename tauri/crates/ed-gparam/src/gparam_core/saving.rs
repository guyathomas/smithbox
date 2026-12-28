use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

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
            reader: Reader::new(project)?,
            words: project.shared.get::<Localization>(),
        };
        let path = doc.file.path.clone();
        pending.push(
            PendingFile::new(path.as_str(), vec![doc.id], vec![path.clone()], move |files| save.write(files))
                .on_saved(ed_map::scene::rendering::invalidate),
        );
    }
    Ok(pending)
}

struct Save {
    file: FileEntry,
    gparam: Gparam,
    compression: DcxType,
    member: Option<Member>,
    reader: Reader,
    words: Arc<Localization>,
}

impl Save {
    fn write(self, files: &SaveFiles) -> Result<()> {
        let path = &self.file.path;
        let is_binder = is_binder(&self.file);
        let gone = match is_binder {
            true => "EDITOR_Data_Failed_Locate_Container",
            false => "EDITOR_Data_Failed_Locate_External_File",
        };
        // A binder save reuses the other members read below. Do not replace
        // a newer revision with those older members after rebuilding it.
        let review = is_binder.then(|| files.files().review_write(std::slice::from_ref(path))).transpose()?;
        let fs = files.files().fs();
        // C# doesn't write one that was deleted in the meantime either
        let current = fs
            .try_read(path)?
            .ok_or_else(|| AppError { message: self.words.format(gone, &[&path.as_str()]), ..fs.missing(path) })?;
        check_counts(&self.gparam, &self.words)?;
        let plain = self.gparam.to_bytes()?;
        let data = self.compress(plain, self.compression)?;
        let Some(review) = review else {
            return files.write(path, &data);
        };

        let (mut binder, compression) = self.reader.read_binder(&self.file, &current)?;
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
        // The one that was loaded, and copies of it. C# replaces every file with its name before the extension
        let old = std::mem::take(&mut binder.files[entry].bytes);
        for copy in binder.files.iter_mut().filter(|file| !old.is_empty() && is_named(file, name) && file.bytes == old)
        {
            copy.bytes.clone_from(&data);
        }
        binder.files[entry].bytes = data;
        let data = self.compress(binder.to_bytes()?, compression)?;
        files.write_reviewed(review, &[(path, &data)])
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
