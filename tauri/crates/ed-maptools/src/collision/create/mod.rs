//! Compute the exact mesh and overwrite list before asking the editor for a
//! decision. An accepted plan is single-use and bound to the map, selected
//! models and point outline the user saw. HKX changes, WALL remaps and an
//! optional new part share one undo group.
mod fall;
mod geometry;
mod models;
pub(crate) mod parts;
mod writing;

use super::{
    data::{self, stale, Stamp},
    session,
};
use crate::{
    point_shape::{self, Owner, Snapshot},
    transfer::placement,
};
use ed_map::{
    entities::{Places, Role},
    havok_banks::{CollisionReview, HavokFiles, Layer},
    scene,
    session::{EntityKind, FileKind, MapSession, OpenMap},
};
use geometry::{CreationShape, Geometry};
use models::{SourceMeshes, Sources};
use sb_collision::{fall_shapes, naming::Naming, shapes};
use sb_contract::{AppError, Bytes, DocId, Part, Project, ProjectType, Registry, Result, TaskContext};
use sb_fields::Value;
use sb_io::Matrix4x4;
use sb_project::project_model::containers_game;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.query("map/collision/create-options", options);
    r.task("map/collision/create-sources", models::load);
    r.task("map/collision/create-preview", preview);
    r.task("map/collision/create-thumbnail", thumbnail);
    r.task("map/collision/create", writing::commit);
}

#[derive(Clone, Copy, Deserialize, TS)]
pub struct CreateTarget {
    view: u32,
    map: DocId,
}

impl CreateTarget {
    fn open(self, p: &Project) -> Result<&OpenMap> {
        let map = p.parts.get::<MapSession>()?.map(self.map)?;
        if map.view() != self.view {
            return Err(stale());
        }
        Ok(map)
    }
}

#[derive(Default)]
struct Drafts {
    models: HashMap<u32, Arc<Sources>>,
    plans: HashMap<u32, Arc<Draft>>,
}

impl Part for Drafts {}

pub fn close(p: &mut Project, view: u32) {
    if let Ok(d) = p.parts.get_mut::<Drafts>() {
        d.plans.remove(&view);
        d.models.remove(&view);
    }
}

pub fn unload(p: &mut Project, map: DocId) {
    if let Ok(d) = p.parts.get_mut::<Drafts>() {
        d.plans.retain(|_, plan| plan.target.map != map);
        d.models.retain(|_, sources| sources.map != map);
    }
}

#[derive(Serialize, TS)]
struct Catalog {
    token: u32,
    rows: Vec<SourceMeshes>,
}

#[derive(Serialize, TS)]
struct CreateOptions {
    handoff: Option<String>,
    available: Vec<Layer>,
    selected: Vec<models::Source>,
    example: String,
    max: usize,
    suggestion: String,
    armored: bool,
    orb: Option<[f32; 3]>,
}

struct Inventory {
    naming: Naming,
    available: Vec<Layer>,
    ids: HashSet<String>,
    placed: Vec<(u32, String)>,
}

impl Inventory {
    fn read(p: &Project, game: ProjectType, map: &OpenMap) -> Result<Self> {
        let naming = Naming::new(containers_game(game)?);
        let files = p.parts.get::<HavokFiles>()?;
        let can_fall = matches!(game, ProjectType::AC6 | ProjectType::ER | ProjectType::NR | ProjectType::DB_NT);
        let available = Layer::ALL
            .into_iter()
            .filter(|&l| (l != Layer::FallProtection || can_fall) && files.has_layer(map.id(), l))
            .collect();
        let mut ids: HashSet<_> =
            files.of(map.id(), FileKind::Collision).filter_map(|f| naming.id_from_file(f.name())).collect();
        let mut placed = vec![];
        for (object, ent) in map.of_kind(EntityKind::Part) {
            if ent.role() != Some(Role::Collision) {
                continue;
            }
            let Ok(Value::String(model)) = map.value(object, "ModelName") else {
                continue;
            };
            if let Some(id) = naming.id_from_model(&model) {
                ids.insert(id);
            }
            placed.push((object, model));
        }
        Ok(Self { naming, available, ids, placed })
    }
}

#[derive(Deserialize, TS)]
struct InventoryRequest {
    view: u32,
    map: DocId,
    handoff: Option<u32>,
}

fn options(p: &Project, query: InventoryRequest) -> Result<CreateOptions> {
    let target = CreateTarget { view: query.view, map: query.map };
    let game = data::check(p)?;
    let map = target.open(p)?;
    let inv = Inventory::read(p, game, map)?;
    let suggestion = inv.naming.suggest(inv.ids.iter().map(String::as_str))?;
    Ok(CreateOptions {
        handoff: inv.placed.iter().find_map(|(object, name)| (Some(*object) == query.handoff).then(|| name.clone())),
        available: inv.available,
        selected: models::selected(p, map)?,
        example: inv.naming.example().to_owned(),
        max: inv.naming.max_length(),
        suggestion,
        armored: game == ProjectType::AC6,
        orb: placement(p, target.view).ok().map(super::xyz),
    })
}

#[derive(Deserialize, TS)]
struct PreviewRequest {
    target: CreateTarget,
    number: String,
    layers: Vec<Layer>,
    shape: CreationShape,
    material: u32,
    up: bool,
    fall: Option<fall::FallOptions>,
}

#[derive(Serialize, TS, Clone)]
struct CreateFile {
    layer: Layer,
    name: String,
    exists: bool,
}

#[derive(Serialize, TS)]
struct CreatePreview {
    token: u32,
    model: String,
    files: Vec<CreateFile>,
    overwrite: bool,
    parts: usize,
    vertices: usize,
    before: usize,
    triangles: usize,
}

struct Spec {
    stamp: Stamp,
    target: CreateTarget,
    number: String,
    model: String,
    placed: Vec<u32>,
    sources: Option<Arc<Sources>>,
    points: Option<Snapshot>,
    files: Vec<CreateFile>,
    overwrite: bool,
    fall: Option<fall::FallOptions>,
}

impl Spec {
    fn read(p: &Project, input: &PreviewRequest) -> Result<Self> {
        let target = input.target;
        let stamp = Stamp::read(p, target.view)?;
        let map = target.open(p)?;
        let inv = Inventory::read(p, stamp.game, map)?;
        if !inv.available.contains(&Layer::High) {
            return Err(AppError::refused("The map has no high collision archive"));
        }
        // New file components must be parseable again by Naming::suggest.
        if !inv.naming.is_valid(&input.number) || !input.number.is_ascii() || input.number.ends_with('\n') {
            return Err(AppError::invalid(format!("Model ID should look like {}", inv.naming.example())));
        }
        let number = inv.naming.normalize(&input.number);
        let model = inv.naming.model_name(&number);
        let placed: Vec<_> =
            inv.placed.iter().filter_map(|(id, m)| model.eq_ignore_ascii_case(m).then_some(*id)).collect();
        if placed.is_empty() && parts::template(map, Role::Collision).is_none() {
            return Err(AppError::refused("There is no collision part in this map to copy"));
        }
        let bank = p.parts.get::<HavokFiles>()?;
        let mut files = Vec::new();
        for layer in inv.available.into_iter().filter(|l| input.layers.contains(l)) {
            let name = inv.naming.file_name(&layer.letter().to_string(), map.name(), &number)?;
            let existing = bank.find(target.map, FileKind::Collision, &name);
            files.push(CreateFile {
                layer,
                name: existing.map_or(name, |f| f.name().to_owned()),
                exists: existing.is_some(),
            });
        }
        if files.is_empty() || files.len() != input.layers.len() {
            return Err(AppError::invalid("Select one or more available collision layers"));
        }
        if input.layers.contains(&Layer::FallProtection) != input.fall.is_some() {
            return Err(AppError::invalid("Missing or unused fall protection settings"));
        }
        if let Some(fall) = input.fall {
            fall.check()?;
        }
        let overwrite = !placed.is_empty() || inv.ids.contains(&number) || files.iter().any(|f| f.exists);
        let (points, sources) = match input.shape {
            CreationShape::UserDefined { .. } => (Some(point_shape::snapshot(p, target.view, Owner::Collision)?), None),
            CreationShape::SelectedFlver { .. } => {
                let sources = p.parts.get::<Drafts>()?.models.get(&target.view).cloned().ok_or_else(stale)?;
                (None, Some(sources))
            }
            _ => (None, None),
        };
        let spec = Self { target, stamp, number, model, files, placed, overwrite, points, sources, fall: input.fall };
        spec.verify(p)?;
        Ok(spec)
    }
    fn verify(&self, p: &Project) -> Result<()> {
        self.stamp.verify(p)?;
        if let Some(points) = &self.points {
            points.verify(p)?;
        }
        if let Some(sources) = &self.sources {
            sources.verify(p, self.target)?;
            if !p
                .parts
                .get::<Drafts>()?
                .models
                .get(&self.target.view)
                .is_some_and(|current| Arc::ptr_eq(current, sources))
            {
                return Err(stale());
            }
        }
        if let Some(active) = session(p, self.target.view) {
            for f in &self.files {
                if active
                    .work
                    .files
                    .iter()
                    .any(|file| file.map == self.target.map && f.name.eq_ignore_ascii_case(&file.name) && file.dirty())
                {
                    return Err(AppError::refused(format!(
                        "Commit or discard pending edits to {} before overwriting it",
                        f.name
                    )));
                }
            }
        }
        Ok(())
    }

    fn placement(&self, p: &Project) -> Result<(Matrix4x4, Option<parts::Place>)> {
        let map = self.target.open(p)?;
        if let Some(&id) = self.placed.first() {
            return Ok((Places::of(p, map).world_matrix(id)?, None));
        }
        let place = if let Some(models) = &self.sources {
            parts::Place::anchor(p, map, models.anchor()?.1.source.object)?
        } else {
            let origin = if let Some(points) = &self.points {
                Some(*points.points.first().ok_or_else(stale)?)
            } else if scene::stage(p, self.target.view).is_ok() {
                Some(placement(p, self.target.view)?)
            } else {
                None
            };
            parts::Place::root(p, map, origin)?
        };
        Ok((place.world, Some(place)))
    }
}

struct Draft {
    token: u32,
    target: CreateTarget,
    spec: Spec,
    mesh: Geometry,
    originals: HashMap<String, CollisionReview>,
}

impl Draft {
    fn current(p: &Project, view: u32, token: u32) -> Result<Arc<Self>> {
        let draft =
            p.parts.get::<Drafts>()?.plans.get(&view).filter(|d| d.token == token).cloned().ok_or_else(stale)?;
        draft.spec.verify(p)?;
        Ok(draft)
    }
}

fn preview(cx: TaskContext, input: PreviewRequest) -> Result<CreatePreview> {
    let (spec, world) = cx.read(|p| {
        let spec = Spec::read(p, &input)?;
        let world = spec.placement(p)?.0;
        Ok((spec, world))
    })?;
    let mesh =
        Geometry::new(&input.shape, input.material, input.up, spec.sources.as_deref(), spec.points.as_ref(), &world)?;
    // Like BuildOverwritePlan, inspect the existing shapes before asking for
    // confirmation. The draft refers to these members, not the whole binder.
    let mut originals = HashMap::new();
    for file in spec.files.iter().filter(|f| f.exists) {
        cx.check()?;
        let review = CollisionReview::read(&cx, spec.target.map, &file.name)?;
        let doc = review.document();
        let supported = if file.layer == Layer::FallProtection {
            fall_shapes::system(doc)?
                .and_then(|id| doc.objects.get(id))
                .is_some_and(|s| s.list::<sb_havok::Record>("bodyCinfos").is_ok())
        } else {
            shapes::template_body(&doc.objects)?.is_some()
        };
        if !supported {
            return Err(AppError::refused(format!("Cannot overwrite unsupported collision in {}", file.name)));
        }
        originals.insert(file.name.clone(), review);
    }
    cx.check()?;
    cx.edit(|p| {
        spec.verify(p)?;
        let token = p.new_id();
        let summary = CreatePreview {
            token,
            model: spec.model.clone(),
            files: spec.files.clone(),
            overwrite: spec.overwrite,
            parts: spec.placed.len(),
            vertices: mesh.vertices.len(),
            before: mesh.before,
            triangles: mesh.triangles.len(),
        };
        let target = spec.target;
        let plan = Draft { token, target, spec, mesh, originals };
        p.parts.get_or_default::<Drafts>().plans.insert(target.view, Arc::new(plan));
        Ok(summary)
    })
}

#[derive(Deserialize, TS)]
struct Thumbnail {
    view: u32,
    token: u32,
}

fn thumbnail(cx: TaskContext, args: Thumbnail) -> Result<Bytes> {
    let draft = cx.read(|p| Draft::current(p, args.view, args.token))?;
    let indices: Vec<_> = draft.mesh.triangles.iter().flatten().map(|&i| i as u32).collect();
    let picture = sb_render::preview::mesh(&cx, &draft.mesh.vertices, &indices, [116, 184, 226, 255], 320)?;
    picture.png().map(Bytes)
}
