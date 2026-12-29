//! Inspect an overwrite without adding its target to the open map. A rejected
//! preview must not leave a stale document in the editor for the next attempt.
use super::{
    archive::{data_path, listed_name, read_document, Reading},
    bank::{loose_path, reading},
    files::{Content, Place},
    HavokFiles,
};
use crate::{companion::Fingerprint, session::FileKind};
use sb_containers::{unwrap_dcx, BinderFileHeader, Bxf3, Bxf3Reader, Bxf4Reader};
use sb_contract::{AppError, DocId, Project, Result, TaskContext};
use sb_havok::{file::read_compendium, HavokDocument};
use sb_project::{project_model::ProjectModel, vfs::ProjectFiles};
use std::sync::Arc;

struct Source {
    bytes: Option<Vec<u8>>,
    types: Option<Vec<u8>>,
}

impl Source {
    fn read(files: &ProjectFiles, place: &Place, name: &str, reading: &Reading) -> Result<Self> {
        let path = match place {
            Place::Folder(folder) => {
                let bytes = files.fs().try_read(&loose_path(folder, name)?)?.map(|b| b.to_vec());
                return Ok(Self { bytes, types: None });
            }
            Place::Binder(path) => path,
        };
        let body = data_path(path).ok_or_else(|| AppError::invalid("Invalid collision binder path"))?;
        let [header, data] = files.read_pair(path, &body, |p| files.fs().read(p))?;
        // Only the BDF header is needed for the directory. Don't copy or
        // decompress all the other collisions for each change of a tool option.
        let start = data[..data.len().min(0x40)].to_vec();
        let options = &reading.options;
        let entries = if Bxf3::is_bhd(&header, options) {
            std::mem::take(&mut Bxf3Reader::new(&header, start, options)?.files)
        } else {
            std::mem::take(&mut Bxf4Reader::new(&header, start, options)?.files)
        };
        let contents = |f: &BinderFileHeader| -> Result<_> { Ok(f.contents(&data, options)?.0.into_owned()) };
        let mut selected = entries.iter().filter(|f| {
            f.name
                .as_deref()
                .and_then(|n| listed_name(FileKind::Collision, n))
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        });
        let bytes = selected.next().map(contents).transpose()?;
        if selected.next().is_some() {
            return Err(Fingerprint::changed(&reading.text, name));
        }
        let types = entries
            .iter()
            .find(|f| f.name.as_deref().is_some_and(|n| n.contains(".compendium")))
            .map(contents)
            .transpose()?;
        Ok(Self { bytes, types })
    }
}

/// A collision document as it was reviewed, including any unsaved local work
/// and the bytes it was based on. Other members may change independently.
pub struct CollisionReview {
    archive: DocId,
    name: String,
    disk: Fingerprint,
    types: Fingerprint,
    document: Arc<HavokDocument>,
}

impl CollisionReview {
    pub fn read(cx: &TaskContext, map: DocId, name: &str) -> Result<Self> {
        let (archive, place, cached, files, reading) = cx.read(|p| {
            let store = p.parts.get::<HavokFiles>()?;
            let mut matches = store
                .archives(map, FileKind::Collision)
                .into_iter()
                .filter_map(|(doc, archive)| Some((doc, &archive.place, archive.find(name).filter(|f| f.is_there())?)));
            let reading = reading(p)?;
            let changed = || Fingerprint::changed(&reading.text, name);
            let (archive, place, file) = matches.next().ok_or_else(changed)?;
            if matches.next().is_some() {
                return Err(changed());
            }
            let cached = file.document().map(|doc| (doc.clone(), *file.disk.lock()));
            Ok((archive, place.clone(), cached, p.parts.get::<ProjectModel>()?.files.clone(), reading))
        })?;
        let source = Source::read(&files, &place, name, &reading)?;
        let (document, disk) = if let Some((document, disk)) = cached {
            disk.check(source.bytes.as_deref(), &reading.text, name)?;
            (document, disk)
        } else {
            let bytes = source.bytes.as_deref().ok_or_else(|| Fingerprint::changed(&reading.text, name))?;
            let types = source
                .types
                .as_deref()
                .map(|bytes| {
                    let (plain, _) = unwrap_dcx(bytes, &reading.options)?;
                    read_compendium(&plain, reading.profile).map(Arc::new)
                })
                .transpose()?;
            (Arc::new(read_document(bytes, &reading, types.as_ref())?), Fingerprint::of(bytes))
        };
        let types = source.types.as_deref().map(Fingerprint::of).unwrap_or_default();
        Ok(Self { archive, name: name.to_owned(), disk, types, document })
    }

    pub fn document(&self) -> &HavokDocument {
        &self.document
    }

    /// A preview can add one layer while overwriting another. Check the new
    /// member before changing either layer. Undo can leave our own saved bytes
    /// on disk even though the editor no longer lists the member.
    pub fn check_new(cx: &TaskContext, map: DocId, name: &str) -> Result<()> {
        let (place, disk, files, reading) = cx.read(|p| {
            let kind = FileKind::Collision;
            let archives = p.parts.get::<HavokFiles>()?.archives(map, kind);
            let (_, archive, known) = super::steps::destination(&archives, kind, name)?;
            let reading = reading(p)?;
            let disk = match known {
                Some(file) if file.is_there() => return Err(Fingerprint::changed(&reading.text, name)),
                Some(file) => *file.disk.lock(),
                None => Fingerprint::default(),
            };
            Ok((archive.place.clone(), disk, p.parts.get::<ProjectModel>()?.files.clone(), reading))
        })?;
        let source = Source::read(&files, &place, name, &reading)?;
        disk.check(source.bytes.as_deref(), &reading.text, name)
    }

    /// Recheck all targets before editing the map or queuing any writes.
    pub fn check(&self, cx: &TaskContext) -> Result<()> {
        let (place, files, reading) = cx.read(|p| {
            let archives = &p.parts.get::<HavokFiles>()?.archives;
            let place =
                &archives.get(&self.archive).ok_or_else(|| AppError::not_found("Collision archive closed"))?.place;
            Ok((place.clone(), p.parts.get::<ProjectModel>()?.files.clone(), reading(p)?))
        })?;
        let source = Source::read(&files, &place, &self.name, &reading)?;
        self.disk.check(source.bytes.as_deref(), &reading.text, &self.name)?;
        self.types.check(source.types.as_deref(), &reading.text, &self.name)
    }

    /// Supply the original to undo and the normal member-specific save guard.
    /// A different tool can also have opened this file without changing it.
    pub fn original(&self, p: &mut Project) -> Result<Arc<HavokDocument>> {
        let stale = || AppError::conflict(format!("Review {} again before overwriting it", self.name));
        let archives = &mut p.parts.get_mut::<HavokFiles>()?.archives;
        let file = archives.get_mut(&self.archive).and_then(|a| a.find_mut(&self.name)).ok_or_else(stale)?;
        if matches!(file.content, Content::Stored) {
            *file.disk.lock() = self.disk;
            file.content = Content::Document(self.document.clone());
            file.saved = file.content.clone();
            file.is_broken = false;
        }
        let current = file.document().ok_or_else(stale)?;
        if *file.disk.lock() != self.disk || (file.is_unsaved() && !Arc::ptr_eq(current, &self.document)) {
            return Err(stale());
        }
        Ok(current.clone())
    }
}
