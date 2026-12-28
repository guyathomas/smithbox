//! The files of maps that are drawn: which they are, and their loads, which the viewports of a project share. C#:
//! `MapResourceHandler`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use ed_material::bank::MaterialBank;
use ed_preview::composition::{is_composite, COMPOSITE_MODEL};
use parking_lot::Mutex;
use sb_contract::{ProjectType, Result, TaskContext};
use sb_havok::HavokDocument;
use sb_project::locators::{asset_map_id, textures, ResourceDescriptor};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_render::collision::{CollisionLoader, CollisionResource, NavmeshResource};
use sb_render::flver_model::{ModelLoader, ModelResource};
use sb_render::resources::{Kind, Kinds, Load, LoadOptions, LoadSettings, Loaders, Names, Pool, Resources};
use sb_render::textures::TextureResource;
use sb_render::viewport_host::Card;
use sb_settings::{Localization, MapEditorSettings, Settings};

use super::drawn::{file_stem, Drawn, Shape};
use super::dress::DressFiles;
use super::light_files::{LightFiles, SharedLight};
use super::picture::MapPicture;
use crate::companion_banks::{prefab_members, PrefabMember};
use crate::dressing::fog::texture_binder;

/// What the viewports of a project draw from
pub(super) struct MapResources {
    pub resources: Arc<Resources>,
    pub card: Arc<Card>,
    pub texts: Arc<Localization>,
    models: Arc<ModelLoader>,
    collision: Arc<CollisionLoader>,
    prefabs: Mutex<HashMap<String, Arc<[PrefabMember]>>>,
    /// The document that a collision resource was made of last, if that isn't its file
    edited: Mutex<HashMap<String, Arc<HavokDocument>>>,
    pub dressing: Arc<DressFiles>,
    pub light: Arc<LightFiles>,
}

impl MapResources {
    pub fn new(cx: &TaskContext, card: Arc<Card>) -> Result<Self> {
        let (project, light) =
            cx.read(|project| Ok((project.parts.get::<ProjectModel>()?.clone(), SharedLight::of(project)?)))?;
        let (id, settings) = (cx.project()?, cx.shared().get::<Settings>());
        let host = Arc::downgrade(cx.host());
        // As it is while a model is loaded, so that it is drawn with what was edited in the Material Editor
        let definition = move |name: &str| {
            let host = host.upgrade()?;
            let found = host.read_project(id, |project| Ok(project.parts.get::<MaterialBank>()?.definition(name)));
            found.ok()?.map(Arc::new)
        };
        let models = Arc::new(ModelLoader::new(card.resources.clone(), settings.viewport.clone(), definition));
        let collision = Arc::new(CollisionLoader::new(card.resources.clone(), settings.viewport.clone()));
        let load = models.clone();
        let loaders = collision.add_to(Loaders::default().with(move |data, context| load.load(data, context)));
        let texts: Arc<Localization> = cx.shared().get();
        let options = load_settings(&settings, project.descriptor.project_type, &texts);
        let tables = card.resources.textures.clone();
        let resources = Arc::new(Resources::new(project, card.gpu.clone(), tables, loaders, options)?);
        Ok(Self {
            resources,
            card,
            texts,
            models,
            collision,
            prefabs: Mutex::default(),
            edited: Mutex::default(),
            dressing: Arc::new(DressFiles::new(light.gparams.clone())),
            light,
        })
    }

    /// For what is loaded from now on
    pub fn set_settings(&self, settings: &Settings) {
        self.models.set_settings(settings.viewport.clone());
        self.collision.set_settings(settings.viewport.clone());
        self.resources.set_settings(load_settings(settings, self.game(), &self.texts));
    }

    fn game(&self) -> ProjectType {
        self.resources.default_pool().project().descriptor.project_type
    }

    /// The parts of a prefab, which are read once
    pub fn prefab(&self, project: &ProjectModel, settings: &Settings, asset: &str) -> Arc<[PrefabMember]> {
        let mut prefabs = self.prefabs.lock();
        let read = || {
            prefab_members(project, settings, asset).unwrap_or_else(|error| {
                tracing::error!("{asset}: {error}");
                Arc::default()
            })
        };
        prefabs.entry(asset.to_owned()).or_insert_with(read).clone()
    }

    /// Shows collision as it is in the editor. Call it when something was edited, and again when collision was loaded.
    pub fn show_edits(&self, maps: &[MapPicture]) {
        let mut edited = self.edited.lock();
        for map in maps {
            let documents: HashMap<_, _> = map.collision.iter().map(|file| (&file.stem, file)).collect();
            for (_, drawn) in &map.objects {
                let Shape::Collision { layers } = &drawn.shape else { continue };
                for name in layers.iter().map(ResourceDescriptor::name) {
                    let Some(file) = documents.get(&file_stem(&name)) else { continue };
                    let Some(document) = &file.document else { continue };
                    let last = edited.get(&name);
                    if last.map_or(!file.is_edited, |last| Arc::ptr_eq(last, document)) {
                        continue;
                    }
                    let handle = self.resources.default_pool().find::<CollisionResource>(&name);
                    // It is shown when it has been loaded
                    if !handle.is_loaded() {
                        continue;
                    }
                    if let Err(error) = self.collision.show_edited(&handle, HavokDocument::clone(document)) {
                        tracing::error!("{name}: {error}");
                    }
                    edited.insert(name, document.clone());
                }
            }
        }
    }

    /// Loads the files of objects that aren't there yet, and then the textures that their models use. `then` is called on another
    /// thread when the models are there, before their textures.
    pub fn load(
        self: &Arc<Self>,
        settings: &Arc<Settings>,
        title: &str,
        map: &str,
        objects: &[&Drawn],
        then: impl FnOnce() + Send + 'static,
    ) {
        let mut lists: BTreeMap<Class, Vec<ResourceDescriptor>> = BTreeMap::new();
        let mut listed = HashSet::new();
        for (class, asset) in objects.iter().flat_map(|drawn| assets(drawn)) {
            if class.is_loaded(&settings.map_editor) && listed.insert((class, asset.name())) {
                lists.entry(class).or_default().push(asset);
            }
        }
        let has_composite = objects.iter().any(|drawn| matches!(drawn.shape, Shape::Composite { .. }));
        // The textures of fog are in the binders of assets
        let fog = objects.iter().filter_map(|drawn| drawn.dress.fog.as_ref());
        let textures =
            fog.flat_map(|fog| [&fog.height_map, &fog.color_map]).flatten().filter_map(|name| texture_binder(name));
        let more = textures.chain(has_composite.then(|| COMPOSITE_MODEL.to_owned())).collect();
        self.load_lists(settings, title, map, lists, more, then);
    }

    /// Loads the models of grass, whatever else is loaded
    pub fn load_grass(self: &Arc<Self>, settings: &Arc<Settings>, map: &str, models: Vec<ResourceDescriptor>) {
        self.load_lists(settings, map, map, BTreeMap::from([(Class::Object, models)]), Vec::new(), || {});
    }

    /// `more` names what only its textures are loaded of
    fn load_lists(
        self: &Arc<Self>,
        settings: &Arc<Settings>,
        title: &str,
        map: &str,
        lists: BTreeMap<Class, Vec<ResourceDescriptor>>,
        more: Vec<String>,
        then: impl FnOnce() + Send + 'static,
    ) {
        if !settings.viewport.Viewport_Enable_Rendering {
            return then();
        }
        let session = self.resources.session(title);
        let texts = &self.texts;
        let jobs: Vec<_> =
            lists.into_iter().map(|(class, assets)| (class, texts.get(class.job(self.game())), assets)).collect();
        jobs.iter().for_each(|(_, job, _)| self.resources.reserve(job));
        let load = Load::all(jobs.iter().map(|(class, job, assets)| {
            let load = class.load(&self.resources, job, assets);
            self.resources.mark_requested(job);
            load
        }));
        let (all, settings) = (self.clone(), settings.clone());
        let models: Vec<String> = jobs
            .iter()
            .filter(|(class, ..)| matches!(class, Class::Character | Class::Object))
            .flat_map(|(_, _, assets)| assets.iter().filter_map(|asset| asset.asset_name.clone()))
            .chain(more)
            .collect();
        let map = map.to_owned();
        load.when_finished(move || {
            then();
            all.load_textures(&settings, &map, &models).when_finished({
                let resources = all.resources.clone();
                move || resources.load_missing_textures().when_finished(move || drop(session))
            });
        });
    }

    /// Only the textures that something has asked for: about half of what is in the files isn't used by the models of the map
    pub fn load_textures(&self, settings: &Settings, map: &str, models: &[String]) -> Load {
        if !settings.viewport.Viewport_Enable_Texturing {
            return Load::finished();
        }
        let pool = self.resources.default_pool();
        let wanted = Names::from_iter(pool.requested::<TextureResource>());
        let lists = texture_files(&settings.map_editor, pool.project(), map, models);
        let jobs: Vec<_> =
            lists.into_iter().map(|(class, files)| (class, self.texts.get(class.job(self.game())), files)).collect();
        jobs.iter().for_each(|(_, job, _)| self.resources.reserve(job));
        Load::all(jobs.into_iter().map(|(class, job, files)| {
            let options = LoadOptions {
                kinds: Kinds::of(Kind::Texture),
                only: (class != TextureClass::Other).then(|| wanted.clone()),
                job: Some(job.to_owned()),
                ..Default::default()
            };
            let load = pool.load_containers(files, &options);
            self.resources.mark_requested(job);
            load
        }))
    }
}

fn load_settings(settings: &Settings, game: ProjectType, texts: &Localization) -> LoadSettings {
    LoadSettings::of(settings, game, texts.get("REND_Job_Additional_Textures"))
}

/// What is loaded together
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Class {
    MapPiece,
    Character,
    Object,
    Collision,
    ConnectCollision,
    Navmesh,
}

impl Class {
    fn is_loaded(self, settings: &MapEditorSettings) -> bool {
        match self {
            Self::MapPiece => settings.MapEditor_ModelLoad_MapPieces,
            Self::Character => settings.MapEditor_ModelLoad_Characters,
            Self::Object => settings.MapEditor_ModelLoad_Objects,
            Self::Collision | Self::ConnectCollision => settings.MapEditor_ModelLoad_Collisions,
            Self::Navmesh => settings.MapEditor_ModelLoad_Navmeshes,
        }
    }

    fn job(self, game: ProjectType) -> &'static str {
        match self {
            Self::MapPiece => "MAP_ResourceManager_Map_Piece_Models",
            Self::Character => "MAP_ResourceManager_Character_Models",
            Self::Object if has_assets(game) => "MAP_ResourceManager_Asset_Models",
            Self::Object => "MAP_ResourceManager_Object_Models",
            Self::Collision => "MAP_ResourceManager_Collision_Models",
            Self::ConnectCollision => "MAP_ResourceManager_Connect_Collision_Models",
            Self::Navmesh => "MAP_ResourceManager_Navmesh_Models",
        }
    }

    fn load(self, resources: &Resources, job: &str, assets: &[ResourceDescriptor]) -> Load {
        // The files of models can have textures too
        let kinds = match self {
            Self::MapPiece | Self::Character | Self::Object => Kinds::of(Kind::Model) | Kinds::of(Kind::Texture),
            Self::Collision | Self::ConnectCollision => Kinds::of(Kind::Collision),
            Self::Navmesh => Kinds::of(Kind::Navmesh),
        };
        let options = LoadOptions {
            kinds,
            job: Some(job.to_owned()),
            connect_collision: self == Self::ConnectCollision,
            ..Default::default()
        };
        let pool = match self {
            Self::ConnectCollision => resources.connect_collision_pool(),
            _ => resources.default_pool(),
        };
        let is_there = |asset: &&ResourceDescriptor| self.is_there(pool, &asset.name());
        // An archive of collision has that of the whole map, and binders of objects can also have cloth and animations
        let only_listed = matches!(self, Self::Collision | Self::ConnectCollision);
        pool.load_assets(assets.iter().filter(|asset| !is_there(asset)), &options, only_listed)
    }

    fn is_there(self, pool: &Pool, name: &str) -> bool {
        match self {
            Self::MapPiece | Self::Character | Self::Object => pool.find::<ModelResource>(name).is_loaded(),
            Self::Collision | Self::ConnectCollision => pool.find::<CollisionResource>(name).is_loaded(),
            Self::Navmesh => pool.find::<NavmeshResource>(name).is_loaded(),
        }
    }
}

/// The files that an object is drawn from. Characters that are put together load theirs themselves.
fn assets(drawn: &Drawn) -> Vec<(Class, ResourceDescriptor)> {
    use sb_viewport::ObjectKind;

    match &drawn.shape {
        Shape::Marker(_) | Shape::Composite { .. } => Vec::new(),
        Shape::Model { asset, collision, .. } => {
            let class = match drawn.kind {
                ObjectKind::MapPiece => Class::MapPiece,
                ObjectKind::Asset => Class::Object,
                _ => Class::Character,
            };
            let collision = collision.iter().map(|asset| (Class::Collision, asset.clone()));
            std::iter::once((class, asset.clone())).chain(collision).collect()
        }
        Shape::Prefab { members, .. } => {
            let models = members.iter().filter_map(|member| Some((Class::Object, member.model.clone()?)));
            let collision = members.iter().filter_map(|member| Some((Class::Collision, member.collision.clone()?)));
            models.chain(collision).collect()
        }
        Shape::Collision { layers } => layers.iter().map(|asset| (Class::Collision, asset.clone())).collect(),
        Shape::ConnectCollision(asset) => vec![(Class::ConnectCollision, asset.clone())],
        Shape::Navmesh(asset) => vec![(Class::Navmesh, asset.clone())],
    }
}

fn has_assets(game: ProjectType) -> bool {
    use ProjectType::{AC6, DB, DB_NT, ER, NR};
    matches!(game, ER | AC6 | NR | DB_NT | DB)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextureClass {
    Map,
    Character,
    Object,
    Other,
}

impl TextureClass {
    fn job(self, game: ProjectType) -> &'static str {
        match self {
            Self::Map => "MAP_ResourceManager_Map_Textures",
            Self::Character => "MAP_ResourceManager_Character_Textures",
            Self::Object if has_assets(game) => "MAP_ResourceManager_Asset_Textures",
            Self::Object => "MAP_ResourceManager_Object_Textures",
            Self::Other => "MAP_ResourceManager_Miscellaneous_Textures",
        }
    }
}

/// The files that the textures of a map are in (`SetupTextureLoadLists`). `models` are its characters, objects and assets.
fn texture_files(
    settings: &MapEditorSettings,
    project: &ProjectModel,
    map: &str,
    models: &[String],
) -> Vec<(TextureClass, Vec<VfsPath>)> {
    use ProjectType::{AC6, BB, DB, DB_NT, DES, DS3, ER, NR, SDT};

    let game = project.descriptor.project_type;
    let (mut characters, mut objects, mut others) = (Vec::new(), Vec::new(), Vec::new());
    for model in models {
        match model.get(..1).map(|start| start.to_ascii_lowercase()).as_deref() {
            Some("c") => {
                characters.push(textures::character_textures(project, model));
                if settings.MapEditor_Enable_Character_Composition && is_composite(model) {
                    let common = textures::common_textures("common_body");
                    let is_there = |file: VfsPath| project.files.fs().exists(&file);
                    characters.extend(common.container(project).is_some_and(is_there).then_some(common));
                }
            }
            Some("o") => objects.push(textures::object_textures(model)),
            Some("a") => objects.push(textures::asset_textures(model)),
            _ => {}
        }
    }
    match game {
        ER | AC6 | NR | DB_NT | DB => others.push(textures::common_textures("common_body")),
        DES => others.extend(textures::des_common_textures()),
        _ => {}
    }
    if matches!(game, AC6 | ER | SDT | DS3 | BB | NR | DB_NT | DB) {
        others.push(textures::system_textures());
    }
    let files = |is_wanted: bool, textures: Vec<ResourceDescriptor>| -> Vec<VfsPath> {
        let textures = textures.iter().filter(|_| is_wanted);
        let mut seen = HashSet::new();
        textures.filter_map(|textures| textures.container(project)).filter(|file| seen.insert(file.clone())).collect()
    };
    let folder = asset_map_id(project, map);
    let map = textures::map_textures(project, folder.as_deref().unwrap_or(map));
    let mut lists = vec![
        (TextureClass::Map, files(settings.MapEditor_TextureLoad_MapPieces, map)),
        (TextureClass::Character, files(settings.MapEditor_TextureLoad_Characters, characters)),
        (TextureClass::Object, files(settings.MapEditor_TextureLoad_Objects, objects)),
        (TextureClass::Other, files(settings.MapEditor_TextureLoad_Misc, others)),
    ];
    lists.retain(|(_, files)| !files.is_empty());
    lists
}
