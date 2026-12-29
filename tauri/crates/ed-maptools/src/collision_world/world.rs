use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ed_map::companion::prefab;
use ed_map::entities::{Places, Role};
use ed_map::havok_banks::HavokFiles;
use ed_map::session::{EntityKind, FileKind, MapSession, OpenMap};
use parking_lot::Mutex;
use rayon::prelude::*;
use sb_containers::ReadOptions;
use sb_contract::{AppError, DocId, Part, Project, ProjectType, Result, TaskContext};
use sb_fields::Value;
use sb_havok::HavokDocument;
use sb_io::Matrix4x4;
use sb_maps::read::read_options;
use sb_project::locators::models::placed_object_collision;
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_settings::settings::HavokCollisionType;
use sb_settings::Settings;

use super::reader::{
    map_source, normalize_name, read_asset, read_loose, stops_player, triangles_of, MapBinder, Triangles,
};
use super::set::{CollisionMesh, CollisionSet, MeshKind};
use super::tree::TriangleTree;

/// Errors after these aren't kept.
const MAX_ERRORS: usize = 200;

/// The collision of the open maps (`FirstPersonCollisionWorld`): that of their collision parts and of their assets. It is
/// read from the files of the game, whatever the viewport shows, as hiding a collision mustn't drop a player through it.
/// Edits of collision that aren't saved are in it.
#[derive(Debug, Default)]
pub struct CollisionWorld {
    current: Arc<CollisionSet>,
    status: BuildStatus,
    /// What it was built from. `None` before the first time.
    built: Option<State>,
    cache: Arc<Mutex<Cache>>,
}

impl Part for CollisionWorld {}

/// What a build made (`FirstPersonBuildStatus`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BuildStatus {
    pub maps: usize,
    pub map_parts: usize,
    /// Of those, how many have collision only in the other layer.
    pub map_parts_of_other_layer: usize,
    pub map_parts_without_collision: usize,
    /// Collision parts that don't stop the player.
    pub map_parts_not_for_player: usize,
    pub map_triangles: usize,
    pub asset_placements: usize,
    pub asset_models: usize,
    pub asset_models_without_collision: usize,
    pub asset_triangles: usize,
    /// In bytes.
    pub memory: usize,
    /// What couldn't be read.
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Wanted {
    is_high: bool,
    fall_protection: bool,
    assets: bool,
    dummy_assets: bool,
}

/// What decides whether a build is still right. Parts that were moved don't, as in C#: whoever walks asks for a new one
/// when it starts.
#[derive(Debug, Clone)]
struct State {
    wanted: Wanted,
    maps: Vec<DocId>,
    documents: HashMap<(DocId, String), Arc<HavokDocument>>,
}

impl PartialEq for State {
    fn eq(&self, other: &Self) -> bool {
        let is_same =
            |(key, document): (_, &Arc<_>)| other.documents.get(key).is_some_and(|o| Arc::ptr_eq(o, document));
        self.wanted == other.wanted
            && self.maps == other.maps
            && self.documents.len() == other.documents.len()
            && self.documents.iter().all(is_same)
    }
}

/// A file that triangles come from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Source {
    Map { map: DocId, name: String },
    Asset(VfsPath),
}

/// Triangles that were read, `None` when there are none, and the open document they are from.
#[derive(Debug, Clone)]
struct Known {
    triangles: Option<Arc<Triangles>>,
    document: Option<Arc<HavokDocument>>,
}

#[derive(Debug, Default)]
struct Cache {
    files: HashMap<Source, Known>,
    placed: HashMap<(u32, usize), Placed>,
}

#[derive(Debug, Clone)]
struct Placed {
    triangles: Arc<Triangles>,
    mesh: Arc<CollisionMesh>,
}

/// Somewhere to read triangles.
struct Candidate {
    source: Source,
    /// The path of the binder or the loose file, and the name in the binder.
    path: String,
    entry: Option<String>,
    /// What else the collision of an asset can be called.
    names: Vec<String>,
    document: Option<Arc<HavokDocument>>,
}

/// One collision to place, with the files to try in order.
struct Job {
    kind: MeshKind,
    map: DocId,
    part: u32,
    part_name: String,
    /// Which of the collisions of the part.
    slot: usize,
    world: Matrix4x4,
    candidates: Vec<Arc<Candidate>>,
}

impl CollisionWorld {
    /// Empty until it was built once.
    pub fn current(&self) -> &Arc<CollisionSet> {
        &self.current
    }

    pub fn status(&self) -> &BuildStatus {
        &self.status
    }
}

impl State {
    fn of(project: &Project) -> Result<Self> {
        let settings = &project.shared.get::<Settings>().map_editor;
        let maps: Vec<_> = project.parts.get::<MapSession>()?.maps().iter().map(OpenMap::id).collect();
        let mut documents = HashMap::new();
        if let Ok(files) = project.parts.get::<HavokFiles>() {
            for map in &maps {
                for file in files.of(*map, FileKind::Collision) {
                    if let Some(document) = file.document() {
                        documents.insert((*map, normalize_name(file.name())), document.clone());
                    }
                }
            }
        }
        let wanted = Wanted {
            is_high: settings.MapEditor_FirstPerson_Layer == HavokCollisionType::High,
            fall_protection: settings.MapEditor_FirstPerson_Fall_Protection,
            assets: settings.MapEditor_FirstPerson_Assets,
            dummy_assets: settings.MapEditor_FirstPerson_Dummy_Assets,
        };
        Ok(Self { wanted, maps, documents })
    }
}

/// Whether maps, collision or settings changed since the last [`build`].
pub fn is_out_of_date(project: &Project) -> Result<bool> {
    let state = State::of(project)?;
    Ok(project.parts.get::<CollisionWorld>().ok().is_none_or(|world| world.built.as_ref() != Some(&state)))
}

/// Brings the collision of the open maps up to date, also after parts were moved, and gives it. What didn't change is
/// kept. It takes long, so call it in a task. An error when no map is open, or collision is turned off.
pub fn build(cx: &TaskContext) -> Result<Arc<CollisionSet>> {
    let (jobs, status, state, cache, model, options) = cx.edit(|project| {
        if !project.parts.contains::<CollisionWorld>() {
            project.parts.insert(CollisionWorld::default());
        }
        let project = &*project;
        let state = State::of(project)?;
        let model = project.parts.get::<ProjectModel>()?.clone();
        let settings = project.shared.get::<Settings>();
        let game = model.descriptor.project_type;
        if !settings.map_editor.MapEditor_ModelLoad_Collisions || state.maps.is_empty() {
            return Err(AppError::refused("There is no collision without an open map, or while it isn't loaded"));
        }
        let mut gathering = Gathering {
            model: &model,
            settings: &settings,
            state: &state,
            assets: HashMap::new(),
            prefabs: HashMap::new(),
            jobs: Vec::new(),
            left_out: 0,
        };
        for map in project.parts.get::<MapSession>()?.maps() {
            gathering.add_map(&Places::of(project, map), map)?;
        }
        let Gathering { jobs, left_out, .. } = gathering;
        let status =
            BuildStatus { maps: state.maps.len(), map_parts_not_for_player: left_out, ..BuildStatus::default() };
        let cache = project.parts.get::<CollisionWorld>()?.cache.clone();
        Ok((jobs, status, state, cache, model.clone(), read_options(game, &settings)))
    })?;

    let build = Build { cx, game: model.descriptor.project_type, model: &model, options, errors: Mutex::default() };
    // Another build that runs already is waited for, and what it read is taken from it
    let mut cache = cache.lock();
    build.read_files(&jobs, &mut cache, &state)?;
    let (set, status) = build.place(&jobs, &mut cache, status)?;
    drop(cache);
    let set = Arc::new(set);
    for error in status.errors.iter().take(20) {
        tracing::warn!("[First Person] {error}");
    }
    cx.edit(|project| {
        let world = project.parts.get_mut::<CollisionWorld>()?;
        (world.current, world.status, world.built) = (set.clone(), status, Some(state));
        Ok(set)
    })
}

struct Gathering<'a> {
    model: &'a ProjectModel,
    settings: &'a Settings,
    state: &'a State,
    assets: HashMap<String, Option<Arc<Candidate>>>,
    prefabs: HashMap<String, Arc<[prefab::Member]>>,
    jobs: Vec<Job>,
    left_out: usize,
}

impl Gathering<'_> {
    fn add_map(&mut self, places: &Places, map: &OpenMap) -> Result<()> {
        let game = self.model.descriptor.project_type;
        let wanted = self.state.wanted;
        for (part, entity) in map.of_kind(EntityKind::Part) {
            let Some(role) = entity.role() else { continue };
            let Some(Value::String(model)) = places.property(part, "ModelName") else { continue };
            let model = &*model;
            if model.is_empty() {
                continue;
            }
            let job = |kind, slot, world, candidates| Job {
                kind,
                map: map.id(),
                part,
                part_name: map.name_of(part).into_owned(),
                slot,
                world,
                candidates,
            };
            match role {
                Role::Collision if model.len() >= 2 => {
                    if !is_for_player(game, places.property(part, "HitFilterID")) {
                        self.left_out += 1;
                        continue;
                    }
                    let world = places.world_matrix(part)?;
                    let layers = if wanted.is_high { ['h', 'l'] } else { ['l', 'h'] };
                    let candidates = layers.into_iter().filter_map(|layer| self.map_candidate(map, model, layer));
                    let candidates = candidates.collect();
                    self.jobs.push(job(MeshKind::Map, 0, world, candidates));
                    if wanted.fall_protection {
                        let candidates = self.map_candidate(map, model, 'f').into_iter().collect();
                        self.jobs.push(job(MeshKind::Map, 1, world, candidates));
                    }
                }
                Role::PrefabAsset if wanted.assets => {
                    let world = places.world_matrix(part)?;
                    let members = self
                        .prefabs
                        .entry(model.to_owned())
                        .or_insert_with(|| {
                            prefab::members(self.model, model, &read_options(game, self.settings))
                                .unwrap_or_else(|error| {
                                    tracing::warn!("{error}");
                                    Vec::new()
                                })
                                .into()
                        })
                        .clone();
                    for (slot, member) in members.iter().enumerate() {
                        if let Some(candidate) = self.asset_candidate(&member.model) {
                            self.jobs.push(job(MeshKind::Asset, slot, member.world * world, vec![candidate]));
                        }
                    }
                }
                Role::Asset | Role::DummyAsset if wanted.assets && (role == Role::Asset || wanted.dummy_assets) => {
                    if let Some(candidate) = self.asset_candidate(model) {
                        let world = places.world_matrix(part)?;
                        self.jobs.push(job(MeshKind::Asset, 0, world, vec![candidate]));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn map_candidate(&self, map: &OpenMap, model: &str, layer: char) -> Option<Arc<Candidate>> {
        let source = map_source(self.model.descriptor.project_type, map.name(), model, layer)?;
        let name = normalize_name(source.entry.as_ref().unwrap_or(&source.path));
        let key = (map.id(), name);
        let document = self.state.documents.get(&key).cloned();
        let (map, name) = key;
        let source_file = Source::Map { map, name };
        Some(Arc::new(Candidate {
            source: source_file,
            path: source.path,
            entry: source.entry,
            names: Vec::new(),
            document,
        }))
    }

    /// One for each model, which all its parts share. `None` when it has no collision.
    fn asset_candidate(&mut self, model: &str) -> Option<Arc<Candidate>> {
        let key = model.to_ascii_lowercase();
        if let Some(known) = self.assets.get(&key) {
            return known.clone();
        }
        let layer = if self.state.wanted.is_high { HavokCollisionType::High } else { HavokCollisionType::Low };
        let candidate = placed_object_collision(self.model, model, layer).and_then(|asset| {
            let path = asset.container(self.model)?;
            let archive = asset.archive.as_deref().map(|archive| archive.rsplit('/').next().unwrap_or(archive));
            let archive = archive.map(|name| name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_owned());
            let names = [asset.asset_name, asset.virtual_path, archive].into_iter().flatten().collect();
            let candidate = Candidate {
                path: path.as_str().to_owned(),
                source: Source::Asset(path),
                entry: None,
                names,
                document: None,
            };
            Some(Arc::new(candidate))
        });
        self.assets.insert(key, candidate.clone());
        candidate
    }
}

/// A part that doesn't say what it stops counts as the player's.
fn is_for_player(game: ProjectType, filter: Option<Value>) -> bool {
    filter.and_then(|filter| filter.as_integer()).is_none_or(|filter| stops_player(game, filter))
}

struct Build<'a> {
    cx: &'a TaskContext,
    game: ProjectType,
    model: &'a ProjectModel,
    options: ReadOptions,
    errors: Mutex<Vec<String>>,
}

impl Build<'_> {
    fn report(&self, error: String) {
        let mut errors = self.errors.lock();
        if errors.len() < MAX_ERRORS {
            errors.push(error);
        }
    }

    /// Reads the files that aren't known yet: first what each part would take, then for those without it the next.
    fn read_files(&self, jobs: &[Job], cache: &mut Cache, state: &State) -> Result<()> {
        cache.files.retain(|source, _| match source {
            Source::Map { map, .. } => state.maps.contains(map),
            Source::Asset(_) => true,
        });
        let tries = jobs.iter().map(|job| job.candidates.len()).max().unwrap_or(0);
        for index in 0..tries {
            let mut asked = HashSet::new();
            let needed =
                jobs.iter().filter(|job| found(&job.candidates[..index.min(job.candidates.len())], cache).is_none());
            let needed = needed.filter_map(|job| job.candidates.get(index));
            let needed = needed.filter(|candidate| !cache.has(candidate) && asked.insert(&candidate.source));
            let needed: Vec<_> = needed.cloned().collect();
            let mut binders: HashMap<&str, Vec<&Candidate>> = HashMap::new();
            for candidate in &needed {
                // A binder is read once, and let go of when its files are read
                binders.entry(&candidate.path).or_default().push(candidate);
            }
            let binders: Vec<_> = binders.into_iter().collect();
            let read = binders.par_iter().map(|(path, candidates)| self.read_file(path, candidates));
            for (source, known) in read.collect::<Result<Vec<_>>>()?.into_iter().flatten() {
                cache.files.insert(source, known);
            }
        }
        Ok(())
    }

    /// Reads what is wanted of one file.
    fn read_file(&self, path: &str, candidates: &[&Candidate]) -> Result<Vec<(Source, Known)>> {
        self.cx.check()?;
        let read = |path: &str| {
            let path = VfsPath::new(path).ok()?;
            Some(self.model.files.fs().try_read(&path).ok()??.to_vec())
        };
        let needs_binder = candidates.iter().any(|candidate| candidate.entry.is_some() && candidate.document.is_none());
        let binder = if needs_binder {
            MapBinder::read(&read, self.game, path, &self.options).unwrap_or_else(|error| {
                self.report(format!("{path}: {}", error.message));
                None
            })
        } else {
            None
        };
        let triangles = |candidate: &&Candidate| {
            self.cx.check()?;
            let report = &mut |error| self.report(error);
            let triangles = match (&candidate.source, &candidate.document, &candidate.entry) {
                (Source::Asset(_), ..) => {
                    let names: Vec<_> = candidate.names.iter().map(String::as_str).collect();
                    read_asset(&read, self.game, path, &names, &self.options, report)
                }
                (Source::Map { name, .. }, Some(document), _) => Some(triangles_of(document, name, report)),
                (_, None, None) => read_loose(&read, self.game, path, &self.options, report),
                (_, None, Some(entry)) => {
                    binder.as_ref().and_then(|binder| binder.triangles(entry, &self.options, report))
                }
            };
            let triangles = triangles.filter(|triangles| !triangles.is_empty()).map(Arc::new);
            Ok((candidate.source.clone(), Known { triangles, document: candidate.document.clone() }))
        };
        candidates.par_iter().map(triangles).collect()
    }

    /// Places the collision of each part. What didn't move since the last time is kept.
    fn place(&self, jobs: &[Job], cache: &mut Cache, mut status: BuildStatus) -> Result<(CollisionSet, BuildStatus)> {
        let (files, old) = (&*cache, &cache.placed);
        let place = |job: &Job| {
            self.cx.check()?;
            let Some((index, triangles)) = found(&job.candidates, files) else { return Ok(None) };
            let known = old.get(&(job.part, job.slot)).filter(|placed| {
                let mesh = &placed.mesh;
                Arc::ptr_eq(&placed.triangles, triangles)
                    && (mesh.world, mesh.kind, mesh.map, &mesh.part_name)
                        == (job.world, job.kind, job.map, &job.part_name)
            });
            let make = || Placed {
                triangles: triangles.clone(),
                mesh: Arc::new(CollisionMesh {
                    kind: job.kind,
                    map: job.map,
                    part: job.part,
                    part_name: job.part_name.clone(),
                    source: job.candidates[index].name(),
                    world: job.world,
                    tree: TriangleTree::new(&triangles.placed(&job.world)),
                }),
            };
            Ok(Some((index, known.cloned().unwrap_or_else(make))))
        };
        let placed = jobs.par_iter().map(place).collect::<Result<Vec<_>>>()?;

        let (mut models, mut empty_models) = (HashSet::new(), HashSet::new());
        for (job, placed) in jobs.iter().zip(&placed) {
            let count = placed.as_ref().map_or(0, |(_, placed)| placed.mesh.tree.len());
            if job.kind == MeshKind::Asset {
                let model = &job.candidates[0].source;
                models.insert(model);
                if placed.is_none() {
                    empty_models.insert(model);
                }
                status.asset_placements += usize::from(placed.is_some());
                status.asset_triangles += count;
            } else {
                status.map_parts += usize::from(placed.is_some());
                status.map_parts_without_collision += usize::from(placed.is_none());
                status.map_parts_of_other_layer += usize::from(placed.as_ref().is_some_and(|(index, _)| *index > 0));
                status.map_triangles += count;
            }
        }
        (status.asset_models, status.asset_models_without_collision) = (models.len(), empty_models.len());
        let set: CollisionSet = placed.iter().flatten().map(|(_, placed)| placed.mesh.clone()).collect();
        status.memory = set.memory();
        status.errors = std::mem::take(&mut self.errors.lock());
        status.errors.sort();
        let keys = jobs.iter().map(|job| (job.part, job.slot));
        cache.placed = keys.zip(placed).filter_map(|(key, placed)| Some((key, placed?.1))).collect();
        Ok((set, status))
    }
}

impl Candidate {
    fn name(&self) -> String {
        match &self.source {
            Source::Map { name, .. } => name.clone(),
            Source::Asset(path) => path.as_str().to_owned(),
        }
    }
}

impl Cache {
    /// Whether a file was read as it is now.
    fn has(&self, candidate: &Candidate) -> bool {
        self.files.get(&candidate.source).is_some_and(|known| match (&known.document, &candidate.document) {
            (Some(known), Some(document)) => Arc::ptr_eq(known, document),
            (None, None) => true,
            _ => false,
        })
    }
}

/// The first of the files that was read and has triangles.
fn found<'a>(candidates: &[Arc<Candidate>], cache: &'a Cache) -> Option<(usize, &'a Arc<Triangles>)> {
    let read = |candidate: &Arc<Candidate>| cache.files.get(&candidate.source)?.triangles.as_ref();
    candidates.iter().enumerate().find_map(|(index, candidate)| Some((index, read(candidate)?)))
}
