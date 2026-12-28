//! NavigationBank for games with Havok navigation. Assemble the NVA, shared tile connections
//! and the map's live HKX documents. The existing Havok bank owns file I/O and binder IDs.

mod nva;
use super::nvc;
use crate::{
    havok_banks::{read_files, replace_files, HavokFiles, NewContent},
    session::{history, EntityData, FileKind, MapSession, OpenMap},
};
use indexmap::IndexMap;
use sb_contract::{AppError, Changes, Description, DocId, Project, Result, TaskContext};
use sb_edit::Edit;
use sb_havok::{HavokDocument, HavokProfile};
use sb_maps::read::read_options;
use sb_nav::Nva;
use sb_navmesh::nav_model::{self, NavGameProfile, NavigationMap, NavmeshFile, NvcFile};
use sb_project::{project_model::ProjectModel, vfs::VfsPath};
use sb_settings::Settings;
use std::{collections::HashSet, sync::Arc};

#[derive(Clone)]
struct File {
    name: String,
    id: Option<i32>,
    document: Option<Arc<HavokDocument>>,
}

/// A version of a loaded map, including changes that don't touch the MSB. On save a newly
/// created mesh may receive a binder ID without an edit, which invalidates the old snapshot.
#[derive(Clone)]
pub struct Snapshot {
    map: DocId,
    root: u32,
    changes: u64,
    versions: Vec<(DocId, Option<u32>)>,
    files: Vec<File>,
    data: Arc<NavigationMap>,
}

fn versions(project: &Project, map: &OpenMap) -> Vec<(DocId, Option<u32>)> {
    map.files()
        .iter()
        .filter(|f| matches!(f.kind, FileKind::NVA | FileKind::NVC | FileKind::Navmesh))
        .map(|f| (f.doc, project.documents().version(f.doc)))
        .collect()
}

fn profile(project: &ProjectModel) -> Result<&'static HavokProfile> {
    let game = project.descriptor.project_type;
    HavokProfile::from_game(game.folder()).ok_or_else(|| AppError::unsupported("The game has no Havok navigation"))
}

struct Source {
    name: String,
    profile: &'static NavGameProfile,
    root: u32,
    nva: EntityData,
    changes: u64,
    versions: Vec<(DocId, Option<u32>)>,
    files: Vec<File>,
    connections: Vec<Arc<NvcFile>>,
}

impl Source {
    fn capture(project: &Project, map: DocId) -> Result<Option<Self>> {
        let open = project.parts.get::<MapSession>()?.map(map)?;
        let Some(root) = open.files().iter().find(|f| f.kind == FileKind::NVA).and_then(|f| f.node) else {
            return Ok(None);
        };
        let profile = NavGameProfile::of_havok(profile(project.parts.get::<ProjectModel>()?)?);
        let bank = project.parts.get::<HavokFiles>()?;
        let files = bank
            .of(map, FileKind::Navmesh)
            .map(|f| File { name: f.name().to_owned(), id: f.binder_id(), document: f.document().cloned() })
            .collect();
        Ok(Some(Self {
            name: open.name().to_owned(),
            profile,
            root,
            nva: open.entity(root)?.data().clone(),
            changes: open.changes(),
            versions: versions(project, open),
            files,
            connections: nvc::current(project, map)?,
        }))
    }

    fn build(self, cx: &TaskContext, map: DocId) -> Result<Snapshot> {
        let mut files = IndexMap::new();
        for file in &self.files {
            cx.check()?;
            let Some(document) = &file.document else { continue };
            let mut data = NavmeshFile::new(&file.name, document.clone())?;
            data.binder_id = file.id;
            if files.insert(file.name.clone(), data).is_some() {
                return Err(AppError::invalid(format!("Duplicate nav mesh {}", file.name)));
            }
        }
        let nva = self.nva.downcast_ref::<Nva>().cloned().ok_or_else(|| AppError::invalid("Missing NVA document"))?;
        let connections = self.connections.into_iter().map(Arc::unwrap_or_clone).collect();
        let data = Arc::new(NavigationMap::new(self.name, nva, files, connections, self.profile));
        Ok(Snapshot { map, root: self.root, changes: self.changes, versions: self.versions, files: self.files, data })
    }
}

impl Snapshot {
    /// Load unread documents on the task thread. Returns None for a map without NVA data.
    pub fn read(cx: &TaskContext, map: DocId) -> Result<Option<Self>> {
        if !cx.read(|p| Ok(has_nva(p.parts.get::<MapSession>()?.map(map)?)))? {
            return Ok(None);
        }
        read_files(cx, map, FileKind::Navmesh, None)?;
        cx.read(|p| Source::capture(p, map))?.map(|s| s.build(cx, map)).transpose()
    }

    pub fn data(&self) -> &NavigationMap {
        &self.data
    }

    pub fn matches(&self, project: &Project) -> bool {
        let Ok(open) = project.parts.get::<MapSession>().and_then(|s| s.map(self.map)) else { return false };
        if self.changes != open.changes() || self.versions != versions(project, open) {
            return false;
        }
        let Ok(store) = project.parts.get::<HavokFiles>() else { return false };
        let mut files = store.of(self.map, FileKind::Navmesh);
        for source in &self.files {
            let Some(current) = files.next() else { return false };
            if current.name() != source.name || current.binder_id() != source.id {
                return false;
            }
            match (current.document(), &source.document) {
                (Some(a), Some(b)) if Arc::ptr_eq(a, b) => {}
                (None, None) => {}
                _ => return false,
            }
        }
        files.next().is_none()
    }

    /// One atomic history group across the edited HKX files, NVC links and NVA object tree.
    pub fn replace(&self, project: &mut Project, next: NavigationMap, description: Description) -> Result<Changes> {
        if !self.matches(project) {
            return Err(AppError::conflict("Map navigation changed during the edit"));
        }
        let before = self.data();
        if before.map_id != next.map_id
            || before.profile.game != next.profile.game
            || before.name_base != next.name_base
        {
            return Err(AppError::invalid("Navigation data belongs to another map or game"));
        }
        let mut files = Vec::new();
        let mut names = HashSet::new();
        for (name, file) in &next.files {
            if file.name != *name
                || name.is_empty()
                || name.contains(['/', '\\', ':', '.', '\0'])
                || !names.insert(name.to_ascii_lowercase())
            {
                return Err(AppError::invalid("Invalid or duplicate nav mesh name"));
            }
            if before.files.get(name).is_some_and(|f| Arc::ptr_eq(&f.document, &file.document)) {
                continue;
            }
            if NavGameProfile::of_havok(file.document.profile).game != before.profile.game {
                return Err(AppError::invalid("Nav mesh belongs to a different game"));
            }
            files.push(NewContent { name: name.clone(), document: Some(file.document.clone()) });
        }
        for name in before.files.keys().filter(|k| !next.files.contains_key(*k)) {
            if names.contains(&name.to_ascii_lowercase()) {
                return Err(AppError::invalid("Cannot change only a nav mesh name's letter case"));
            }
            files.push(NewContent { name: name.clone(), document: None });
        }
        let mut connections = HashSet::new();
        if next.nvcs.iter().any(|f| !connections.insert(&f.name))
            || before.nvcs.iter().any(|f| !connections.contains(&f.name))
        {
            return Err(AppError::invalid("A tile connection is missing or repeated"));
        }
        let view = project.parts.get::<MapSession>()?.map(self.map)?.view();
        let step = replace_files(project, self.map, FileKind::Navmesh, files, description.clone())?;
        let (_, changes) = project.group(history(view), description.clone(), |p| {
            if let Some(step) = step {
                step.run(p)?;
            }
            for file in next.nvcs {
                if !before.nvcs.contains(&file) {
                    nvc::replace(p, self.map, file, description.clone())?;
                }
            }
            if next.nva != before.nva {
                nva::replace(p, self.map, self.root, next.nva, description)?;
            }
            Ok(())
        })?;
        Ok(changes)
    }
}

pub fn has_nva(map: &OpenMap) -> bool {
    map.files().iter().any(|file| file.kind == FileKind::NVA && file.node.is_some())
}

/// Vanilla navigation for issue comparison. Use the same archive layout and game profile
/// as the live bank while leaving project overrides and editor edits out.
pub fn vanilla(cx: &TaskContext, id: &str) -> Result<Option<NavigationMap>> {
    let model = cx.read(|p| Ok(p.parts.get::<ProjectModel>()?.clone()))?;
    let profile = profile(&model)?;
    let options = read_options(model.descriptor.project_type, &cx.shared().get::<Settings>());
    let links = nvc::listed(&model, id).into_keys().collect::<Vec<_>>();
    let read = |path: &str| {
        let get = || -> Result<Option<Vec<u8>>> {
            cx.check()?;
            Ok(model.files.vanilla().try_read(&VfsPath::new(path)?)?.map(|v| v.to_vec()))
        };
        get().map_err(|e| sb_io::Error::invalid_data(e.to_string()))
    };
    let map = nav_model::read(id, profile, &options, &links, &read);
    cx.check()?;
    Ok(map?)
}
