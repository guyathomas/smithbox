use ed_map::{
    entities::{Places, Role},
    havok_banks::HavokFiles,
    session::{EntityKind, FileKind, MapSession, MapViews, OpenMap},
};
use sb_collision::world::reader::{is_player_hit_filter, normalize_name};
use sb_containers::ReadOptions;
use sb_contract::{AppError, DocId, Project, ProjectType, Result};
use sb_edit::Edit;
use sb_fields::Value;
use sb_havok::HavokDocument;
use sb_io::Matrix4x4;
use sb_maps::read::read_options;
use sb_project::project_model::ProjectModel;
use sb_settings::{settings::HavokCollisionType, Settings};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Options {
    pub game: ProjectType,
    pub read: ReadOptions,
    pub layer: HavokCollisionType,
    pub assets: bool,
    pub dummies: bool,
    pub fall: bool,
}

impl Options {
    fn of(project: &Project) -> Result<Self> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        if matches!(game, ProjectType::Undefined | ProjectType::DB) {
            return Err(AppError::unsupported("First person is unavailable for this game"));
        }
        let settings = project.shared.get::<Settings>();
        let map = &settings.map_editor;
        if !map.MapEditor_ModelLoad_Collisions {
            return Err(AppError::refused("Enable collision loading in the Map Editor"));
        }
        let high = map.MapEditor_FirstPerson_Layer == HavokCollisionType::High;
        Ok(Self {
            game,
            read: read_options(game, &settings),
            layer: if high { HavokCollisionType::High } else { HavokCollisionType::Low },
            assets: map.MapEditor_FirstPerson_Assets,
            dummies: map.MapEditor_FirstPerson_Dummy_Assets,
            fall: map.MapEditor_FirstPerson_Fall_Protection,
        })
    }
}

#[derive(PartialEq)]
pub(super) struct Stamp {
    pub options: Options,
    pub maps: Vec<Map>,
}

#[derive(PartialEq)]
pub(super) struct Map {
    id: DocId,
    changes: u64,
    archives: Vec<(DocId, Option<u32>)>,
}

impl Map {
    fn versions<'a>(project: &'a Project, map: &'a OpenMap) -> impl Iterator<Item = (DocId, Option<u32>)> + 'a {
        map.files()
            .iter()
            .filter(|f| f.kind == FileKind::Collision)
            .map(|f| (f.doc, project.documents().version(f.doc)))
    }
}

impl Stamp {
    pub fn of(project: &Project, view: u32) -> Result<Self> {
        Self::with(project, view, Options::of(project)?)
    }

    pub fn ground(project: &Project, view: u32, targets: &HashSet<DocId>) -> Result<Self> {
        let game = project.parts.get::<ProjectModel>()?.descriptor.project_type;
        let settings = project.shared.get::<Settings>();
        let options = Options {
            game,
            read: read_options(game, &settings),
            layer: HavokCollisionType::High,
            assets: false,
            dummies: false,
            fall: false,
        };
        let mut stamp = Self::with(project, view, options)?;
        stamp.maps.retain(|m| targets.contains(&m.id));
        Ok(stamp)
    }

    fn with(project: &Project, view: u32, options: Options) -> Result<Self> {
        project.parts.get::<MapViews>()?.get(view)?;
        let maps = project
            .parts
            .get::<MapSession>()?
            .maps()
            .iter()
            .filter(|map| map.view() == view)
            .map(|map| Map { id: map.id(), changes: map.changes(), archives: Map::versions(project, map).collect() })
            .collect::<Vec<_>>();
        if maps.is_empty() {
            return Err(AppError::refused("Load a map in this view before building collision"));
        }
        Ok(Self { options, maps })
    }

    pub fn same_reader(&self, other: &Self) -> bool {
        self.options.game == other.options.game && self.options.read == other.options.read
    }

    pub fn matches(&self, project: &Project, view: u32) -> bool {
        if Options::of(project).ok() != Some(self.options) {
            return false;
        }
        let Ok(session) = project.parts.get::<MapSession>() else { return false };
        let mut maps = session.maps().iter().filter(|map| map.view() == view);
        for saved in &self.maps {
            let Some(map) = maps.next() else { return false };
            if saved.id != map.id()
                || saved.changes != map.changes()
                || !Map::versions(project, map).eq(saved.archives.iter().copied())
            {
                return false;
            }
        }
        maps.next().is_none()
    }
}

pub(super) struct Snapshot {
    pub model: ProjectModel,
    pub stamp: Stamp,
    pub maps: Vec<Sources>,
}

pub(super) struct Sources {
    pub id: DocId,
    pub name: String,
    pub documents: HashMap<String, Arc<HavokDocument>>,
    pub removed: HashSet<String>,
    pub objects: Arc<Objects>,
}

impl Snapshot {
    pub fn capture(project: &Project, stamp: Stamp) -> Result<Self> {
        let model = project.parts.get::<ProjectModel>()?.clone();
        let session = project.parts.get::<MapSession>()?;
        let bank = project.parts.get::<HavokFiles>()?;
        let mut maps = Vec::with_capacity(stamp.maps.len());
        for saved in &stamp.maps {
            let id = saved.id;
            let map = session.map(id)?;
            let mut documents = HashMap::new();
            for file in bank.of(id, FileKind::Collision) {
                if let Some(doc) = file.document() {
                    documents.entry(normalize_name(file.name())).or_insert_with(|| doc.clone());
                }
            }
            let removed = bank.removed_names(id, FileKind::Collision).map(normalize_name).collect();
            let objects = map.derived(|m| Objects::of(project, m, stamp.options.game.folder()));
            maps.push(Sources { id, name: map.name().to_owned(), documents, removed, objects });
        }
        Ok(Self { model, stamp, maps })
    }
}

pub(super) struct Part {
    pub id: u32,
    pub name: String,
    pub role: Role,
    pub model: String,
    pub world: Matrix4x4,
}

#[derive(Default)]
pub(super) struct Objects {
    pub parts: Vec<Part>,
    pub filtered: usize,
}

impl Objects {
    fn of(project: &Project, map: &OpenMap, game: &str) -> Self {
        let places = Places::of(project, map);
        let mut objects = Self::default();
        for (id, entity) in map.of_kind(EntityKind::Part) {
            let Some(role @ (Role::Asset | Role::DummyAsset | Role::PrefabAsset | Role::Collision)) = entity.role()
            else {
                continue;
            };
            let Ok(Value::String(model)) = map.value(id, "ModelName") else { continue };
            if model.is_empty() || role == Role::Collision && model.len() < 2 {
                continue;
            }
            if role == Role::Collision {
                let hit =
                    map.value(id, "HitFilterID").ok().and_then(|v| v.as_integer()).and_then(|i| i32::try_from(i).ok());
                if hit.is_some_and(|i| !is_player_hit_filter(game, i)) {
                    objects.filtered += 1;
                    continue;
                }
            }
            let Ok(world) = places.world_matrix(id) else { continue };
            let name = entity.entry().map_or_else(|| map.name_of(id).into_owned(), |e| e.name().to_owned());
            objects.parts.push(Part { id, name, role, model, world });
        }
        objects
    }
}
