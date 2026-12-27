//! Which files a model takes its textures from, and the loads that the viewports of a project share (`ModelUniverse.cs`)

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

use ed_material::bank::MaterialBank;
use parking_lot::Mutex;
use sb_assets::flver::flver2::Flver2;
use sb_containers::DcxType;
use sb_contract::{ProjectType, Result, TaskContext};
use sb_project::locators::{textures, ResourceDescriptor};
use sb_project::project_model::ProjectModel;
use sb_project::vfs::VfsPath;
use sb_render::collision::CollisionLoader;
use sb_render::flver_model::{ModelLoader, ModelResource};
use sb_render::resources::{Handle, Kind, Kinds, Load, LoadOptions, LoadSettings, Loaders, Pool, Resources};
use sb_render::viewport_host::Card;
use sb_settings::{Localization, Settings};

use super::picture::Picture;
use crate::model_core::{flver0, ModelContainer};

/// What the viewports of a project draw from
pub(super) struct ModelResources {
    pub resources: Arc<Resources>,
    pub card: Arc<Card>,
    pub texts: Arc<Localization>,
    models: Arc<ModelLoader>,
    collision: Arc<CollisionLoader>,
}

impl ModelResources {
    pub fn new(cx: &TaskContext, card: Arc<Card>) -> Result<Self> {
        let project = cx.read(|project| project.parts.get::<ProjectModel>().cloned())?;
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
        let options =
            load_settings(&settings, project.descriptor.project_type, cx.shared().get::<Localization>().as_ref());
        let tables = card.resources.textures.clone();
        let resources = Arc::new(Resources::new(project, card.gpu.clone(), tables, loaders, options)?);
        Ok(Self { resources, card, texts: cx.shared().get(), models, collision })
    }

    /// For what is loaded from now on
    pub fn set_settings(&self, settings: &Settings) {
        self.models.set_settings(settings.viewport.clone());
        self.collision.set_settings(settings.viewport.clone());
        let game = self.resources.default_pool().project().descriptor.project_type;
        self.resources.set_settings(load_settings(settings, game, &self.texts));
    }
}

fn load_settings(settings: &Settings, game: ProjectType, texts: &Localization) -> LoadSettings {
    LoadSettings::of(settings, game, texts.get("REND_Job_Additional_Textures"))
}

/// What a model is, by the start of its name. It says which settings are for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    MapPiece,
    Character,
    Object,
    Asset,
    Part,
}

impl Class {
    fn of(name: &str, game: ProjectType) -> Option<Self> {
        let name = name.to_lowercase();
        let starts = |all: &[&str]| all.iter().any(|start| name.starts_with(start));
        Some(match () {
            () if starts(&["am", "lg", "bd", "hd", "wp"]) => Self::Part,
            () if game == ProjectType::DES && starts(&["hr", "as", "fc"]) => Self::Part,
            () if starts(&["aeg"]) => Self::Asset,
            () if starts(&["m"]) => Self::MapPiece,
            () if starts(&["c"]) => Self::Character,
            () if starts(&["o"]) => Self::Object,
            () => return None,
        })
    }
}

/// Whether the user wants to see models like this one. Those whose name says nothing are always shown.
pub(super) fn is_drawn(settings: &Settings, name: &str, game: ProjectType) -> bool {
    let editor = &settings.model_editor;
    match Class::of(name, game) {
        Some(Class::MapPiece) => editor.ModelEditor_ModelLoad_MapPieces,
        Some(Class::Character) => editor.ModelEditor_ModelLoad_Characters,
        Some(Class::Object | Class::Asset) => editor.ModelEditor_ModelLoad_Objects,
        Some(Class::Part) => editor.ModelEditor_ModelLoad_Parts,
        None => true,
    }
}

/// The files that a model's textures are in, by what their load is called: `SetupTextureLoadList`. Those that other files have
/// are found by their names later.
fn texture_files(
    settings: &Settings,
    project: &ProjectModel,
    name: &str,
    container: &ModelContainer,
) -> Vec<(&'static str, Vec<VfsPath>)> {
    use ProjectType::*;

    let editor = &settings.model_editor;
    if !settings.viewport.Viewport_Enable_Texturing {
        return Vec::new();
    }
    let game = project.descriptor.project_type;
    let (class, name) = (Class::of(name, game), name.to_lowercase());

    let mut map = Vec::new();
    if let Some(id) = container.map.as_ref().filter(|_| editor.ModelEditor_TextureLoad_MapPieces) {
        map = textures::map_textures(project, id);
    }
    let of = |wanted: bool, textures: ResourceDescriptor| wanted.then_some(textures);
    let character = of(
        editor.ModelEditor_TextureLoad_Characters && class == Some(Class::Character),
        textures::character_textures(project, &name),
    );
    let part = of(
        editor.ModelEditor_TextureLoad_Parts && class == Some(Class::Part), //
        textures::part_textures(&name),
    );
    let mut asset = Vec::new();
    if editor.ModelEditor_TextureLoad_Objects {
        match class {
            Some(Class::Object) => asset.push(textures::object_textures(&name)),
            Some(Class::Asset) => asset.push(textures::asset_textures(&name)),
            _ => {}
        }
    }
    if editor.ModelEditor_TextureLoad_Misc {
        match game {
            ER | AC6 | NR | DB_NT | DB => asset.push(textures::common_textures("common_body")),
            DES => asset.extend(textures::des_common_textures()),
            _ => {}
        }
        if matches!(game, AC6 | ER | SDT | DS3 | BB | NR | DB_NT | DB) {
            asset.push(textures::system_textures());
        }
    }
    let files = |textures: Vec<ResourceDescriptor>| -> Vec<VfsPath> {
        textures.iter().filter_map(|textures| textures.container(project)).collect()
    };
    let mut lists = vec![
        ("Map Piece Textures", files(map)),
        ("Character Textures", files(character.into_iter().collect())),
        ("Asset Textures", files(asset)),
        ("Part Textures", files(part.into_iter().collect())),
        // Models can have some of their own beside them
        ("Model Textures", vec![container.path.clone()]),
    ];
    lists.retain(|(_, files)| !files.is_empty());
    lists
}

/// The textures of a model that aren't loaded yet
pub(super) fn load_textures(resources: &Resources, settings: &Settings, picture: &Picture) -> Load {
    let pool = resources.default_pool();
    let lists = texture_files(settings, pool.project(), &picture.name, &picture.container);
    lists.iter().for_each(|(job, _)| resources.reserve(job));
    Load::all(lists.into_iter().map(|(job, files)| {
        let options = LoadOptions { kinds: Kinds::of(Kind::Texture), job: Some(job.to_owned()), ..Default::default() };
        let load = pool.load_containers(files, &options);
        resources.mark_requested(job);
        load
    }))
}

/// A model as it was when it was written into memory. It is unloaded when this is dropped, so drop first what draws it.
pub(super) struct Written {
    pub handle: Handle<ModelResource>,
    pool: Pool,
}

impl Written {
    /// Writes and loads it. `then` comes on another thread, or at once if it can't be written.
    pub fn start(
        pool: &Pool,
        flver: &Flver2,
        origin: Option<&flver0::Flver0Origin>,
        is_first: bool,
        (container, name): (&ModelContainer, &str),
        then: impl FnOnce(sb_contract::Result<Self>) + Send + 'static,
    ) {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let bytes = match flver0::write(pool.project().descriptor.project_type, flver, origin, DcxType::None) {
            Ok(bytes) => bytes,
            Err(error) => return then(Err(error)),
        };
        // No two have the same name. The renderer looks at the start of it, and whether the file is one with parts
        let name = format!("{name}@{}", NUMBER.fetch_add(1, Relaxed));
        let options = LoadOptions {
            kinds: Kinds::of(Kind::Model),
            job: Some("Models".to_owned()),
            hidden: !is_first,
            ..Default::default()
        };
        // Before the load, or it could go unused at once
        let written = Self { handle: pool.find(&name), pool: pool.clone() };
        let load = pool.load_data(&format!("{}/{name}.flver", container.path.as_str()), bytes, &options);
        load.when_finished(move || then(Ok(written)));
    }
}

impl Drop for Written {
    fn drop(&mut self) {
        self.pool.unload(Kind::Model, self.handle.name());
    }
}

/// The one that is being written, for the viewport to take
pub(super) type Pending<T> = Arc<Mutex<Option<T>>>;
