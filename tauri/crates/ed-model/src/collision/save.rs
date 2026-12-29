//! Patch the latest binder rather than a copy captured when the tool opened.
//! A binder can contain a collision for each of several models. Preserve
//! unrelated edits and reject a conflicting replacement of the same HKX.
use super::files::{find, Files, Slot, Write};
use crate::model_core::{ModelBinder, Reading};
use indexmap::IndexMap;
use sb_containers::{dcx, BinderFile, DcxType};
use sb_contract::{AppError, DocId, Result};
use sb_edit::SaveFiles;
use sb_project::{
    project_model::names::pure_file_name,
    vfs::{VfsPath, WriteReview},
};
use sha2::{Digest, Sha256};

pub fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub(crate) struct Note {
    write: Write,
    digest: [u8; 32],
}

impl Note {
    pub fn written(self) {
        self.write.written(self.digest);
    }
}

#[derive(Default)]
pub(crate) struct Writes {
    embedded: Vec<Write>,
    layers: IndexMap<VfsPath, Vec<(DocId, Write, Slot)>>,
}

impl Writes {
    pub fn collect<'a>(files: impl Iterator<Item = (DocId, &'a Files)>) -> Result<Self> {
        let mut writes = Self::default();
        for (doc, model) in files {
            for slot in &model.slots {
                let Some(change) = slot.write() else { continue };
                if let Some(path) = &slot.path {
                    let other = model.slot(slot.layer.other())?.clone();
                    writes.layers.entry(path.clone()).or_default().push((doc, change, other));
                } else {
                    writes.embedded.push(change);
                }
            }
        }
        Ok(writes)
    }

    pub fn paths(&self) -> impl Iterator<Item = VfsPath> + '_ {
        self.layers.keys().cloned()
    }

    pub fn embedded(&mut self, reading: &Reading, entries: &mut [BinderFile]) -> Result<Vec<Note>> {
        let mut notes = Vec::new();
        for write in self.embedded.drain(..) {
            let Some(index) = find(entries, &write.slot.name)? else { return Err(conflict(&write.slot.name)) };
            notes.push(replace(reading, write, &mut entries[index])?);
        }
        Ok(notes)
    }

    /// Read and validate all layer binders before the model binder is changed.
    pub fn layers(&mut self, reading: &Reading, files: &SaveFiles) -> Result<Vec<(Vec<DocId>, Prepared)>> {
        let fs = files.files().fs();
        let mut prepared = Vec::new();
        for (path, changes) in self.layers.drain(..) {
            let (mut binder, review) = ModelBinder::read_for_save(files, &path, reading)?;
            let mut notes = Vec::new();
            let mut owners = Vec::new();
            for (doc, write, other) in changes {
                owners.push(doc);
                let name = &write.slot.name;
                let existing = match binder.as_ref() {
                    Some(b) => find(b.files(), name)?,
                    None => None,
                };
                if let (Some(b), Some(i)) = (binder.as_mut(), existing) {
                    notes.push(replace(reading, write, &mut b.files_mut()[i])?);
                    continue;
                }
                if write.digest().is_some() {
                    return Err(conflict(name));
                }
                let other_path = other.path.as_ref().ok_or_else(|| missing(name))?;
                let mut source = ModelBinder::read(fs, other_path, reading)?;
                let donor = if let Some(b) = source.as_ref() {
                    let index = find(b.files(), &other.name)?;
                    index.map(|i| &b.files()[i]).or_else(|| binder.is_none().then(|| b.files().first()).flatten())
                } else {
                    None
                };
                let donor = donor.or_else(|| binder.as_ref()?.files().first()).ok_or_else(|| missing(name))?;
                let mut entry = donor.clone();
                entry.name = Some(renamed(entry.name.as_deref().ok_or_else(|| missing(name))?, name)?);
                if binder.is_none() {
                    let mut new = source.take().ok_or_else(|| missing(name))?;
                    new.files_mut().clear();
                    binder = Some(new);
                }
                let target = binder.as_mut().ok_or_else(|| missing(name))?;
                if let Some(id) = target.files().iter().map(|f| f.id).max() {
                    entry.id = id.checked_add(1).ok_or_else(|| AppError::invalid("Collision binder ID overflow"))?;
                }
                notes.push(encode(reading, write, &mut entry)?);
                target.files_mut().push(entry);
            }
            if let Some(binder) = binder {
                prepared.push((owners, Prepared { path, binder, review, notes }));
            }
        }
        Ok(prepared)
    }
}

fn conflict(name: &str) -> AppError {
    AppError::conflict(format!("Collision {name} changed on disk. Reload the model before saving."))
}
fn missing(name: &str) -> AppError {
    AppError::not_found(format!("No collision layer template for {name}"))
}

fn replace(reading: &Reading, write: Write, entry: &mut BinderFile) -> Result<Note> {
    if write.digest() != Some(digest(&entry.bytes)) {
        return Err(conflict(&write.slot.name));
    }
    encode(reading, write, entry)
}

fn encode(reading: &Reading, write: Write, entry: &mut BinderFile) -> Result<Note> {
    let bytes = write.document().write()?;
    let (_, kind) = sb_containers::unwrap_dcx(&entry.bytes, &reading.options())?;
    entry.bytes = if kind == DcxType::None { bytes } else { dcx::compress(&bytes, kind)? };
    Ok(Note { write, digest: digest(&entry.bytes) })
}

fn renamed(path: &str, name: &str) -> Result<String> {
    let old = pure_file_name(path);
    if old.is_empty() {
        return Err(missing(name));
    }
    let at = path.rfind(old).ok_or_else(|| missing(name))?;
    Ok(format!("{}{name}{}", &path[..at], &path[at + old.len()..]))
}

pub(crate) struct Prepared {
    path: VfsPath,
    binder: ModelBinder,
    review: WriteReview,
    notes: Vec<Note>,
}
impl Prepared {
    pub fn write(self, files: &SaveFiles) -> Result<()> {
        self.binder.write_reviewed(files, &self.path, self.review)?;
        self.notes.into_iter().for_each(Note::written);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layer_name_replaces_only_the_last_filename_stem() {
        assert_eq!(
            renamed(r"N:\asset\AEG000_001_l\AEG000_001_l.hkx.dcx", "AEG000_001_h").unwrap(),
            r"N:\asset\AEG000_001_l\AEG000_001_h.hkx.dcx"
        );
    }
}
