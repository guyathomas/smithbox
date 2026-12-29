use super::{Bank, Data, KIND};
use crate::{
    companion::{
        store::{Created, Slot},
        Writing,
    },
    session::{MapBank, MapSource, OpenMap, Publish},
};
use sb_containers::{read_file_with, Bnd3, ReadOptions};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, TaskContext};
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
    vfs::{FileSystem, VfsPath},
};
use sb_settings::Settings;
use std::collections::HashSet;

impl MapBank for Bank {
    fn kind(&self) -> crate::session::FileKind {
        KIND
    }

    fn read(&self, _: &TaskContext, source: &MapSource) -> Result<Option<Publish>> {
        let game = source.model.descriptor.project_type;
        let options = read_options(game, &source.settings);
        let Some((path, data)) = read(source.model.files.fs(), game, &source.map.name, &options)? else {
            return Ok(None);
        };
        Ok(Some(Box::new(move |project, map| Slot::open(project, map, KIND, path, data).map(drop))))
    }

    fn unload(&self, project: &mut Project, map: DocId) {
        Slot::<Data>::unload(project, map, KIND);
    }

    fn save(&self, project: &Project, map: &OpenMap, due: &[DocId]) -> Result<Vec<PendingFile>> {
        let mut jobs = Vec::new();
        for file in map.files().iter().filter(|file| due.contains(&file.doc)) {
            let Some(slot) = Slot::<Data>::get(project, file.doc) else { continue };
            let writing = Writing::new(project)?;
            let path = file.path.clone();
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
                match (saved.as_ref(), next.as_ref()) {
                    (Data::Nvm(old), Data::Nvm(new)) => write_nvm(files, &writing, &path, old, new, created),
                    (Data::Ngp(old), Data::Ngp(new)) => {
                        if new.ngp != old.ngp {
                            write_document(files, &writing, &path, &new.ngp)?;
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

fn read(fs: &dyn FileSystem, game: ProjectType, id: &str, options: &ReadOptions) -> Result<Option<(VfsPath, Data)>> {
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
        let mcp = fs
            .try_read(&VfsPath::new(&profile.mcp_path(id))?)?
            .map(|v| read_file_with::<Mcp>(&v, options))
            .transpose()?
            .map(|v| v.0);
        let mcg = fs
            .try_read(&VfsPath::new(&profile.mcg_path(id))?)?
            .map(|v| read_file_with::<Mcg>(&v, options))
            .transpose()?
            .map(|v| v.0);
        let map = NvmMap::build(id, profile, files, Vec::new(), mcp, mcg);
        return Ok(Some((path, Data::Nvm(Box::new(map)))));
    }
    if let Some(profile) = ngp::profile(game.folder()) {
        let path = VfsPath::new(&ngp::ngp_path(id))?;
        let Some(bytes) = fs.try_read(&path)? else { return Ok(None) };
        let (ngp, _) = read_file_with::<Ngp>(&bytes, options)?;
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
    let Some((_, mut data)) = read(fs, game, id, &options)? else { return Ok(None) };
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
) -> Result<()> {
    // Check both graph files before changing the binder or either member of the pair.
    let mcp = VfsPath::new(&new.profile.mcp_path(&new.map_id))?;
    let mcg = VfsPath::new(&new.profile.mcg_path(&new.map_id))?;
    for (path, was, now) in [(&mcp, old.mcp.is_some(), new.mcp.is_some()), (&mcg, old.mcg.is_some(), new.mcg.is_some())]
    {
        if was && !now {
            created.can_remove(files, path)?;
        } else {
            created.check(files, path, !was && now)?;
        }
    }
    let mut edited = Vec::new();
    let mut added = Vec::new();
    for (name, file) in &new.files {
        match old.files.get(name) {
            None => added.push(name.clone()),
            Some(first) if first != file => edited.push(name.clone()),
            _ => {}
        }
    }
    let removed: Vec<_> = old.files.keys().filter(|n| !new.files.contains_key(*n)).cloned().collect();
    let fs = files.files().fs();
    if !edited.is_empty() || !added.is_empty() || !removed.is_empty() {
        let bytes = fs.read(path)?;
        let (mut binder, compression) = read_file_with::<Bnd3>(&bytes, &writing.options)?;
        nvm::update_binder(&mut binder, new, &edited, &added, &removed)?;
        let packed = writing.pack(binder.to_bytes()?, compression)?;
        if bytes.as_ref() != packed {
            files.write(path, &packed)?;
        }
        if new.profile.loose_files() {
            for name in edited.iter().chain(&added) {
                let path = VfsPath::new(&new.profile.loose_path(&new.map_id, name))?;
                if added.contains(name) || fs.exists(&path) {
                    let data = new.files[name].to_bytes()?;
                    if fs.try_read(&path)?.as_deref() != Some(&data) {
                        files.write(&path, &data)?;
                    }
                }
            }
        }
    }
    if new.mcp != old.mcp {
        graph(files, writing, created, &mcp, old.mcp.is_none(), new.mcp.as_ref())?;
    }
    if new.mcg != old.mcg {
        graph(files, writing, created, &mcg, old.mcg.is_none(), new.mcg.as_ref())?;
    }
    Ok(())
}

fn graph<T: SoulsFile>(
    files: &SaveFiles,
    writing: &Writing,
    created: &mut Created,
    path: &VfsPath,
    new: bool,
    document: Option<&T>,
) -> Result<()> {
    match document {
        None => created.remove(files, path),
        Some(file) if new || created.contains(path) => created.write(files, path, file.to_bytes()?),
        Some(file) => write_document(files, writing, path, file),
    }
}

fn write_document<T: SoulsFile>(files: &SaveFiles, writing: &Writing, path: &VfsPath, value: &T) -> Result<()> {
    let before = files.files().fs().try_read(path)?;
    let mut bytes = value.to_bytes()?;
    if let Some(source) = &before {
        let (plain, compression) = sb_containers::unwrap_dcx(source, &writing.options)?;
        if plain.as_ref() == bytes {
            return Ok(());
        }
        bytes = writing.pack(bytes, compression)?;
    }
    files.write(path, &bytes)
}
