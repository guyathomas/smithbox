//! What the tools for nav meshes work with, put together from the files of a map, and the step that puts an edit back.

use std::sync::Arc;

use indexmap::IndexMap;
use sb_contract::{
    Action, AppError, ChangedIds, Changes, Description, DocId, Project, ProjectType, Result, Reveal, TaskContext,
};
use sb_edit::{Compound, Edit};
use sb_fields::Value;
use sb_havok::{HavokDocument, HavokProfile};
use sb_io::Vector3;
use sb_maps::read::{entries, read_options, read_vanilla_map, MapFile, MapInfo};
use sb_msb::MsbEntry;
use sb_nav::{Nva, Nvc};
use sb_navmesh::nav_model::{self, nvc_names_for, nvc_path, NavGameProfile, NavigationMap, NavmeshFile, NvcFile};
use sb_navmesh::nav_ngp::{self, NgpGameProfile, NgpMap, NgpPart};
use sb_navmesh::nav_nvm::{self, packed_map_id, NvmFile, NvmGameProfile, NvmMap, NvmPart};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::Settings;

use super::files::{Companion, CompanionFiles};
use super::steps::replace_companions;
use super::whole_bank::open;
use crate::entities::Places;
use crate::havok_banks::{navmesh_paths, read_files, replace_files, HavokFiles, NewContent};
use crate::session::{history, EntityData, EntityKind, FileKind, MapSession, OpenMap, Placed};

// ---- The open maps ----

/// The nav meshes of an open map with everything that connects them (`NavigationBank.GetMap`), in games with Havok nav
/// meshes. `None` when the map has no NVA.
///
/// Decoding the nav meshes takes long. Those that didn't change since `known` was made are taken from it.
pub fn navigation_map(cx: &TaskContext, map: DocId, known: Option<&NavigationMap>) -> Result<Option<NavigationMap>> {
    let Some(profile) = cx.read(|project| Ok(nav_profile(game(project)?)))? else { return Ok(None) };
    let documents = read_files(cx, map, FileKind::Navmesh, None)?;
    let state = cx.read(|project| {
        let open = project.parts.get::<MapSession>()?.map(map)?;
        let Some(nva) = nva_of(open).map(|(_, nva)| nva.clone()) else { return Ok(None) };
        let store = project.parts.get::<HavokFiles>()?;
        let id = |name: &str| store.find(map, FileKind::Navmesh, name).and_then(|file| file.binder_id());
        let ids: Vec<_> = documents.iter().map(|(name, _)| id(name)).collect();
        Ok(Some((open.name().to_owned(), nva, ids, project.parts.get::<CompanionFiles>()?.nvcs(map))))
    })?;
    let Some((name, nva, ids, nvcs)) = state else { return Ok(None) };
    let mut files = IndexMap::new();
    for ((name, document), binder_id) in documents.into_iter().zip(ids) {
        cx.check()?;
        let known =
            known.and_then(|known| known.files.get(&name)).filter(|file| Arc::ptr_eq(&file.document, &document));
        let file = known.cloned().map_or_else(|| NavmeshFile::new(&name, document), Ok)?;
        // A save gives an added file its ID
        files.insert(name, NavmeshFile { binder_id, ..file });
    }
    let nvcs = nvcs.into_iter().map(|(name, nvc)| NvcFile { name, nvc: Nvc::clone(&nvc) }).collect();
    Ok(Some(NavigationMap::new(name, nva, files, nvcs, profile)))
}

/// The nav meshes of an open map in Demon's Souls and Dark Souls (`NvmBank.GetMap`), with the parts as they are now.
/// `None` when the map has none.
pub fn nvm_map(project: &Project, map: DocId) -> Result<Option<NvmMap>> {
    let open = project.parts.get::<MapSession>()?.map(map)?;
    let profile = NvmGameProfile::of_game(&format!("{:?}", game(project)?));
    let Some((profile, files)) = profile.zip(project.parts.get::<CompanionFiles>()?.nvm(map)) else { return Ok(None) };
    let parts: Vec<_> = navmesh_parts(open).filter_map(|(id, part)| Some((id, nvm_part(part)?))).collect();
    let mut made = NvmMap {
        map_id: open.name().to_owned(),
        profile,
        map_uid: packed_map_id(open.name()).unwrap_or(0),
        rooms: Vec::new(),
        files: files.files.iter().map(|(name, nvm)| NvmFile { name: name.clone(), nvm: nvm.clone() }).collect(),
        mcp: files.mcp.as_deref().cloned(),
        mcg: files.mcg.as_deref().cloned(),
    };
    let places = Places::of(project, open);
    for (id, part) in parts {
        // As the part is drawn, which is also below the root of its map
        let mut room = made.room(&part);
        room.world = places.world_matrix(id)?;
        made.rooms.push(room);
    }
    Ok(Some(made))
}

/// The nav meshes of an open map in Dark Souls II (`NgpBank.GetMap`). `None` when the map has none.
pub fn ngp_map(project: &Project, map: DocId) -> Result<Option<NgpMap>> {
    let open = project.parts.get::<MapSession>()?.map(map)?;
    let profile = NgpGameProfile::of_game(&format!("{:?}", game(project)?));
    let Some((profile, ngp)) = profile.zip(project.parts.get::<CompanionFiles>()?.ngp(map)) else { return Ok(None) };
    Ok(Some(NgpMap {
        map_id: open.name().to_owned(),
        profile,
        ngp: ngp.as_ref().clone(),
        parts: navmesh_parts(open).map(|(_, part)| ngp_part(part)).collect(),
        // The game adds the offset of the map to every position
        world: Places::of(project, open).world_matrix(open.offset())?,
    }))
}

fn game(project: &Project) -> Result<ProjectType> {
    Ok(project.parts.get::<ProjectModel>()?.descriptor.project_type)
}

/// How a game has its Havok nav meshes. `None` for one with others.
fn nav_profile(game: ProjectType) -> Option<&'static NavGameProfile> {
    let name = format!("{game:?}");
    let has_others = NvmGameProfile::of_game(&name).is_some() || NgpGameProfile::of_game(&name).is_some();
    HavokProfile::from_game(&name).filter(|_| !has_others).map(NavGameProfile::of_havok)
}

/// The object that holds the NVA of a map.
fn nva_of(map: &OpenMap) -> Option<(u32, &Nva)> {
    let node = map.files().iter().find(|file| file.kind == FileKind::NVA)?.node?;
    Some((node, map.entity(node).ok()?.data().downcast_ref::<Nva>()?))
}

fn navmesh_parts(map: &OpenMap) -> impl Iterator<Item = (u32, &dyn MsbEntry)> {
    let parts = map.of_kind(EntityKind::Part).filter_map(|(id, part)| Some((id, part.entry()? as &dyn MsbEntry)));
    parts.filter(|(_, part)| is_navmesh(*part))
}

fn is_navmesh(part: &dyn MsbEntry) -> bool {
    part.kind().name == "Navmesh"
}

pub(super) fn vector(part: &dyn MsbEntry, field: &str) -> Option<Vector3> {
    match sb_fields::get(part, field) {
        Ok(Value::Vector3(value)) => Some(value),
        _ => None,
    }
}

pub(super) fn model(part: &dyn MsbEntry) -> String {
    match sb_fields::get(part, "ModelName") {
        Ok(Value::String(name)) => name.to_string(),
        _ => String::new(),
    }
}

fn nvm_part(part: &dyn MsbEntry) -> Option<NvmPart> {
    Some(NvmPart {
        name: part.name().to_owned(),
        model: model(part),
        position: vector(part, "Position")?,
        rotation: vector(part, "Rotation")?,
        scale: vector(part, "Scale")?,
    })
}

fn ngp_part(part: &dyn MsbEntry) -> NgpPart {
    NgpPart { name: part.name().to_owned(), model: model(part) }
}

// ---- The maps of the game ----

/// The nav meshes of a map as the game has them, to compare with (`GetVanillaMap`). `None` when it has none.
pub fn vanilla_navigation_map(model: &ProjectModel, settings: &Settings, map: &str) -> Result<Option<NavigationMap>> {
    let game = model.descriptor.project_type;
    if nav_profile(game).is_none() {
        return Ok(None);
    }
    let Some(profile) = HavokProfile::from_game(&format!("{game:?}")) else { return Ok(None) };
    let listed = model.files.vanilla().list(&VfsPath::new("/map/nvc")?)?;
    let mut names: Vec<_> = nvc_names_for(map, listed.iter().map(|file| super::stem(&file.name)));
    names.sort_unstable();
    names.dedup();
    let names: Vec<_> = names.into_iter().map(str::to_owned).collect();
    let read = |path: &str| read_vanilla(model, path);
    Ok(nav_model::read(map, profile, &read_options(game, settings), &names, &read)?)
}

pub fn vanilla_nvm_map(model: &ProjectModel, settings: &Settings, map: &MapInfo) -> Result<Option<NvmMap>> {
    let game = model.descriptor.project_type;
    let Some(profile) = NvmGameProfile::of_game(&format!("{game:?}")) else { return Ok(None) };
    let options = read_options(game, settings);
    let file = read_vanilla_map(model, map, &options)?;
    let parts: Vec<_> = parts_of(&file).filter_map(nvm_part).collect();
    Ok(nav_nvm::read(&map.name, profile, &options, &parts, &|path| read_vanilla(model, path))?)
}

pub fn vanilla_ngp_map(model: &ProjectModel, settings: &Settings, map: &MapInfo) -> Result<Option<NgpMap>> {
    let game = model.descriptor.project_type;
    let Some(profile) = NgpGameProfile::of_game(&format!("{game:?}")) else { return Ok(None) };
    let options = read_options(game, settings);
    let file = read_vanilla_map(model, map, &options)?;
    let parts = parts_of(&file).map(ngp_part).collect();
    let offset = crate::session::map_offset(&file).position;
    Ok(nav_ngp::read(&map.name, profile, &options, parts, offset, &|path| read_vanilla(model, path))?)
}

fn parts_of(file: &MapFile) -> impl Iterator<Item = &dyn MsbEntry> {
    entries(file.parts()).filter(|part| is_navmesh(*part))
}

/// A file that is there and can't be read is taken as damaged.
fn read_vanilla(model: &ProjectModel, path: &str) -> sb_io::Result<Option<Vec<u8>>> {
    let read = VfsPath::new(path).and_then(|path| model.files.vanilla().try_read(&path));
    let data = read.map_err(|error| sb_io::Error::InvalidData(error.to_string()))?;
    Ok(data.map(|data| data.to_vec()))
}

// ---- Edits ----

/// Puts an edited map in the place of what the files of an open map hold, as one step to undo: its nav meshes, its NVA and
/// the NVC files that it shares with its neighbours (`NavigationEditAction`, `NavigationLinkEditAction`,
/// `NavigationVertexEditAction`, `NavigationGateEditAction`, `NavigationModelEditAction`, `NavigationStitchAction`). `None`
/// when that changes nothing.
///
/// `edited` is a [`navigation_map`] with changes, whose files were all read. Everything else that changed since it was made
/// is lost, so make it, change it and put it back without letting go of the project, or ask for it again.
pub fn replace_navigation(
    project: &mut Project,
    map: DocId,
    edited: &NavigationMap,
    description: Description,
) -> Result<Option<Changes>> {
    let view = project.parts.get::<MapSession>()?.map(map)?.view();
    let mut actions: Vec<Box<dyn Action>> = Vec::new();

    let files = changed_files(project.parts.get::<HavokFiles>()?, map, edited);
    if let Some(step) = replace_files(project, map, FileKind::Navmesh, files, description.clone())? {
        actions.push(Box::new(step));
    }
    let open_map = project.parts.get::<MapSession>()?.map(map)?;
    let (node, nva) = nva_of(open_map).ok_or_else(|| AppError::not_found("The map has no NVA"))?;
    if *nva != edited.nva {
        let nva = EntityData::object(edited.nva.clone());
        actions.push(Box::new(NvaStep { map, node, nva, removed: Vec::new(), description: description.clone() }));
    }
    let nvcs = changed_nvcs(project, map, edited)?;
    if let Some(step) = replace_companions(project, map, nvcs, description.clone())? {
        actions.push(Box::new(step));
    }
    if actions.is_empty() {
        return Ok(None);
    }
    project.execute(history(view), Box::new(Compound::new(description, actions))).map(Some)
}

fn changed_files(store: &HavokFiles, map: DocId, edited: &NavigationMap) -> Vec<NewContent> {
    let is_same = |old: Option<&Arc<HavokDocument>>, new| old.is_some_and(|old| Arc::ptr_eq(old, new));
    let written = edited.files.iter().filter(|(name, file)| {
        let old = store.document(map, FileKind::Navmesh, name);
        !is_same(old, &file.document)
    });
    let written = written.map(|(name, file)| NewContent { name: name.clone(), document: Some(file.document.clone()) });
    // One that can't be read isn't in the edited map, and stays
    let read = store.of(map, FileKind::Navmesh).filter(|file| file.document().is_some());
    let gone = read.filter(|file| !edited.files.contains_key(file.name()));
    let gone = gone.map(|file| NewContent { name: file.name().to_owned(), document: None });
    written.chain(gone).collect()
}

/// A file that joining maps made gets a document first.
fn changed_nvcs(project: &mut Project, map: DocId, edited: &NavigationMap) -> Result<Vec<(DocId, Companion)>> {
    let old = project.parts.get::<CompanionFiles>()?.nvcs(map);
    let mut changes = Vec::new();
    for NvcFile { name, nvc } in &edited.nvcs {
        if old.iter().any(|(other, old)| other == name && **old == *nvc) {
            continue;
        }
        let doc = match project.parts.get::<CompanionFiles>()?.nvc_doc(map, name) {
            Some(doc) => doc,
            None => open(project, map, FileKind::NVC, VfsPath::new(&nvc_path(name))?, Companion::Nvc(None))?,
        };
        changes.push((doc, Companion::Nvc(Some(Arc::new(nvc.clone())))));
    }
    let store = project.parts.get::<CompanionFiles>()?;
    let gone = old.iter().filter(|(name, _)| !edited.nvcs.iter().any(|nvc| nvc.name == *name));
    changes.extend(gone.filter_map(|(name, _)| Some((store.nvc_doc(map, name)?, Companion::Nvc(None)))));
    Ok(changes)
}

/// Swaps the NVA of a map with another one. Its entries are objects of the map, so there are as many of those afterwards.
struct NvaStep {
    map: DocId,
    node: u32,
    nva: EntityData,
    /// The objects of entries that the current NVA doesn't have.
    removed: Vec<Placed>,
    description: Description,
}

impl NvaStep {
    fn swap(&mut self, project: &mut Project) -> Result<Changes> {
        let other = self.nva.downcast_ref::<Nva>().ok_or_else(|| AppError::internal("This isn't an NVA"))?;
        let wanted = navmesh_paths(other);
        let map = project.parts.get::<MapSession>()?.map(self.map)?;
        let children = map.entity(self.node)?.children().to_vec();
        let path = |id: &u32| match map.entity(*id).ok()?.data() {
            EntityData::Inside { path, .. } => Some(path.to_string()),
            _ => None,
        };
        let known: Vec<_> = children.iter().map(|id| (*id, path(id))).collect();
        let is_wanted = |path: &Option<String>| path.as_ref().is_some_and(|path| wanted.contains(path));
        let gone: Vec<_> = known.iter().filter(|(_, path)| !is_wanted(path)).map(|(id, _)| *id).collect();
        let kept: Vec<_> = known.into_iter().filter(|(_, path)| is_wanted(path)).collect();
        let added = match self.removed.is_empty() {
            true => self.new_objects(project, &wanted, &kept, &gone)?,
            false => std::mem::take(&mut self.removed),
        };

        let mut edit = project.parts.get_mut::<MapSession>()?.edit(self.map)?;
        self.removed = edit.remove(&gone)?;
        self.nva = edit.replace(self.node, self.nva.clone())?;
        let touched: Vec<_> = [self.node].into_iter().chain(added.iter().map(|object| object.id)).collect();
        edit.insert(added)?;
        let changes = edit.map().changes_of(&touched)?;
        Ok(Changes { ids: ChangedIds::All, reveal: None::<Reveal>, ..changes })
    }

    /// Objects for the entries that have none yet, each after the one of the entry before it.
    fn new_objects(
        &self,
        project: &Project,
        wanted: &[String],
        kept: &[(u32, Option<String>)],
        gone: &[u32],
    ) -> Result<Vec<Placed>> {
        let map = project.parts.get::<MapSession>()?.map(self.map)?;
        let staying: Vec<_> = map.objects().iter().filter(|id| !gone.contains(id)).copied().collect();
        // Without an entry before it, an object goes to the end
        let mut index = staying.len();
        let mut added = Vec::new();
        for (child_index, path) in wanted.iter().enumerate() {
            let own = kept.iter().find(|(_, own)| own.as_ref() == Some(path)).map(|(id, _)| *id);
            if let Some(place) = own.and_then(|id| staying.iter().position(|other| *other == id)) {
                index = place + added.len() + 1;
                continue;
            }
            let data = EntityData::Inside { of: self.node, path: path.parse()? };
            let (id, kind) = (project.new_id(), EntityKind::Navmesh);
            added.push(Placed { id, index, parent: self.node, child_index, kind, data });
            index += 1;
        }
        Ok(added)
    }
}

impl Action for NvaStep {
    fn apply(&mut self, project: &mut Project, _redo: bool) -> Result<Changes> {
        self.swap(project)
    }

    fn undo(&mut self, project: &mut Project) -> Result<Changes> {
        self.swap(project)
    }

    fn describe(&self) -> Description {
        self.description.clone()
    }
}
