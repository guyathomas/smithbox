//! A tile connection belongs to both maps. There is one document and one saved revision for
//! the pair even when both maps load in parallel or an edit creates a new connection.

use super::{store::Slot, writing::Original, Writing};
use crate::session::{FileKind, MapBank, MapSession, MapSource, OpenFile, OpenMap, Publish};
use indexmap::IndexMap;
use sb_containers::DcxType;
use sb_contract::{AppError, Changes, Description, DocId, Project, ProjectType, Result, TaskContext};
use sb_edit::PendingFile;
use sb_io::SoulsFile;
use sb_maps::read::read_options;
use sb_nav::Nvc;
use sb_navmesh::nav_model::{nvc_path, packed_map_id, NvcFile};
use sb_project::{project_model::ProjectModel, vfs::VfsPath};
use std::{collections::HashSet, sync::Arc};

pub(super) struct Bank;
const KIND: FileKind = FileKind::NVC;

#[derive(Clone)]
struct File {
    name: String,
    document: Option<Arc<NvcFile>>,
    compression: DcxType,
    original: Option<Arc<Original>>,
}

fn belongs(name: &str, map: &str) -> bool {
    name.len() == 25 && (name.get(..12) == Some(map) || name.get(13..) == Some(map))
}

fn supported(game: ProjectType) -> bool {
    matches!(
        game,
        ProjectType::ER
            | ProjectType::NR
            | ProjectType::DB_NT
            | ProjectType::AC6
            | ProjectType::DS3
            | ProjectType::BB
            | ProjectType::SDT
    )
}

pub(super) fn listed(model: &ProjectModel, id: &str) -> IndexMap<String, VfsPath> {
    let mut result = IndexMap::new();
    for entry in model.locator.files().iter().filter(|e| &*e.extension == "nvc" && belongs(&e.name, id)) {
        result.entry(entry.name.clone()).or_insert_with(|| entry.path.clone());
    }
    result
}

struct Scan {
    found: Vec<(VfsPath, File)>,
    damaged: HashSet<String>,
}

fn load(source: &MapSource, cx: &TaskContext) -> Result<Scan> {
    let model = &source.model;
    let map = &source.map.name;
    let mut names = listed(model, map);
    // Newly saved files can outlive both tiles before the next project scan.
    for file in model.files.project().list(&VfsPath::new("/map/nvc")?)? {
        if file.is_folder {
            continue;
        }
        let name = file.name.to_ascii_lowercase();
        let Some(name) = name.strip_suffix(".nvc.dcx").filter(|n| belongs(n, map)) else { continue };
        names.entry(name.to_owned()).or_insert(VfsPath::new(&nvc_path(name))?);
    }
    let mut result = Scan { found: Vec::new(), damaged: HashSet::new() };
    let options = read_options(model.descriptor.project_type, &source.settings);
    for (name, path) in names {
        cx.check()?;
        let read = || -> Result<Option<File>> {
            let Some(bytes) = model.files.fs().try_read(&path)? else { return Ok(None) };
            let (nvc, raw) = Original::read::<Nvc>(bytes, &options)?;
            let document = Some(Arc::new(NvcFile { name: name.clone(), nvc }));
            Ok(Some(File {
                name: name.clone(),
                document,
                compression: raw.compression(),
                original: Some(Arc::new(raw)),
            }))
        };
        match read() {
            Ok(Some(data)) => result.found.push((path, data)),
            Ok(None) => {}
            Err(e) => {
                result.damaged.insert(name);
                tracing::error!("Reading {path} failed: {e}");
            }
        }
    }
    Ok(result)
}

fn files(project: &Project, map: DocId) -> Result<impl Iterator<Item = (&OpenFile, &File)>> {
    let map = project.parts.get::<MapSession>()?.map(map)?;
    Ok(map
        .files()
        .iter()
        .filter(|f| f.kind == KIND)
        .filter_map(move |file| Some((file, Slot::<File>::get(project, file.doc)?.current.as_ref()))))
}

fn attach(project: &mut Project, map: DocId, path: VfsPath, data: File) -> Result<DocId> {
    let name = data.name.clone();
    let doc = Slot::open(project, map, KIND, path.clone(), data)?;
    let session = project.parts.get_mut::<MapSession>()?;
    let others: Vec<_> =
        session.maps().iter().filter(|m| m.id() != map && belongs(&name, m.name())).map(OpenMap::id).collect();
    let file = OpenFile { doc, kind: KIND, path, node: None };
    for other in others {
        session.attach_nvc(other, file.clone())?;
    }
    Ok(doc)
}

fn publish(project: &mut Project, map: DocId, read: Scan) -> Result<()> {
    let session = project.parts.get::<MapSession>()?;
    let name = session.map(map)?.name();
    let mut seen = HashSet::new();
    let mut shared = Vec::new();
    for other in session.maps().iter().filter(|m| m.id() != map) {
        for (file, data) in files(project, other.id())? {
            if belongs(&data.name, name) && seen.insert(data.name.clone()) {
                shared.push(file.clone());
            }
        }
    }
    let session = project.parts.get_mut::<MapSession>()?;
    for file in shared {
        session.attach_nvc(map, file)?;
    }
    for (path, data) in read.found {
        if seen.insert(data.name.clone()) {
            attach(project, map, path, data)?;
        }
    }
    super::store::scanned(project, map, KIND, read.damaged)
}

impl MapBank for Bank {
    fn kind(&self) -> FileKind {
        KIND
    }
    fn read(&self, cx: &TaskContext, source: &MapSource) -> Result<Option<Publish>> {
        if !supported(source.model.descriptor.project_type) {
            return Ok(None);
        }
        let read = load(source, cx)?;
        Ok(Some(Box::new(move |project, map| publish(project, map, read))))
    }
    fn unload(&self, project: &mut Project, map: DocId) {
        Slot::<File>::unload(project, map, KIND);
    }
    fn save(&self, project: &Project, map: &OpenMap, due: &[DocId]) -> Result<Vec<PendingFile>> {
        let mut jobs = Vec::new();
        for file in map.files().iter().filter(|f| due.contains(&f.doc)) {
            let Some(slot) = Slot::<File>::get(project, file.doc) else { continue };
            let writing = Writing::new(project)?;
            let path = file.path.clone();
            jobs.push(slot.pending(file.doc, vec![path.clone()], move |files, saved, next, created| {
                if saved.document == next.document {
                    return Ok(());
                }
                let Some(document) = &next.document else {
                    if next.original.is_none() {
                        created.remove(files, &path)?;
                    }
                    return Ok(());
                };
                let bytes = document.nvc.to_bytes()?;
                if let Some(original) = &next.original {
                    files.write(&path, &original.pack(&writing, bytes)?)
                } else {
                    created.write(files, &path, writing.pack(bytes, next.compression)?)
                }
            }));
        }
        Ok(jobs)
    }
}

/// Both maps receive pointers to the same connection, including files made during this session.
pub fn current(project: &Project, map: DocId) -> Result<Vec<Arc<NvcFile>>> {
    Ok(files(project, map)?.filter_map(|(_, f)| f.document.clone()).collect())
}

/// For the stitch planner, including neighbouring maps that have not been opened yet.
pub fn known(project: &Project) -> Result<HashSet<String>> {
    let mut names: HashSet<_> = project
        .parts
        .get::<ProjectModel>()?
        .locator
        .files()
        .iter()
        .filter(|e| &*e.extension == "nvc")
        .map(|e| e.name.clone())
        .collect();
    for map in project.parts.get::<MapSession>()?.maps() {
        names.extend(current(project, map.id())?.iter().map(|f| f.name.clone()));
    }
    Ok(names)
}

fn compression(project: &Project) -> Result<DcxType> {
    for map in project.parts.get::<MapSession>()?.maps() {
        if let Some((_, f)) = files(project, map.id())?.find(|(_, f)| f.compression != DcxType::None) {
            return Ok(f.compression);
        }
    }
    Ok(DcxType::DcxKrak)
}

/// Replace one connection or add a new one. A caller with several changes uses a map history group.
pub fn replace(project: &mut Project, map: DocId, file: NvcFile, description: Description) -> Result<Option<Changes>> {
    let model = project.parts.get::<ProjectModel>()?;
    let id = project.parts.get::<MapSession>()?.map(map)?.name();
    if !supported(model.descriptor.project_type)
        || !belongs(&file.name, id)
        || file.name.as_bytes().get(12) != Some(&b'_')
        || file.map_a() == file.map_b()
        || packed_map_id(file.map_a()).is_none()
        || packed_map_id(file.map_b()).is_none()
    {
        return Err(AppError::invalid("Invalid NVC connection name for this map"));
    }
    let existing = files(project, map)?.find(|(_, f)| f.name == file.name).map(|(open, f)| (open.doc, f.clone()));
    let (doc, mut data) = if let Some((doc, old)) = existing {
        if old.document.as_deref() == Some(&file) {
            return Ok(None);
        }
        (doc, old)
    } else {
        if !super::store::can_create(project, map, KIND, &file.name) {
            return Err(AppError::conflict("Could not read the existing NVC file"));
        }
        let path = VfsPath::new(&nvc_path(&file.name))?;
        let data = File { name: file.name.clone(), document: None, compression: compression(project)?, original: None };
        let doc = attach(project, map, path, data.clone())?;
        (doc, data)
    };
    data.document = Some(Arc::new(file));
    Slot::replace(project, map, doc, data, description).map(Some)
}
