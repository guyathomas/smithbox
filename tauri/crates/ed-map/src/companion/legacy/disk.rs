use super::{Bank, Data, KIND};
use crate::{
    companion::{
        store::{Created, Slot},
        Fingerprint, Writing,
    },
    session::{MapBank, MapSource, OpenMap, Publish},
};
use sb_containers::{read_file_with, Bnd3, ReadOptions};
use sb_contract::{AppError, DocId, Part, Project, ProjectType, Result, TaskContext};
use sb_edit::{PendingFile, SaveFiles};
use sb_fields::Value;
use sb_io::{Matrix4x4, SoulsFile, Vector3};
use sb_maps::read::{entries, find_map, read_options, MapFile};
use sb_nav::{Mcg, Mcp, Ngp};
use sb_navmesh::{
    nav_ngp::{self as ngp, NgpMap},
    nav_nvm::{self as nvm, NvmMap, Profile},
};
use sb_project::{
    project_model::ProjectModel,
    vfs::{FileSystem, VfsPath, WriteReview},
};
use sb_settings::Settings;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// The files from one load, shared by all undo states. Save each successful
/// write immediately, even if another file in the same map later fails.
#[derive(Default)]
struct Opened(HashMap<DocId, Arc<parking_lot::Mutex<Sources>>>);
impl Part for Opened {}

#[derive(Default)]
struct Sources {
    members: HashMap<String, Fingerprint>,
    loose: HashMap<VfsPath, Fingerprint>,
    // A failed save can leave the binder or one graph at a newer revision
    // than the slot. Include those files even after undo returns to the slot.
    partial_members: HashSet<String>,
    partial_graphs: HashSet<VfsPath>,
}

impl Sources {
    fn expected(&self, path: &VfsPath) -> Fingerprint {
        self.loose.get(path).copied().unwrap_or_default()
    }

    fn verify(&self, path: &VfsPath, bytes: Option<&[u8]>, writing: &Writing) -> Result<()> {
        self.expected(path).check(bytes, &writing.text, path.as_str())
    }
}

fn members(binder: &Bnd3) -> impl Iterator<Item = (&str, &[u8])> {
    binder.files.iter().filter_map(|member| {
        let name = member.name.as_deref()?.rsplit(['/', '\\']).next()?;
        let (stem, extension) = name.rsplit_once('.')?;
        extension.eq_ignore_ascii_case("nvm").then_some((stem, member.bytes.as_slice()))
    })
}

fn member<'a>(binder: &'a Bnd3, name: &str, writing: &Writing) -> Result<Option<&'a [u8]>> {
    let mut entries = members(binder).filter(|(stem, _)| stem.eq_ignore_ascii_case(name));
    let current = entries.next().map(|(_, bytes)| bytes);
    if entries.next().is_some() {
        return Err(Fingerprint::changed(&writing.text, name));
    }
    Ok(current)
}

impl MapBank for Bank {
    fn kind(&self) -> crate::session::FileKind {
        KIND
    }

    fn read(&self, _: &TaskContext, source: &MapSource) -> Result<Option<Publish>> {
        let game = source.model.descriptor.project_type;
        let options = read_options(game, &source.settings);
        let mut sources = Sources::default();
        let Some((path, data)) = read(source.model.files.fs(), game, &source.map.name, &options, Some(&mut sources))?
        else {
            return Ok(None);
        };
        Ok(Some(Box::new(move |project, map| {
            Slot::open(project, map, KIND, path, data)?;
            project.parts.get_or_default::<Opened>().0.insert(map, Arc::new(parking_lot::Mutex::new(sources)));
            Ok(())
        })))
    }

    fn unload(&self, project: &mut Project, map: DocId) {
        Slot::<Data>::unload(project, map, KIND);
        if let Ok(opened) = project.parts.get_mut::<Opened>() {
            opened.0.remove(&map);
        }
    }

    fn save(&self, project: &Project, map: &OpenMap, due: &[DocId]) -> Result<Vec<PendingFile>> {
        let mut jobs = Vec::new();
        for file in map.files().iter().filter(|file| due.contains(&file.doc)) {
            let Some(slot) = Slot::<Data>::get(project, file.doc) else { continue };
            let writing = Writing::new(project)?;
            let path = file.path.clone();
            let sources = project
                .parts
                .get::<Opened>()?
                .0
                .get(&map.id())
                .cloned()
                .ok_or_else(|| Fingerprint::changed(&writing.text, path.as_str()))?;
            let mut paths = vec![path.clone()];
            if let Data::Nvm(v) = slot.current.as_ref() {
                paths.push(VfsPath::new(&v.profile.mcp_path(&v.map_id))?);
                paths.push(VfsPath::new(&v.profile.mcg_path(&v.map_id))?);
                if v.profile.loose_files() {
                    for name in v.files.keys() {
                        paths.push(VfsPath::new(&v.profile.loose_path(&v.map_id, name))?);
                    }
                }
            }
            jobs.push(slot.pending(file.doc, paths, move |files, saved, next, created| {
                let mut sources = sources.lock();
                match (saved.as_ref(), next.as_ref()) {
                    (Data::Nvm(old), Data::Nvm(new)) => {
                        write_nvm(files, &writing, &path, old, new, created, &mut sources)
                    }
                    (Data::Ngp(old), Data::Ngp(new)) => {
                        let change =
                            document(files, &writing, created, &path, Some(&old.ngp), Some(&new.ngp), &sources)?;
                        if let Some(change) = change {
                            change.apply(files, &path, created, &mut sources)?;
                        }
                        Ok(())
                    }
                    _ => Err(AppError::internal("Inconsistent navigation file types")),
                }
            }));
        }
        Ok(jobs)
    }
}

fn read(
    fs: &dyn FileSystem,
    game: ProjectType,
    id: &str,
    options: &ReadOptions,
    sources: Option<&mut Sources>,
) -> Result<Option<(VfsPath, Data)>> {
    if let Some(profile) = Profile::of_game(game.folder()) {
        let binder = profile.binder_path(id);
        let mut path = VfsPath::new(&binder)?;
        if let Some(plain) = binder.strip_suffix(".dcx").filter(|_| !fs.exists(&path)) {
            path = VfsPath::new(plain)?;
        }
        let Some(bytes) = fs.try_read(&path)? else { return Ok(None) };
        let (binder, _) = read_file_with::<Bnd3>(&bytes, options)?;
        let files = nvm::read_binder(&binder, options)?;
        let mut names = HashSet::new();
        if files.iter().any(|(name, _)| !names.insert(name.to_ascii_lowercase())) {
            return Err(AppError::invalid(format!("Duplicate NVM names in {path}")));
        }
        let mcp_path = VfsPath::new(&profile.mcp_path(id))?;
        let mcg_path = VfsPath::new(&profile.mcg_path(id))?;
        let mcp = fs.try_read(&mcp_path)?;
        let mcg = fs.try_read(&mcg_path)?;
        if let Some(sources) = sources {
            for (name, data) in members(&binder) {
                sources.members.insert(name.to_ascii_lowercase(), Fingerprint::of(data));
                if profile.loose_files() {
                    let path = VfsPath::new(&profile.loose_path(id, name))?;
                    if let Some(bytes) = fs.try_read(&path)? {
                        sources.loose.insert(path, Fingerprint::of(&bytes));
                    }
                }
            }
            for (path, bytes) in [(mcp_path, &mcp), (mcg_path, &mcg)] {
                if let Some(data) = bytes {
                    sources.loose.insert(path, Fingerprint::of(data));
                }
            }
        }
        let mcp = mcp.map(|v| read_file_with::<Mcp>(&v, options)).transpose()?.map(|v| v.0);
        let mcg = mcg.map(|v| read_file_with::<Mcg>(&v, options)).transpose()?.map(|v| v.0);
        let map = NvmMap::build(id, profile, files, Vec::new(), mcp, mcg);
        return Ok(Some((path, Data::Nvm(Box::new(map)))));
    }
    if let Some(profile) = ngp::profile(game.folder()) {
        let path = VfsPath::new(&ngp::ngp_path(id))?;
        let Some(bytes) = fs.try_read(&path)? else { return Ok(None) };
        let (ngp, _) = read_file_with::<Ngp>(&bytes, options)?;
        if let Some(sources) = sources {
            sources.loose.insert(path.clone(), Fingerprint::of(&bytes));
        }
        let map = NgpMap { map_id: id.to_owned(), profile, ngp, parts: Vec::new(), world: Matrix4x4::IDENTITY };
        return Ok(Some((path, Data::Ngp(Box::new(map)))));
    }
    Ok(None)
}

/// Original geometry and MSB placements for an issue comparison. Reads the vanilla filesystem
/// rather than the map's project override, including the MSB when it is also edited.
pub fn vanilla(cx: &TaskContext, id: &str) -> Result<Option<Data>> {
    let project = cx.read(|p| Ok(p.parts.get::<ProjectModel>()?.clone()))?;
    let game = project.descriptor.project_type;
    let options = read_options(game, &cx.shared().get::<Settings>());
    let fs = project.files.vanilla();
    let Some((_, mut data)) = read(fs, game, id, &options, None)? else { return Ok(None) };
    let path = match &data {
        Data::Nvm(v) => v.profile.msb_path(id),
        Data::Ngp(_) => ngp::msb_path(id),
    };
    let mut paths = vec![VfsPath::new(&path)?];
    if let Some(plain) = path.strip_suffix(".dcx") {
        paths.push(VfsPath::new(plain)?);
    }
    if let Some(info) = find_map(&project, id) {
        paths.push(info.path);
    }
    let Some(path) = paths.into_iter().find(|p| fs.exists(p)) else { return Ok(Some(data)) };
    let msb = MapFile::read(game, &fs.read(&path)?, &options)?;
    if let Data::Ngp(v) = &mut data {
        for e in entries(msb.events()).filter(|e| e.kind().name == "MapOffset") {
            if let Ok(Value::Vector3(t)) = sb_fields::get(e, "Translation") {
                v.world = Matrix4x4::from_translation(t);
            }
        }
    }
    for p in entries(msb.parts()).filter(|p| p.kind().name == "Navmesh") {
        let name = p.name().to_owned();
        let model = match sb_fields::get(p, "ModelName") {
            Ok(Value::String(s)) => s,
            _ => String::new(),
        };
        match &mut data {
            Data::Nvm(map) => {
                let get = |field: &str, default| match sb_fields::get(p, field) {
                    Ok(Value::Vector3(v)) => v,
                    _ => default,
                };
                let world = nvm::part_world(
                    get("Position", Vector3::ZERO),
                    get("Rotation", Vector3::ZERO),
                    get("Scale", Vector3::ONE),
                );
                let file = nvm::file_for(&model, map.files.keys().map(String::as_str)).map(str::to_owned);
                map.rooms.push(nvm::Room { part: nvm::Part { name, model, object: None, world }, file });
            }
            Data::Ngp(map) => map.parts.push(ngp::Part { name, model, object: None }),
        }
    }
    Ok(Some(data))
}

fn write_nvm(
    files: &SaveFiles,
    writing: &Writing,
    path: &VfsPath,
    old: &NvmMap,
    new: &NvmMap,
    created: &mut Created,
    sources: &mut Sources,
) -> Result<()> {
    // Check both graph files before changing the binder or either member of the pair.
    let mcp = VfsPath::new(&new.profile.mcp_path(&new.map_id))?;
    let mcg = VfsPath::new(&new.profile.mcg_path(&new.map_id))?;
    let change_mcp = document(files, writing, created, &mcp, old.mcp.as_ref(), new.mcp.as_ref(), sources)?;
    let change_mcg = document(files, writing, created, &mcg, old.mcg.as_ref(), new.mcg.as_ref(), sources)?;
    let mut edited = Vec::new();
    let mut added = Vec::new();
    for (name, file) in &new.files {
        if sources.partial_members.contains(name) {
            if sources.members.get(&name.to_ascii_lowercase()).is_some_and(|f| !f.is_missing()) {
                edited.push(name.clone());
            } else {
                added.push(name.clone());
            }
        } else {
            match old.files.get(name) {
                None => added.push(name.clone()),
                Some(first) if first != file => edited.push(name.clone()),
                _ => {}
            }
        }
    }
    let removed: Vec<_> = old
        .files
        .keys()
        .chain(sources.partial_members.iter().filter(|n| !old.files.contains_key(*n)))
        .filter(|n| !new.files.contains_key(*n))
        .cloned()
        .collect();
    let fs = files.files().fs();
    if !edited.is_empty() || !added.is_empty() || !removed.is_empty() {
        let review = files.files().review_write(std::slice::from_ref(path))?;
        let bytes = fs.read(path)?;
        let (mut binder, compression) = read_file_with::<Bnd3>(&bytes, &writing.options)?;
        let touched = edited.iter().chain(&added).chain(&removed);
        for name in touched.clone() {
            let expected = sources.members.get(&name.to_ascii_lowercase()).copied().unwrap_or_default();
            expected.check(member(&binder, name, writing)?, &writing.text, name)?;
        }
        // Check loose copies before publishing the binder, including absent
        // destinations. Preserve a new file that appeared since map open.
        let mut loose = Vec::new();
        if new.profile.loose_files() {
            for name in edited.iter().chain(&added) {
                let path = VfsPath::new(&new.profile.loose_path(&new.map_id, name))?;
                let review = files.files().review_write(std::slice::from_ref(&path))?;
                let current = fs.try_read(&path)?;
                sources.verify(&path, current.as_deref(), writing)?;
                if !old.files.contains_key(name) || added.contains(name) || current.is_some() {
                    let data = new.files[name].to_bytes()?;
                    if current.as_deref() != Some(data.as_slice()) {
                        loose.push((path, review, data, current.is_none()));
                    }
                }
            }
        }
        nvm::update_binder(&mut binder, new, &edited, &added, &removed)?;
        let packed = writing.pack(binder.to_bytes()?, compression)?;
        if bytes.as_ref() != packed {
            files.write_reviewed(review, &[(path, &packed)])?;
        }
        for name in touched {
            let fingerprint = member(&binder, name, writing)?.map(Fingerprint::of).unwrap_or_default();
            sources.members.insert(name.to_ascii_lowercase(), fingerprint);
            sources.partial_members.insert(name.clone());
        }
        for (path, review, data, absent) in loose {
            if absent {
                files.write_new(&path, &data)?;
            } else {
                files.write_reviewed(review, &[(&path, &data)])?;
            }
            sources.loose.insert(path, Fingerprint::of(&data));
        }
    }
    for (path, change) in [(&mcp, change_mcp), (&mcg, change_mcg)] {
        if let Some(change) = change {
            change.apply(files, path, created, sources)?;
            sources.partial_graphs.insert(path.clone());
        }
    }
    sources.partial_members.clear();
    sources.partial_graphs.clear();
    Ok(())
}

enum Change {
    Create(Vec<u8>),
    Remove,
    Update(WriteReview, Vec<u8>),
}

impl Change {
    fn apply(self, files: &SaveFiles, path: &VfsPath, created: &mut Created, sources: &mut Sources) -> Result<()> {
        match self {
            Self::Create(bytes) => created.write(files, path, bytes),
            Self::Remove => created.remove(files, path),
            Self::Update(review, bytes) => {
                files.write_reviewed(review, &[(path, &bytes)])?;
                sources.loose.insert(path.clone(), Fingerprint::of(&bytes));
                Ok(())
            }
        }
    }
}

fn document<T: SoulsFile + PartialEq>(
    files: &SaveFiles,
    writing: &Writing,
    created: &Created,
    path: &VfsPath,
    old: Option<&T>,
    new: Option<&T>,
    sources: &Sources,
) -> Result<Option<Change>> {
    let exists = created.contains(path) || !sources.expected(path).is_missing();
    created.check(files, path, !exists && new.is_some())?;
    if old == new && !sources.partial_graphs.contains(path) {
        return Ok(None);
    }
    let Some(value) = new else {
        // A previous attempt may already have removed the first graph file
        // before a conflict on the second one. Never remove a replacement.
        if !exists && files.files().fs().try_read(path)?.is_none() {
            return Ok(None);
        }
        created.can_remove(files, path)?;
        return Ok(Some(Change::Remove));
    };
    if !exists || created.contains(path) {
        return Ok(Some(Change::Create(value.to_bytes()?)));
    }
    let review = files.files().review_write(std::slice::from_ref(path))?;
    let before = files.files().fs().try_read(path)?;
    sources.verify(path, before.as_deref(), writing)?;
    let mut bytes = value.to_bytes()?;
    if let Some(source) = &before {
        let (plain, compression) = sb_containers::unwrap_dcx(source, &writing.options)?;
        if plain.as_ref() == bytes {
            return Ok(None);
        }
        bytes = writing.pack(bytes, compression)?;
    }
    Ok(Some(Change::Update(review, bytes)))
}
