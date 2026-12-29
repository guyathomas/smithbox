//! A submitted plan is a confirmation of a fresh survey, never a set of
//! paths to read or write. This matters when other editors are also open.
use super::{
    bank, fork,
    names::{self, Layout},
    object, params, sources, swap,
};
use indexmap::IndexMap;
use sb_assets::Tpf;
use sb_containers::{read_file_with, unwrap_dcx, ReadOptions};
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_project::project_model::{containers_game, read_options, FileKind, ProjectModel};
use sb_project::vfs::VfsPath;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use ts_rs::TS;

#[derive(Clone, Debug, Serialize, Deserialize, TS, PartialEq, Eq)]
pub(super) struct Request {
    pub source: String,
    pub group: Option<u16>,
    pub target: Option<String>,
    pub view: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS, PartialEq, Eq)]
pub(super) struct Texture {
    pub name: String,
    pub target: Option<String>,
    pub own: bool,
    pub in_model: bool,
    pub sources: Vec<String>,
    pub names: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS, PartialEq, Eq)]
pub(super) struct Plan {
    pub request: Request,
    pub layout: Layout,
    pub target: String,
    pub files: Vec<(String, String)>,
    pub materials: Vec<bank::Material>,
    pub textures: Vec<Texture>,
    pub rows: Option<Vec<params::Rows>>,
    pub parts: Vec<swap::Parts>,
    pub warnings: Vec<String>,
}

pub(super) struct Data {
    pub model: ProjectModel,
    pub layout: Layout,
    pub options: ReadOptions,
}

impl Data {
    pub fn new(cx: &TaskContext) -> Result<Self> {
        let model = cx.read(|p| Ok(p.parts.get::<ProjectModel>()?.clone()))?;
        let game = model.descriptor.project_type;
        let layout = Layout::of(game).ok_or_else(|| AppError::refused("This game does not support model variants"))?;
        let options = read_options(containers_game(game)?, &cx.shared().get::<Settings>());
        Ok(Self { model, layout, options })
    }
    pub fn exists(&self, path: &str) -> bool {
        VfsPath::new(path).is_ok_and(|path| self.model.files.fs().exists(&path))
    }
    pub fn read(&self, path: &str) -> Result<std::sync::Arc<[u8]>> {
        self.model.files.fs().read(&VfsPath::new(path)?)
    }
    pub fn free(&self, name: &str) -> bool {
        self.layout.suffixes().iter().all(|suffix| !self.exists(&self.layout.path(name, suffix)))
    }
    fn texture_name(&self, source: &str, group: Option<u16>, used: &mut HashSet<String>) -> Option<String> {
        // Containers have the same number format and allocation order as models.
        let found = Layout::Aeg.candidates(source, group).map(|n| format!("aet{}", &n[3..])).find(|new| {
            new != source
                && !used.contains(new)
                && [false, true].into_iter().all(|low| !self.exists(&self.layout.tpf(new, low)))
        })?;
        used.insert(found.clone());
        Some(found)
    }
}

pub(super) fn taken(p: &Project, layout: Layout) -> Result<HashSet<i32>> {
    let model = p.parts.get::<ProjectModel>()?;
    let mut set = params::taken(p, layout);
    for kind in [FileKind::Assets, FileKind::HavokAssets] {
        for file in model.locator.list(kind) {
            let name = if layout == Layout::Object {
                &file.name[..]
            } else if let Some(s) = file.name.get(..10) {
                s
            } else {
                continue;
            };
            if let Ok(name) = layout.normalize(name) {
                set.insert(names::row(&name));
            }
        }
    }
    Ok(set)
}

fn add_name(paths: &mut IndexMap<String, (String, String)>, path: &str) -> Option<String> {
    let name = names::stem(path);
    let key = name.to_ascii_lowercase();
    if key.is_empty() || key.starts_with("systex") {
        return None;
    }
    Some(paths.entry(key).or_insert_with(|| (name.to_owned(), path.to_owned())).0.clone())
}

pub(super) fn survey(cx: &TaskContext, data: &Data, mut request: Request) -> Result<Plan> {
    let layout = data.layout;
    let object = layout == Layout::Object;
    request.source = layout.normalize(&request.source)?;
    let source = &request.source;
    if !data.exists(&layout.model(source)) {
        return Err(AppError::not_found(format!("Missing source {source}")));
    }
    let mut occupied = cx.read(|p| taken(p, layout))?;
    occupied.insert(names::row(source));
    let target = if let Some(t) = &request.target {
        let name = layout.target(source, t)?;
        if occupied.contains(&names::row(&name)) || !data.free(&name) {
            return Err(AppError::conflict(format!("{name} is in use")));
        }
        name
    } else {
        layout
            .candidates(source, request.group)
            .find(|name| !occupied.contains(&names::row(name)) && data.free(name))
            .ok_or_else(|| AppError::conflict("No free names in this group"))?
    };
    request.target = Some(target.clone());
    let files: Vec<_> = layout
        .suffixes()
        .iter()
        .filter_map(|s| {
            let path = layout.path(source, s);
            data.exists(&path).then(|| (path, layout.path(&target, s)))
        })
        .collect();
    let bytes = data.read(&layout.model(source))?;
    let (raw, _) = unwrap_dcx(&bytes, &data.options)?;
    let binder = fork::Binder::read(&raw, &data.options)?;
    let own = if object {
        object::own(&binder, &data.options)?
            .map(|(tpf, _)| tpf.textures.into_iter().map(|t| t.name.to_ascii_lowercase()).collect::<HashSet<_>>())
            .unwrap_or_default()
    } else {
        HashSet::new()
    };
    let mut paths = IndexMap::new();
    let mut groups = IndexMap::<String, (String, Vec<String>)>::new();
    let mut in_model = HashSet::new();
    for model in fork::models(&binder, &data.options)? {
        for material in model.materials {
            let name = names::stem(&material.mtd);
            if name.is_empty() {
                continue;
            }
            let (_, seen) = groups.entry(name.to_ascii_lowercase()).or_insert_with(|| (name.to_owned(), Vec::new()));
            if object {
                for tex in material.textures {
                    if let Some(name) = add_name(&mut paths, &tex.path) {
                        in_model.insert(name.to_ascii_lowercase());
                        if !seen.contains(&name) {
                            seen.push(name);
                        }
                    }
                }
            }
        }
    }
    cx.check()?;
    let (materials, parts, rows) = cx.read(|p| {
        let mut read = bank::Read::new(p, layout, source, &target);
        let materials = groups
            .into_values()
            .map(|(name, containers)| read.material(name, containers, |path| add_name(&mut paths, path)))
            .collect::<Vec<_>>();
        Ok((
            materials,
            swap::selection(p, request.view, source)?,
            params::Copies::plan(p, layout, source, &target)?.list,
        ))
    })?;
    let mut warnings = Vec::new();
    let mut textures = Vec::new();
    if object {
        let mut used = own.clone();
        let mut holders = sources::Holders::default();
        for (key, (name, path)) in paths {
            cx.check()?;
            let own = own.contains(&key);
            let sources = if own { Vec::new() } else { holders.find(data, &key, &path, &mut warnings) };
            if !own && sources.is_empty() {
                continue;
            }
            let base = names::object_texture(&name, source, &target);
            let mut candidate = base.clone();
            let mut number = 2;
            while !used.insert(candidate.to_ascii_lowercase()) {
                candidate = format!("{base}_{number}");
                number += 1;
            }
            textures.push(Texture {
                name: name.clone(),
                target: Some(candidate),
                own,
                in_model: in_model.contains(&key),
                sources,
                names: vec![name],
            });
        }
    } else {
        let mut used =
            data.model.locator.list(FileKind::Textures).iter().filter_map(|f| names::container(&f.name)).collect();
        let mut seen = HashSet::new();
        for c in materials.iter().flat_map(|m| &m.containers) {
            if !seen.insert(c) {
                continue;
            }
            let path = layout.tpf(c, false);
            if !data.exists(&path) {
                continue;
            }
            cx.check()?;
            let result = data.read(&path).and_then(|bytes| Ok(read_file_with::<Tpf>(&bytes, &data.options)?.0));
            match result {
                Ok(tpf) => {
                    let mut sources = vec![path];
                    let low = layout.tpf(c, true);
                    if data.exists(&low) {
                        sources.push(low)
                    }
                    textures.push(Texture {
                        name: c.clone(),
                        target: data.texture_name(c, request.group, &mut used),
                        own: false,
                        in_model: false,
                        sources,
                        names: tpf.textures.into_iter().map(|t| t.name).collect(),
                    });
                }
                Err(e) => warnings.push(format!("{path}: {e}")),
            }
        }
    }
    Ok(Plan { request, layout, target, files, materials, textures, parts, rows, warnings })
}

pub(super) fn plan(cx: TaskContext, request: Request) -> Result<Plan> {
    survey(&cx, &Data::new(&cx)?, request)
}
