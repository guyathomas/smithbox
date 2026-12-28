use super::{
    snapshot::{Options, Part, Snapshot, Sources, Stamp},
    Claim, Status,
};
use ed_map::{companion::prefab, entities::Role};
use sb_collision::world::{
    reader::{map_collision_source, normalize_name, read_collision_file, triangles_of, MapBinder},
    CollisionSet, Kind, Mesh, TriangleTree, Triangles,
};
use sb_contract::{DocId, Result, TaskContext};
use sb_havok::HavokDocument;
use sb_io::Matrix4x4;
use sb_project::{locators::models::placed_object_collision, project_model::ProjectModel, vfs::VfsPath};
use sb_settings::settings::HavokCollisionType;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};

pub(super) struct Built {
    pub stamp: Stamp,
    pub status: Status,
    pub set: Arc<CollisionSet>,
    local: HashMap<String, Arc<Local>>,
    placed: HashMap<Placement, Arc<Mesh>>,
}

struct Local {
    input: Input,
    mesh: Option<Triangles>,
    errors: Vec<String>,
}

#[derive(Clone)]
struct Input {
    map: Option<DocId>,
    path: String,
    names: Vec<String>,
    edited: Option<Arc<HavokDocument>>,
}

impl Input {
    fn matches(&self, other: &Self) -> bool {
        self.map == other.map
            && self.path == other.path
            && self.names == other.names
            && match (&self.edited, &other.edited) {
                (Some(l), Some(r)) => Arc::ptr_eq(l, r),
                (None, None) => true,
                _ => false,
            }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Layer {
    Map,
    Fall,
    Asset(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Placement {
    entity: u32,
    layer: Layer,
}

#[derive(Clone)]
struct Candidate {
    key: String,
    input: Input,
}

impl Candidate {
    fn collision(map: &Sources, part: &Part, game: &str, letter: char) -> Option<Self> {
        let (path, entry) = map_collision_source(game, &map.name, &part.model, letter)?;
        let name = normalize_name(entry.as_deref().unwrap_or(&path));
        if map.removed.contains(&name) {
            return None;
        }
        let key = format!("map|{}|{name}", map.name);
        let input = Input {
            map: Some(map.id),
            path,
            names: entry.into_iter().collect(),
            edited: map.documents.get(&name).cloned(),
        };
        Some(Self { key, input })
    }

    fn asset(model: &ProjectModel, name: &str, options: Options) -> Option<Self> {
        let asset = placed_object_collision(model, name, options.layer)?;
        let path = asset.container(model)?;
        let key = format!("asset|{}", path.key());
        let names = [asset.asset_name, asset.virtual_path, asset.archive]
            .into_iter()
            .flatten()
            .map(|s| normalize_name(&s))
            .collect();
        Some(Self { key, input: Input { map: None, path: path.as_str().to_owned(), names, edited: None } })
    }
}

struct Job<'a> {
    place: Placement,
    map: &'a str,
    part: &'a str,
    world: Matrix4x4,
    candidates: Vec<Option<Candidate>>,
}

fn gather<'a>(cx: &TaskContext, snapshot: &'a Snapshot, status: &mut Status) -> Result<Vec<Job<'a>>> {
    let options = snapshot.stamp.options;
    let game = options.game.folder();
    let layers = if options.layer == HavokCollisionType::High { ['h', 'l'] } else { ['l', 'h'] };
    let mut assets = HashMap::new();
    let mut prefabs = HashMap::new();
    let mut jobs = Vec::new();
    for map in &snapshot.maps {
        status.map_parts_filtered += map.objects.filtered;
        for part in &map.objects.parts {
            cx.check()?;
            let job = |layer, world, candidates| Job {
                place: Placement { entity: part.id, layer },
                map: &map.name,
                part: &part.name,
                world,
                candidates,
            };
            if part.role == Role::Collision {
                let candidate = |letter| Candidate::collision(map, part, game, letter);
                jobs.push(job(Layer::Map, part.world, layers.map(candidate).into()));
                if options.fall {
                    jobs.push(job(Layer::Fall, part.world, vec![candidate('f')]))
                }
                continue;
            }
            if !options.assets || (part.role == Role::DummyAsset && !options.dummies) {
                continue;
            }
            let mut asset = |index, name: &str, world| {
                let found = assets
                    .entry(name.to_ascii_lowercase())
                    .or_insert_with(|| Candidate::asset(&snapshot.model, name, options));
                if let Some(c) = found {
                    jobs.push(job(Layer::Asset(index), world, vec![Some(c.clone())]))
                }
            };
            if part.role == Role::PrefabAsset {
                let members = prefabs.entry(part.model.to_ascii_lowercase()).or_insert_with(|| {
                    prefab::members(&snapshot.model, &part.model, &options.read).unwrap_or_else(|e| {
                        if status.errors.len() < 200 {
                            status.errors.push(format!("{}: {e}", part.model))
                        }
                        Vec::new()
                    })
                });
                for (i, member) in members.iter().enumerate() {
                    asset(i, &member.model, member.world * part.world)
                }
            } else {
                asset(0, &part.model, part.world)
            }
        }
    }
    Ok(jobs)
}

struct Reader<'a> {
    model: &'a ProjectModel,
    options: Options,
    binders: HashMap<String, Option<MapBinder>>,
}

impl Reader<'_> {
    fn load(&mut self, input: &Input, errors: &mut Vec<String>) -> Result<Option<Triangles>> {
        if let Some(edited) = &input.edited {
            let name = input.names.first().unwrap_or(&input.path);
            return Ok(Some(triangles_of(edited, name, errors)?));
        }
        let fs = self.model.files.fs();
        let read = |path: &str| fs.try_read(&VfsPath::new(path)?);
        let game = self.options.game.folder();
        let options = &self.options.read;
        if let (Some(_), Some(name)) = (input.map, input.names.first()) {
            let binder = self.binders.entry(input.path.clone()).or_insert_with(|| {
                MapBinder::read_at(read, game, &input.path, options).unwrap_or_else(|e| {
                    errors.push(format!("{}: {e}", input.path));
                    None
                })
            });
            return match binder {
                Some(b) => Ok(b.read_triangles(name, errors)?),
                None => Ok(None),
            };
        }
        let names = input.names.iter().map(String::as_str).collect::<Vec<_>>();
        read_collision_file(read, game, &input.path, &names, options, errors)
    }

    fn decode(&mut self, candidate: &Candidate) -> Arc<Local> {
        let mut errors = Vec::new();
        let mesh = self.load(&candidate.input, &mut errors).unwrap_or_else(|e| {
            errors.push(format!("{}: {e}", candidate.key));
            None
        });
        errors.truncate(200);
        Arc::new(Local { input: candidate.input.clone(), mesh: mesh.filter(|m| !m.vertices.is_empty()), errors })
    }
}

pub(super) fn run(cx: &TaskContext, snapshot: Snapshot, claim: &Claim) -> Result<Built> {
    let start = Instant::now();
    let mut status = Status { maps: snapshot.maps.len(), ..Default::default() };
    let jobs = gather(cx, &snapshot, &mut status)?;
    status.total = jobs.len();
    claim.progress(&status);
    let mut set = CollisionSet::default();
    let mut local = HashMap::new();
    let mut placed = HashMap::new();
    let mut models = HashSet::new();
    let mut missing = HashSet::new();
    let mut reader = Reader { model: &snapshot.model, options: snapshot.stamp.options, binders: HashMap::new() };
    let previous = claim.previous.as_deref();
    for job in jobs {
        cx.progress(status.done, status.total)?;
        let asset = matches!(job.place.layer, Layer::Asset(_));
        let kind = if asset { Kind::Asset } else { Kind::Map };
        let mut found = None;
        for (index, candidate) in job.candidates.iter().enumerate() {
            let Some(c) = candidate else { continue };
            let old = previous.and_then(|last| last.local.get(&c.key)).filter(|v| v.input.matches(&c.input));
            let data = local.entry(c.key.clone()).or_insert_with(|| {
                let data = old.cloned().unwrap_or_else(|| reader.decode(c));
                status.errors.extend(data.errors.iter().take(200 - status.errors.len()).cloned());
                data
            });
            let Some(triangles) = &data.mesh else { continue };
            let existing = previous.and_then(|last| last.placed.get(&job.place)).filter(|mesh| {
                old.is_some()
                    && mesh.world == job.world
                    && mesh.map_id == job.map
                    && mesh.part_name == job.part
                    && mesh.source == c.key
            });
            let mesh = existing.cloned().unwrap_or_else(|| {
                Arc::new(Mesh {
                    kind,
                    entity: job.place.entity,
                    map_id: job.map.to_owned(),
                    part_name: job.part.to_owned(),
                    source: c.key.clone(),
                    world: job.world,
                    tree: Arc::new(TriangleTree::new(&triangles.place(&job.world))),
                })
            });
            if mesh.tree.triangle_count() != 0 {
                found = Some((mesh, index));
                break;
            }
        }
        if let Some(c) = job.candidates.first().and_then(Option::as_ref).filter(|_| asset) {
            models.insert(c.key.clone());
            if found.is_none() {
                missing.insert(c.key.clone());
            }
        }
        match found {
            Some((mesh, index)) => {
                if asset {
                    status.asset_placements += 1;
                    status.asset_triangles += mesh.tree.triangle_count();
                } else {
                    status.map_parts += 1;
                    status.map_parts_fallback += usize::from(index > 0);
                    status.map_triangles += mesh.tree.triangle_count();
                }
                set.add(mesh.clone());
                placed.insert(job.place, mesh);
            }
            None if !asset => status.map_parts_missing += 1,
            None => {}
        }
        status.done += 1;
        claim.progress(&status);
    }
    cx.progress(status.total, status.total)?;
    status.asset_models = models.len();
    status.asset_models_missing = missing.len();
    status.memory_bytes = set.memory_bytes();
    status.milliseconds = start.elapsed().as_millis() as usize;
    Ok(Built { stamp: snapshot.stamp, status, set: Arc::new(set), local, placed })
}
