//! ER multiplayer forbidden regions. Empty maps get a document only on first edit.

use super::{store::Slot, writing::Original, Writing};
use crate::session::{FileKind, MapBank, MapSession, MapSource, OpenMap, Publish};
use sb_containers::DcxType;
use sb_contract::{AppError, Changes, Description, DocId, Project, ProjectType, Result, TaskContext};
use sb_edit::PendingFile;
use sb_io::SoulsFile;
use sb_mapfiles::Mfr;
use sb_maps::read::read_options;
use sb_project::{project_model::ProjectModel, vfs::VfsPath};
use std::sync::Arc;

pub(super) struct Bank;
const KIND: FileKind = FileKind::MFR;

#[derive(Default)]
struct File {
    document: Option<Arc<Mfr>>,
    original: Option<Arc<Original>>,
}

fn path(map: &str) -> Result<VfsPath> {
    let area = map.get(..3).ok_or_else(|| AppError::invalid("Invalid map ID"))?;
    VfsPath::new(&format!("/map/{area}/{map}/{map}.mfr.dcx"))
}

/// Read the current boxes. Their spatial cells are recalculated on edit.
pub fn get(project: &Project, map: DocId) -> Result<Option<Arc<Mfr>>> {
    Ok(Slot::<File>::find(project, map, KIND)?.and_then(|(_, s)| s.current.document.clone()))
}

/// Whether the boxes differ from what the editor read when it opened this map.
pub fn modified(project: &Project, map: DocId) -> Result<bool> {
    Ok(Slot::<File>::find(project, map, KIND)?.is_some_and(|(_, s)| s.current.document != s.first.document))
}

/// Replace a map's boxes as one history step. A file can be created on a map which had none.
pub fn replace(
    project: &mut Project,
    map: DocId,
    mut document: Mfr,
    description: Description,
) -> Result<Option<Changes>> {
    if project.parts.get::<ProjectModel>()?.descriptor.project_type != ProjectType::ER {
        return Err(AppError::refused("Forbidden regions are only available in Elden Ring"));
    }
    document.update_cells();
    let (doc, original) = if let Some((doc, slot)) = Slot::<File>::find(project, map, KIND)? {
        if slot.current.document.as_deref() == Some(&document) {
            return Ok(None);
        }
        (doc, slot.current.original.clone())
    } else {
        let path = path(project.parts.get::<MapSession>()?.map(map)?.name())?;
        if !super::store::can_create(project, map, KIND, "") {
            return Err(AppError::conflict("Could not read the existing MFR file"));
        }
        (Slot::open(project, map, KIND, path, File::default())?, None)
    };
    let next = File { document: Some(Arc::new(document)), original };
    Slot::replace(project, map, doc, next, description).map(Some)
}

impl MapBank for Bank {
    fn kind(&self) -> FileKind {
        KIND
    }
    fn read(&self, _: &TaskContext, source: &MapSource) -> Result<Option<Publish>> {
        let game = source.model.descriptor.project_type;
        if game != ProjectType::ER {
            return Ok(None);
        }
        let path = path(&source.map.name)?;
        let Some(bytes) = source.model.files.fs().try_read(&path)? else {
            return Ok(Some(Box::new(|project, map| super::store::scanned(project, map, KIND, Default::default()))));
        };
        let (document, original) = Original::read::<Mfr>(bytes, &read_options(game, &source.settings))?;
        let file = File { document: Some(Arc::new(document)), original: Some(Arc::new(original)) };
        Ok(Some(Box::new(move |project, map| Slot::open(project, map, KIND, path, file).map(drop))))
    }
    fn unload(&self, project: &mut Project, map: DocId) {
        Slot::<File>::unload(project, map, KIND);
    }
    fn save(&self, project: &Project, map: &OpenMap, due: &[DocId]) -> Result<Vec<PendingFile>> {
        let mut jobs = Vec::new();
        for file in map.files().iter().filter(|file| due.contains(&file.doc)) {
            let Some(slot) = Slot::<File>::get(project, file.doc) else { continue };
            let writing = Writing::new(project)?;
            let path = file.path.clone();
            jobs.push(slot.pending(file.doc, vec![path.clone()], move |files, saved, next, created| {
                let Some(document) = &next.document else {
                    if saved.document.is_some() && next.original.is_none() {
                        created.remove(files, &path)?;
                    }
                    return Ok(());
                };
                let bytes = document.to_bytes()?;
                match &next.original {
                    Some(original) => files.write(&path, &original.pack(&writing, bytes)?),
                    None => created.write(files, &path, writing.pack(bytes, DcxType::DcxKrak)?),
                }
            }));
        }
        Ok(jobs)
    }
}
