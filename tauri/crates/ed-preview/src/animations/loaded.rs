use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use sb_contract::{AppError, Result};
use sb_core::app_host::crash::guarded;
use sb_project::project_model::{containers_game, read_options};
use sb_project::vfs::VfsPath;
use sb_resources::animation_data::{AnimatedModel, AnimationPackage, ModelRig};
use sb_settings::Settings;

use super::AnimatedObject;
use crate::composition::AnimatedPart;

/// Something that is read on another thread
pub(super) struct Loading<T>(OnceLock<Result<Option<T>, ()>>);

impl<T: Send + Sync + 'static> Loading<T> {
    fn new(
        what: String,
        read: impl FnOnce() -> Result<Option<T>> + Send + 'static,
        then: impl FnOnce() + Send + 'static,
    ) -> Arc<Self> {
        let loading = Arc::new(Self(OnceLock::new()));
        let kept = loading.clone();
        rayon::spawn(move || {
            let read = guarded(read).unwrap_or_else(|| Err(AppError::invalid("reading it crashed")));
            let read = read.map_err(|error| tracing::error!("Failed to load the animations of {what}: {error}"));
            let _ = kept.0.set(read);
            guarded(then);
        });
        loading
    }

    pub fn is_done(&self) -> bool {
        self.0.get().is_some()
    }

    pub fn has_failed(&self) -> bool {
        matches!(self.0.get(), Some(Err(())))
    }

    /// `None` if it isn't there yet, or never will be
    pub fn get(&self) -> Option<&T> {
        self.0.get()?.as_ref().ok()?.as_ref()
    }
}

#[derive(Clone)]
pub(super) struct LoadedModel {
    pub package: Arc<AnimationPackage>,
    pub rig: Arc<ModelRig>,
}

/// Which files a model and its animations are read from. All that are placed with it share them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct ModelFile {
    container: String,
    model: String,
    animation_source: Option<String>,
}

impl ModelFile {
    pub fn of(object: &AnimatedObject) -> Self {
        Self {
            container: object.container.to_string().to_lowercase(),
            model: object.model.to_lowercase(),
            animation_source: object.animation_source.as_ref().map(|source| source.to_lowercase()),
        }
    }
}

/// What was read, until nobody plays it any more
#[derive(Default)]
pub(super) struct Models {
    models: HashMap<ModelFile, Arc<Loading<LoadedModel>>>,
    /// Characters usually have equipment in common
    parts: HashMap<(VfsPath, String), Arc<Loading<Arc<ModelRig>>>>,
}

impl Models {
    pub fn find(&self, object: &AnimatedObject) -> Option<&Arc<Loading<LoadedModel>>> {
        self.models.get(&ModelFile::of(object))
    }

    /// Reads it if nobody has. `then` is called on the thread that did.
    pub fn model(
        &mut self,
        object: &AnimatedObject,
        settings: &Settings,
        then: impl FnOnce() + Send + 'static,
    ) -> Arc<Loading<LoadedModel>> {
        let load = || {
            let (object, settings) = (object.clone(), settings.clone());
            Loading::new(object.model.clone(), move || read_model(&object, &settings), then)
        };
        self.models.entry(ModelFile::of(object)).or_insert_with(load).clone()
    }

    /// The bones of a part. `None` if it has no file.
    pub fn part(
        &mut self,
        object: &AnimatedObject,
        part: &AnimatedPart,
        settings: &Settings,
        then: impl FnOnce() + Send + 'static,
    ) -> Option<Arc<Loading<Arc<ModelRig>>>> {
        let container = part.container.clone()?;
        let load = || {
            let (project, container) = (object.project.clone(), container.clone());
            let (name, settings) = (part.name.clone(), settings.clone());
            let read = move || {
                let game = containers_game(project.descriptor.project_type)?;
                let data = project.files.fs().read(&container)?.to_vec();
                let rig = ModelRig::read(project.descriptor.project_type, data, &name, &read_options(game, &settings))?;
                Ok(rig.map(Arc::new))
            };
            Loading::new(part.name.clone(), read, then)
        };
        Some(self.parts.entry((container.clone(), part.name.to_lowercase())).or_insert_with(load).clone())
    }

    /// If it was read
    pub fn part_rig(&self, part: &AnimatedPart) -> Option<Arc<ModelRig>> {
        let load = self.parts.get(&(part.container.clone()?, part.name.to_lowercase()))?;
        load.get().cloned()
    }

    /// Forgets all others, but not what is being read. A file that was saved is then read anew.
    pub fn release(&mut self, used: &[ModelFile]) {
        self.models.retain(|file, load| !load.is_done() || used.contains(file));
        if used.is_empty() {
            self.parts.retain(|_, load| !load.is_done());
        }
    }
}

fn read_model(object: &AnimatedObject, settings: &Settings) -> Result<Option<LoadedModel>> {
    let game = object.project.descriptor.project_type;
    let options = read_options(containers_game(game)?, settings);
    let files = object.project.files.fs();
    let model = AnimatedModel {
        kind: object.kind,
        name: &object.model,
        container: &object.container,
        animation_source: object.animation_source.as_deref(),
    };
    let Some(package) = AnimationPackage::load(files, game, &options, &model)? else { return Ok(None) };
    let data = files.read(&object.container)?.to_vec();
    let rig = ModelRig::read(game, data, &object.model, &options)?;
    Ok(rig.map(|rig| LoadedModel { package: Arc::new(package), rig: Arc::new(rig) }))
}
