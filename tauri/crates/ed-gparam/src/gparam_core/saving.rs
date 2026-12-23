use sb_containers::{Bnd4, DcxType};
use sb_contract::{AppError, DocId, Project, Result};
use sb_edit::{Edit, PendingFile, SaveFiles};
use sb_io::SoulsFile;
use sb_project::project_model::FileEntry;
use sb_scripts::gparam::{Gparam, GparamVersion};
use sb_settings::localization::Argument;
use sb_settings::{Localization, Settings};

use super::files::{find_entry, is_binder, GparamFiles, Reader};

/// Which files a save is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// All that are unsaved.
    Unsaved,
    /// Only this one, if it is unsaved, or if `GparamEditor_Allow_Unmodified_Save` is on.
    One(DocId),
}

/// The files to write (`GparamBank.SaveGraphicsParam`), for `sb_edit::save`.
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
        let save = Save {
            file: doc.file.clone(),
            gparam: doc.to_gparam(),
            compression: doc.origin.compression,
            reader: Reader::new(project)?,
            words: project.shared.get::<Localization>(),
        };
        let path = doc.file.path.clone();
        pending.push(PendingFile::new(path.as_str(), vec![doc.id], vec![path.clone()], move |files| save.write(files)));
    }
    Ok(pending)
}

struct Save {
    file: FileEntry,
    gparam: Gparam,
    compression: DcxType,
    reader: Reader,
    words: std::sync::Arc<Localization>,
}

impl Save {
    fn write(self, files: &SaveFiles) -> Result<()> {
        let path = &self.file.path;
        let is_binder = is_binder(&self.file);
        let gone = match is_binder {
            true => "EDITOR_Data_Failed_Locate_Container",
            false => "EDITOR_Data_Failed_Locate_External_File",
        };
        let fs = files.files().fs();
        // C# doesn't write one that was deleted in the meantime either
        let current = fs.try_read(path)?;
        let current = current.ok_or_else(|| AppError::not_found(self.words.format(gone, &[&path.as_str()])))?;
        self.check_counts()?;
        let plain = self.gparam.to_bytes()?;
        let data = self.compress(plain, self.compression)?;
        if !is_binder {
            return files.write(path, &data);
        }

        let (mut binder, compression) = sb_containers::read_file_with::<Bnd4>(&current, self.reader.options())?;
        let name = &self.file.name;
        let entry = find_entry(&binder, name).ok_or_else(|| {
            AppError::not_found(self.words.format("EDITOR_Data_Failed_Locate_Internal_File", &[&name.as_str()]))
        })?;
        // The one that was loaded, and copies of it. C# also replaces other files with the same name before the extension
        let old = std::mem::take(&mut binder.files[entry].bytes);
        for copy in binder.files.iter_mut().filter(|file| file.bytes == old) {
            copy.bytes.clone_from(&data);
        }
        binder.files[entry].bytes = data;
        files.write(path, &self.compress(binder.to_bytes()?, compression)?)
    }

    /// The writer would give up too, but not in words for the user.
    fn check_counts(&self) -> Result<()> {
        let limit = if self.gparam.version < GparamVersion::V6 { u8::MAX.into() } else { i16::MAX as usize };
        for group in &self.gparam.params {
            for field in &group.fields {
                let count = field.values.len();
                if count > limit {
                    let arguments: [&dyn Argument; 4] = [&field.key, &group.key, &count, &limit];
                    return Err(AppError::invalid(self.words.format("GPARAM_Save_Too_Many_Values", &arguments)));
                }
            }
        }
        Ok(())
    }

    fn compress(&self, plain: Vec<u8>, compression: DcxType) -> Result<Vec<u8>> {
        if compression == DcxType::None {
            return Ok(plain);
        }
        let data = sb_containers::compress(&plain, compression)?;
        // Another program's library did it
        let is_foreign = matches!(compression, DcxType::DcxKrak | DcxType::DcxKrakMax);
        if is_foreign && sb_containers::decompress(&data)?.0 != plain {
            return Err(AppError::internal(self.words.get("GPARAM_Save_Compression_Failed")));
        }
        Ok(data)
    }
}
