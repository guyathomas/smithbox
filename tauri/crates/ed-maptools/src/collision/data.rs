//! A brush operates on the file, while picking operates on a placement. A shared
//! model can have many placements, even when its vertices must move only once.

use ed_map::{
    entities::{Places, Role},
    havok_banks::{read_files, visible_layers, HavokFiles, Layer},
    scene,
    session::{EntityKind, FileKind, MapSession, MapViews, OpenMap},
};
use sb_collision::{mesh::CollisionBody, naming::Naming, world::reader::normalize_name};
use sb_contract::{AppError, DocId, Project, ProjectType, Result, TaskContext};
use sb_edit::Edit;
use sb_fields::Value;
use sb_havok::HavokDocument;
use sb_hkgeom::collision::bodies;
use sb_io::Matrix4x4;
use sb_project::{
    locators::{asset_map_id, models},
    project_model::{containers_game, ProjectModel},
};
use sb_settings::{settings::HavokCollisionType, Localization, Settings};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub fn stale() -> AppError {
    AppError::refused("The collision or its placement changed. Refresh the Collision Editor and try again.")
}

pub fn supported(game: ProjectType) -> bool {
    use ProjectType::*;
    matches!(game, ER | NR | AC6 | DB_NT | DS3 | SDT | BB | DES | DS1 | DS1R | DS2 | DS2S)
}

pub fn hkp(game: ProjectType) -> bool {
    use ProjectType::*;
    matches!(game, DES | DS1 | DS1R | DS2 | DS2S)
}

pub fn check(project: &Project) -> Result<ProjectType> {
    let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
    if !supported(game) {
        return Err(AppError::unsupported(
            project.shared.get::<Localization>().get("MAP_CollisionEditor_Unsupported_Game"),
        ));
    }
    let settings = project.shared.get::<Settings>();
    if !settings.map_editor.MapEditor_ModelLoad_Collisions || settings.map_editor.MapEditor_SkipHavokLoad {
        return Err(AppError::refused(
            project.shared.get::<Localization>().get("MAP_CollisionEditor_Collision_Not_Loaded"),
        ));
    }
    Ok(game)
}

/// Even an undo is a change. The Arc check below allows pending edits to survive
/// the map being moved, as long as they still refer to the very same HKX.
#[derive(Clone, PartialEq)]
pub struct Stamp {
    pub view: u32,
    instance: u32,
    pub game: ProjectType,
    pub layers: Vec<Layer>,
    pub maps: Vec<Map>,
}

#[derive(Clone, PartialEq)]
pub struct Map {
    pub id: DocId,
    pub name: String,
    changes: u64,
    versions: Vec<(DocId, Option<u32>)>,
}

impl Stamp {
    pub fn read(project: &Project, view: u32) -> Result<Self> {
        let game = check(project)?;
        let instance = project.parts.get::<MapViews>()?.get(view)?.instance();
        let layers = visible_layers(project)?;
        let maps = project
            .parts
            .get::<MapSession>()?
            .maps()
            .iter()
            .filter(|m| m.view() == view)
            .map(|map| Map {
                id: map.id(),
                name: map.name().to_owned(),
                changes: map.changes(),
                versions: map
                    .files()
                    .iter()
                    .filter(|f| f.kind == FileKind::Collision)
                    .map(|f| (f.doc, project.documents().version(f.doc)))
                    .collect(),
            })
            .collect();
        Ok(Self { view, instance, game, layers, maps })
    }
    pub fn verify(&self, project: &Project) -> Result<()> {
        if *self != Self::read(project, self.view)? {
            return Err(stale());
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct File {
    pub map: DocId,
    pub name: String,
    pub model: String,
    pub layer: Layer,
    pub source: Arc<HavokDocument>,
    pub bodies: Vec<Arc<CollisionBody>>,
}

impl File {
    pub fn dirty(&self) -> bool {
        self.bodies.iter().any(|b| b.is_edited())
    }

    fn decode(map: DocId, name: String, model: String, layer: Layer, source: Arc<HavokDocument>) -> Result<Self> {
        let mut decoded = Vec::new();
        for body in bodies(&source.objects)? {
            if let Some(mesh) = CollisionBody::decode(&source.objects, &body)? {
                decoded.push(Arc::new(mesh));
            }
        }
        if decoded.is_empty() {
            return Err(AppError::unsupported(format!("{name} has no editable mesh")));
        }
        Ok(Self { map, name, model, layer, source, bodies: decoded })
    }

    pub fn verify(&self, project: &Project) -> Result<()> {
        let current = project.parts.get::<HavokFiles>()?.document(self.map, FileKind::Collision, &self.name);
        if !current.is_some_and(|d| Arc::ptr_eq(d, &self.source)) {
            return Err(stale());
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct Piece {
    pub object: u32,
    pub name: String,
    pub world: Matrix4x4,
    pub file: usize,
    pub visible: bool,
}

#[derive(Clone)]
pub struct Work {
    pub stamp: Stamp,
    pub files: Vec<File>,
    pub pieces: Vec<Piece>,
    pub warnings: Vec<String>,
}

struct Placement {
    object: u32,
    name: String,
    model: String,
    world: Matrix4x4,
    file: String,
    layer: Layer,
    visible: bool,
}

/// In the older games several maps can use one area's files. Prefer the
/// viewport's resource name, then a locally named file created for this map.
pub fn resolve<'a>(
    project: &ProjectModel,
    naming: Naming,
    map: &str,
    model: &str,
    layer: Layer,
    names: &HashMap<String, &'a str>,
) -> Option<&'a str> {
    let kind = match layer {
        Layer::High => HavokCollisionType::High,
        Layer::Low => HavokCollisionType::Low,
        Layer::FallProtection => HavokCollisionType::FallProtection,
    };
    let name = asset_map_id(project, map).and_then(|area| {
        let asset = models::map_asset_name(project, &area, model)?;
        models::map_collision(project, &area, &asset, kind).map(|r| r.name())
    });
    if let Some(file) = name.and_then(|n| names.get(&normalize_name(&n))) {
        if Layer::of(file) == Some(layer) {
            return Some(file);
        }
    }
    let id = naming.id_from_model(model)?;
    let local = naming.file_name(&layer.letter().to_string(), map, &id).ok()?;
    names.get(&normalize_name(&local)).copied()
}

fn placements(
    project: &Project,
    map: &OpenMap,
    naming: Naming,
    layers: &[Layer],
    hidden: &HashSet<u32>,
) -> Result<Vec<Placement>> {
    let places = Places::of(project, map);
    let game = project.parts.get::<ProjectModel>()?;
    let mut placements = Vec::new();
    let names: HashMap<_, _> = project
        .parts
        .get::<HavokFiles>()?
        .of(map.id(), FileKind::Collision)
        .map(|file| (normalize_name(file.name()), file.name()))
        .collect();
    for (object, entity) in map.of_kind(EntityKind::Part) {
        if entity.role() != Some(Role::Collision) {
            continue;
        }
        let Ok(Value::String(model)) = map.value(object, "ModelName") else { continue };
        let Ok(world) = places.world_matrix(object) else { continue };
        for &layer in layers {
            let Some(name) = resolve(game, naming, map.name(), &model, layer, &names) else { continue };
            placements.push(Placement {
                object,
                name: map.name_of(object).into_owned(),
                model: model.clone(),
                world,
                file: name.to_owned(),
                layer,
                visible: !hidden.contains(&object),
            });
        }
    }
    Ok(placements)
}

impl Work {
    pub fn read(cx: &TaskContext, stamp: Stamp, layers: &[Layer], before: Option<&Self>) -> Result<Self> {
        let game = stamp.game;
        let naming = Naming::new(containers_game(game)?);
        let mut work = Self { stamp, pieces: vec![], files: vec![], warnings: vec![] };
        let mut keep = HashMap::new();
        if let Some(previous) = before {
            for file in &previous.files {
                keep.insert((file.map, file.name.clone()), file);
            }
        }
        for opened in &work.stamp.maps {
            cx.check()?;
            let map = opened.id;
            let wanted = cx.read(|project| {
                let source = project.parts.get::<MapSession>()?.map(map)?;
                let ids = source
                    .of_kind(EntityKind::Part)
                    .filter_map(|(id, e)| (e.role() == Some(Role::Collision)).then_some(id))
                    .collect::<Vec<_>>();
                let hidden = hidden(project, work.stamp.view, &ids);
                placements(project, source, naming, layers, &hidden)
            })?;
            let names: Vec<_> = wanted.iter().map(|p| p.file.clone()).collect();
            if names.is_empty() {
                continue;
            }
            let docs: HashMap<_, _> = read_files(cx, map, FileKind::Collision, Some(&names))?.into_iter().collect();
            let mut indices = HashMap::new();
            let mut skipped = HashSet::new();
            for place in wanted {
                if skipped.contains(&place.file) {
                    continue;
                }
                let file = if let Some(&index) = indices.get(&place.file) {
                    index
                } else {
                    cx.check()?;
                    let Some(doc) = docs.get(&place.file) else {
                        work.warnings.push(format!("Could not read {}", place.file));
                        skipped.insert(place.file);
                        continue;
                    };
                    let existing = keep.remove(&(map, place.file.clone()));
                    if existing.is_some_and(|f| !Arc::ptr_eq(doc, &f.source) && f.dirty()) {
                        return Err(stale());
                    }
                    let loaded = match existing.filter(|f| Arc::ptr_eq(doc, &f.source)) {
                        Some(file) => file.clone(),
                        None => match File::decode(map, place.file.clone(), place.model, place.layer, doc.clone()) {
                            Ok(file) => file,
                            Err(err) => {
                                work.warnings.push(format!("{}: {}", place.file, err.message));
                                skipped.insert(place.file);
                                continue;
                            }
                        },
                    };
                    let index = work.files.len();
                    indices.insert(place.file, index);
                    work.files.push(loaded);
                    index
                };
                work.pieces.push(Piece {
                    file,
                    object: place.object,
                    name: place.name,
                    world: place.world,
                    visible: place.visible,
                });
            }
        }
        for file in keep.into_values().filter(|f| f.dirty()) {
            cx.read(|project| file.verify(project))?;
            work.files.push(file.clone());
        }
        cx.read(|project| work.stamp.verify(project))?;
        Ok(work)
    }

    pub fn dirty(&self) -> bool {
        self.files.iter().any(File::dirty)
    }

    /// Preserve uncommitted files and every instance that previews them,
    /// without pinning untouched decoded shapes in a hidden tool.
    pub fn keep_staged(&mut self) {
        let mut index = vec![None; self.files.len()];
        let mut next = 0;
        for (i, file) in self.files.iter().enumerate() {
            if file.dirty() {
                index[i] = Some(next);
                next += 1;
            }
        }
        self.files.retain(File::dirty);
        self.pieces.retain_mut(|piece| {
            let Some(new) = index[piece.file] else { return false };
            piece.file = new;
            true
        });
        self.warnings.clear();
    }

    pub fn visibility_changed(&self, project: &Project) -> bool {
        let ids: Vec<_> = self.pieces.iter().map(|p| p.object).collect();
        let hidden = hidden(project, self.stamp.view, &ids);
        self.pieces.iter().any(|p| p.visible == hidden.contains(&p.object))
    }
}

fn hidden(project: &Project, view: u32, ids: &[u32]) -> HashSet<u32> {
    let Ok(visible) = scene::tool_visible(project, view, ids) else { return HashSet::new() };
    let visible: HashSet<_> = visible.into_iter().collect();
    ids.iter().copied().filter(|i| !visible.contains(i)).collect()
}
