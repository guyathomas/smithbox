//! NVA files: where the nav meshes of a map are, and how they are connected. Those of Armored Core VI also have a file for
//! the volume that enemies fly in.

use sb_containers::{read_file_with, write_file, DcxType, ReadOptions};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, TaskContext};
use sb_edit::{PendingFile, SaveFiles};
use sb_fields::Step;
use sb_havok::HavokProfile;
use sb_io::SoulsFile;
use sb_maps::read::read_options;
use sb_nav::Nva;
use sb_navmesh::nav_model::{file_name_from_entry, NavGameProfile};
use sb_project::project_model::{self, FileEntry, ProjectModel};
use sb_project::vfs::{ProjectFiles, Text, VfsPath};
use sb_settings::Settings;

use super::bank::has_havok_nav_meshes;
use super::store::HavokFiles;
use crate::session::{
    explained, EntityData, EntityKind, FileKind, MapBank, MapSession, MapSource, NewFile, NewNode, OpenFile, OpenMap,
    Placed, Publish,
};

/// Shows the NVA or NVVA file of a map and saves it (`LoadNVA`, `SaveNVA`, `LoadNVVA`, `SaveNVVA`).
pub(super) struct NavDataBank(pub FileKind);

impl MapBank for NavDataBank {
    fn kind(&self) -> FileKind {
        self.0
    }

    fn read(&self, _: &TaskContext, source: &MapSource) -> Result<Option<Publish>> {
        let Some(entry) = entry(&source.model, self.0, &source.map.name) else { return Ok(None) };
        let game = source.model.descriptor.project_type;
        let options = read_options(game, &source.settings);
        let (nva, _) = match read_if_present(&source.model.files, &entry.path, &options, &source.text) {
            Ok(Some(file)) => file,
            // The locator includes possible companion paths. Plenty of maps have no nav mesh file.
            Ok(None) => return Ok(None),
            Err(error) => {
                tracing::error!(details = error.details.as_deref().unwrap_or_default(), "{error}");
                return Ok(None);
            }
        };
        let (kind, path) = (self.0, entry.path.clone());
        Ok(Some(Box::new(move |project, map| {
            let paths = entries_of(&nva);
            // The entries of Dark Souls III have the offset of the map in them already
            let at_root = game == ProjectType::DS3 && kind == FileKind::NVA;
            let data = EntityData::object(nva);
            let node = NewNode { at_root, data, kind: EntityKind::Navmesh, children: Vec::new() };
            let doc = MapSession::open_file(project, map, NewFile { kind, path, node: Some(node) })?;
            let open = project.parts.get::<MapSession>()?.map(map)?;
            let Some(of) = open.files().iter().find(|file| file.doc == doc).and_then(|file| file.node) else {
                return Ok(());
            };
            let first = open.objects().len();
            let placed = |(index, path): (usize, String)| {
                let data = EntityData::Inside { of, path: path.parse()? };
                let id = project.new_id();
                Ok(Placed { id, index: first + index, parent: of, child_index: index, kind: EntityKind::Navmesh, data })
            };
            let objects = paths.into_iter().enumerate().map(placed).collect::<Result<Vec<_>>>()?;
            project.parts.get_mut::<MapSession>()?.edit(map)?.insert(objects)
        })))
    }

    fn save(&self, project: &Project, map: &OpenMap, due: &[DocId]) -> Result<Vec<PendingFile>> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let options = read_options(game, &project.shared.get::<Settings>());
        let text = sb_core::app_host::text(&project.shared);
        let files = map.files().iter().filter(|file| due.contains(&file.doc));
        files.map(|file| pending_file(map, file, options, text.clone())).collect()
    }
}

/// The objects of a file, by their paths in it.
fn entries_of(nva: &Nva) -> Vec<String> {
    let count = |count: Option<usize>| 0..count.unwrap_or_default();
    let navmeshes = count(nva.navmeshes.as_ref().map(|section| section.entries.len()));
    let connectors = count(nva.level_connectors.as_ref().map(|section| section.entries.len()));
    let navmeshes = navmeshes.map(|index| format!("Navmeshes.Items[{index}]"));
    navmeshes.chain(connectors.map(|index| format!("LevelConnectors.Items[{index}]"))).collect()
}

fn entry<'a>(model: &'a ProjectModel, kind: FileKind, map: &str) -> Option<&'a FileEntry> {
    let kind = match kind {
        FileKind::NVA if has_havok_nav_meshes(model) => project_model::FileKind::Navmeshes,
        FileKind::NVVA if model.descriptor.project_type == ProjectType::AC6 => project_model::FileKind::NavVolumes,
        _ => return None,
    };
    model.locator.list(kind).iter().find(|entry| entry.name == map)
}

fn read(files: &ProjectFiles, path: &VfsPath, options: &ReadOptions, text: &Text) -> Result<(Nva, DcxType)> {
    read_if_present(files, path, options, text)?
        .ok_or_else(|| explained(text("MAP_Data_Failed_Find_VPS", &[path.as_str()]), files.fs().missing(path)))
}

fn read_if_present(
    files: &ProjectFiles,
    path: &VfsPath,
    options: &ReadOptions,
    text: &Text,
) -> Result<Option<(Nva, DcxType)>> {
    let failed = |key: &str, error: AppError| explained(text(key, &[path.as_str()]), error);
    let data = files.fs().try_read(path).map_err(|error| failed("MAP_Data_Failed_Read_VPS", error))?;
    data.map(|bytes| {
        read_file_with::<Nva>(&bytes, options).map_err(|error| failed("MAP_Data_Failed_Read_NVA", error.into()))
    })
    .transpose()
}

fn pending_file(map: &OpenMap, file: &OpenFile, options: ReadOptions, text: Text) -> Result<PendingFile> {
    let node = file.node.ok_or_else(|| AppError::internal("The nav meshes have no object"))?;
    let nva = map.entity(node)?.data().downcast_ref::<Nva>().cloned();
    let nva = nva.ok_or_else(|| AppError::internal("The object of the nav meshes isn't their file"))?;
    let path = file.path.clone();
    Ok(PendingFile::new(file.path.as_str(), vec![file.doc], vec![path.clone()], move |files| {
        write(files, &path, &nva, &options, &text)
            .map_err(|error| explained(text("MAP_Data_Failed_Write_NVA", &[path.as_str()]), error))
    }))
}

/// Leaves a file alone that has the same already, so that one of the game doesn't get into the project.
fn write(files: &SaveFiles, path: &VfsPath, nva: &Nva, options: &ReadOptions, text: &Text) -> Result<()> {
    let (old, compression) = read(files.files(), path, options, text)?;
    if old.to_bytes()? == nva.to_bytes()? {
        return Ok(());
    }
    files.write(path, &write_file(nva, compression)?)
}

/// The nav mesh file that each entry of the NVA of a map shows, by the id of its object (`MapContainer.LoadNVA`). The view
/// of the map draws them.
pub fn nav_mesh_files(project: &Project, map: DocId) -> Result<Vec<(u32, String)>> {
    let map = project.parts.get::<MapSession>()?.map(map)?;
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    let Some(node) = map.files().iter().find(|file| file.kind == FileKind::NVA).and_then(|file| file.node) else {
        return Ok(Vec::new());
    };
    let root = map.entity(node)?;
    let navmeshes = root.data().downcast_ref::<Nva>().and_then(|nva| nva.navmeshes.as_ref());
    let profile = HavokProfile::from_game(&format!("{game:?}")).map(NavGameProfile::of_havok);
    let Some((navmeshes, profile)) = navmeshes.zip(profile) else { return Ok(Vec::new()) };
    let store = project.parts.get::<HavokFiles>()?;
    let names: Vec<_> = store.of(map.id(), FileKind::Navmesh).map(super::HavokFile::name).collect();
    let file = |id: &u32| {
        let EntityData::Inside { path, .. } = map.entity(*id).ok()?.data() else { return None };
        let [Step::Field(list), .., Step::Index(index)] = path.steps() else { return None };
        let entry = navmeshes.entries.get(*index).filter(|_| *list == "Navmeshes")?;
        Some((*id, file_name_from_entry(map.name(), entry, profile, names.iter().copied())))
    };
    Ok(root.children().iter().filter_map(file).collect())
}
