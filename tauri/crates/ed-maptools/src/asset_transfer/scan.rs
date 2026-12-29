//! Which textures the models of a map use that its map texture binders don't have (`MapTextureTransferScan.cs`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

use ed_material::containers::Containers;
use ed_material::scans::tpf_names::{packed_files, texture_names};
use rayon::prelude::*;
use sb_assets::flver::flver0::Flver0;
use sb_assets::flver::flver2::Flver2;
use sb_containers::{unwrap_dcx, Bnd3Reader, Bnd4Reader};
use sb_contract::{AppError, Project, Result, TaskContext};
use sb_io::SoulsFile;
use sb_project::project_model::{FileKind, ProjectModel};
use sb_project::vfs::{ProjectFiles, VfsPath};
use sb_settings::{Localization, Settings};
use serde::Serialize;
use ts_rs::TS;

use super::names::{sort_key, stem, MapTextures};

/// A model whose textures are looked for.
#[derive(Debug, Clone)]
pub struct Model {
    pub name: String,
    /// `None` when the game has no place for it.
    pub container: Option<VfsPath>,
    /// Its name in the container, for that of Dark Souls II, which has all map pieces of a map.
    pub inner: String,
    /// How many parts use it.
    pub parts: usize,
}

/// What a scan needs, so that it runs without the project.
pub struct ScanInput {
    files: ProjectFiles,
    containers: Containers,
    kind: MapTextures,
    words: std::sync::Arc<Localization>,
    /// What the binders of the map belong to.
    key: String,
    binders: Vec<VfsPath>,
    models: Vec<Model>,
}

impl ScanInput {
    pub fn new(project: &Project, map: &str, models: Vec<Model>) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?;
        let game = model.descriptor.project_type;
        let kind = MapTextures::of(game);
        Ok(Self {
            files: model.files.clone(),
            containers: Containers::new(game, &project.shared.get::<Settings>())?,
            kind,
            words: project.shared.get(),
            key: kind.key_of_map(map).ok_or_else(|| AppError::invalid("There is no such map"))?,
            binders: all_binders(model).map(|(_, path)| path.clone()).collect(),
            models,
        })
    }
}

/// The texture binders of maps, with what they belong to.
fn all_binders(model: &ProjectModel) -> impl Iterator<Item = (String, &VfsPath)> {
    let kind = MapTextures::of(model.descriptor.project_type);
    let files = model.locator.list(FileKind::PackedTextures).iter().filter(move |_| kind.has_binders());
    files.filter_map(move |file| Some((kind.key_of_binder(file.path.as_str())?, &file.path)))
}

/// The binders that a map's textures come from.
pub fn binders_of(model: &ProjectModel, map: &str) -> Vec<VfsPath> {
    let key = MapTextures::of(model.descriptor.project_type).key_of_map(map);
    all_binders(model).filter(|(of, _)| Some(of) == key.as_ref()).map(|(_, path)| path.clone()).collect()
}

/// A texture that another map has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MissingMapTexture")]
pub struct MissingTexture {
    pub name: String,
    /// The binders that have it. The first is that which the path in the material names, if it does.
    pub sources: Vec<String>,
    pub texture_paths: Vec<String>,
    /// The models, with the number of their parts behind.
    pub used_by: Vec<String>,
}

/// A texture that no map has, such as a light map or one of the system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "UnknownMapTexture")]
pub struct UnknownTexture {
    pub name: String,
    pub texture_path: String,
    pub used_by: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "MapTextureScan")]
pub struct TextureScan {
    /// What the binders belong to: an area, or a map.
    pub key: String,
    /// The binders of the map.
    pub targets: Vec<String>,
    /// How many models were read.
    pub models: usize,
    /// How many textures they use.
    pub used: usize,
    /// How many of those the map's binders have.
    pub present: usize,
    /// How many of those are in the files of the models.
    pub own: usize,
    pub missing: Vec<MissingTexture>,
    pub not_found: Vec<UnknownTexture>,
    pub problems: Vec<String>,
}

/// What the materials of a model say.
struct ModelTextures {
    paths: Vec<String>,
    /// Those in its own files, which win over those of the map.
    own: HashSet<String>,
}

pub fn scan(cx: &TaskContext, input: &ScanInput) -> Result<TextureScan> {
    let ScanInput { words, kind, key, binders, models, .. } = input;
    let count = binders.len() + models.len();
    let done = AtomicUsize::new(0);
    let next = |name: &str| {
        cx.message(name);
        cx.progress(done.fetch_add(1, Ordering::Relaxed), count)
    };
    let mut problems = Vec::new();

    // Only the headers are read, as the names of the files in the binders are those of the textures
    let names = binders.par_iter().map(|path| {
        next(path.as_str())?;
        let names = || -> Result<Option<Vec<String>>> {
            let Some(header) = input.files.fs().try_read(path)? else { return Ok(None) };
            let files = packed_files(&header, &input.containers);
            Ok(files.map(|files| {
                files
                    .iter()
                    .filter_map(|file| file.name.as_deref())
                    .filter(|name| ed_texture::bank::is_tpf_name(name))
                    .map(stem)
                    .collect()
            }))
        };
        Ok(names())
    });
    let names = names.collect::<Result<Vec<_>>>()?;
    let is_target = |path: &VfsPath| kind.key_of_binder(path.as_str()).as_ref() == Some(key);
    let mut index: HashMap<String, Vec<usize>> = HashMap::new();
    for (binder, names) in names.into_iter().enumerate() {
        let path = binders[binder].as_str();
        match names {
            Ok(Some(names)) => names.into_iter().for_each(|name| index.entry(name).or_default().push(binder)),
            Ok(None) => problems.push(words.format("MAP_TextureTransfer_Problem_Binder", &[&path])),
            Err(error) => {
                problems.push(words.format("MAP_TextureTransfer_Problem_Binder_Error", &[&path, &error.message]));
            }
        }
    }

    let read = models.par_iter().map(|model| {
        next(&model.name)?;
        Ok(input.read(model))
    });
    let read = read.collect::<Result<Vec<_>>>()?;
    let mut result = TextureScan {
        key: key.clone(),
        targets: binders.iter().filter(|path| is_target(path)).map(|path| path.to_string()).collect(),
        models: 0,
        used: 0,
        present: 0,
        own: 0,
        missing: Vec::new(),
        not_found: Vec::new(),
        problems,
    };
    let (mut used, mut present, mut own) = (HashSet::new(), HashSet::new(), HashSet::new());
    let mut missing: BTreeMap<String, Missing> = BTreeMap::new();
    let mut unknown: BTreeMap<String, Missing> = BTreeMap::new();
    for (model, read) in models.iter().zip(read) {
        let textures = match read {
            Ok(Some(textures)) => textures,
            Ok(None) => {
                let path = model.container.as_ref().map_or("-", VfsPath::as_str);
                result.problems.push(words.format("MAP_TextureTransfer_Problem_Model", &[&model.name, &path]));
                continue;
            }
            Err(error) => {
                let arguments: [&dyn sb_settings::localization::Argument; 2] = [&model.name, &error.message];
                result.problems.push(words.format("MAP_TextureTransfer_Problem_Model_Error", &arguments));
                continue;
            }
        };
        result.models += 1;
        let used_by = if model.parts > 1 { format!("{} ({})", model.name, model.parts) } else { model.name.clone() };
        for path in textures.paths {
            let name = stem(&path);
            if name.is_empty() {
                continue;
            }
            used.insert(name.clone());
            if textures.own.contains(&name) {
                own.insert(name);
                continue;
            }
            let holders = index.get(&name).map(Vec::as_slice).unwrap_or_default();
            if holders.iter().any(|binder| is_target(&binders[*binder])) {
                present.insert(name);
                continue;
            }
            let entries = if holders.is_empty() { &mut unknown } else { &mut missing };
            let entry = entries.entry(sort_key(&name)).or_insert_with(|| Missing::new(name));
            entry.used_by.insert(sort_key(&used_by), used_by.clone());
            if entry.seen.insert(sort_key(&path)) {
                entry.paths.push(path);
            }
        }
    }
    (result.used, result.present, result.own) = (used.len(), present.len(), own.len());
    let sources = |entry: &Missing| {
        // The area that the first path names comes first
        let named = kind.key_of_texture(&entry.paths[0]);
        let holders: BTreeSet<_> = index[&entry.name].iter().copied().collect();
        let mut paths: Vec<_> = holders.into_iter().map(|binder| binders[binder].as_str()).collect();
        paths.sort_by_cached_key(|path| (kind.key_of_binder(path) != named, sort_key(path)));
        paths.into_iter().map(str::to_owned).collect()
    };
    result.missing = missing
        .into_values()
        .map(|entry| MissingTexture {
            sources: sources(&entry),
            name: entry.name,
            texture_paths: entry.paths,
            used_by: entry.used_by.into_values().collect(),
        })
        .collect();
    result.not_found = unknown
        .into_values()
        .map(|mut entry| UnknownTexture {
            name: entry.name,
            texture_path: entry.paths.swap_remove(0),
            used_by: entry.used_by.into_values().collect(),
        })
        .collect();
    Ok(result)
}

/// A texture that the map's binders don't have, while the models are gone through.
struct Missing {
    name: String,
    paths: Vec<String>,
    seen: HashSet<String>,
    used_by: BTreeMap<String, String>,
}

impl Missing {
    fn new(name: String) -> Self {
        Self { name, paths: Vec::new(), seen: HashSet::new(), used_by: BTreeMap::new() }
    }
}

impl ScanInput {
    /// `None` when there is no such model.
    fn read(&self, model: &Model) -> Result<Option<ModelTextures>> {
        let fs = self.files.fs();
        let Some(path) = &model.container else { return Ok(None) };
        let mut found =
            Found { containers: &self.containers, has_model: false, paths: Vec::new(), own: HashSet::new() };
        if path.as_str().to_ascii_lowercase().ends_with("bhd") {
            // Dark Souls II: all map pieces of the map, so only the one that is named
            let packed = VfsPath::new(&format!("{}bdt", &path.as_str()[..path.as_str().len() - 3]))?;
            let [Some(data), Some(packed)] = self.files.read_pair(path, &packed, |file| fs.try_read(file))? else {
                return Ok(None);
            };
            let files = packed_files(&data, &self.containers).unwrap_or_default();
            let inner = stem(&model.inner);
            for file in files.iter().filter(|file| stem(file.name.as_deref().unwrap_or_default()) == inner) {
                found.add(&file.contents(&packed, &self.containers.options)?.0, 0..2)?;
            }
        } else {
            let Some(data) = fs.try_read(path)? else { return Ok(None) };
            found.add(&data, 0..3)?;
        }
        let mut seen = HashSet::new();
        found.paths.retain(|path| seen.insert(sort_key(path)));
        Ok(found.has_model.then_some(ModelTextures { paths: found.paths, own: found.own }))
    }
}

/// What is found in the files of a model.
struct Found<'a> {
    containers: &'a Containers,
    has_model: bool,
    paths: Vec<String>,
    own: HashSet<String>,
}

impl Found<'_> {
    /// `depth` counts how far binders may still be in binders.
    fn add(&mut self, data: &[u8], depth: Range<usize>) -> Result<()> {
        let options = &self.containers.options;
        let (data, _) = unwrap_dcx(data, options)?;
        let inner = depth.start + 1..depth.end;
        match data.get(..4).unwrap_or_default() {
            b"FLVE" => {
                let mut add = |path: &str| {
                    if !path.trim().is_empty() {
                        self.paths.push(path.to_owned());
                    }
                };
                // Both kinds begin the same
                if Flver2::is(&data) {
                    let flver = Flver2::from_bytes(&data)?;
                    let textures = flver.materials.iter().flat_map(|material| &material.textures);
                    textures.for_each(|texture| add(&texture.path));
                    self.has_model = true;
                } else if Flver0::is(&data) {
                    let flver = Flver0::from_bytes(&data)?;
                    let textures = flver.materials.iter().flat_map(|material| &material.textures);
                    textures.for_each(|texture| add(&texture.path));
                    self.has_model = true;
                }
            }
            b"TPF\0" => self.own.extend(texture_names(&data).unwrap_or_default().iter().map(|name| stem(name))),
            b"BND3" if !inner.is_empty() => {
                let binder = Bnd3Reader::new(data.into_owned(), options)?;
                for file in &binder.files {
                    self.add(&binder.read_file(file)?, inner.clone())?;
                }
            }
            b"BND4" if !inner.is_empty() => {
                let binder = Bnd4Reader::new(data.into_owned(), options)?;
                for file in &binder.files {
                    self.add(&binder.read_file(file)?, inner.clone())?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}
