//! The light of a map for viewports that show none, such as that of the Model Editor (`ViewportEnvironment.cs`)

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Weak};

use parking_lot::Mutex;
use sb_contract::{Event, EventSink, Host, Part, Project, ProjectId, ProjectType, Result};
use sb_project::project_model::ProjectModel;
use sb_render::resources::Resources;
use sb_render::scene_pipeline::Features;
use sb_render::viewport_host::{LightOptions, Stage, Surroundings};
use sb_settings::Settings;

use super::light::{Light, LitMap, LitPlaces, SceneLight};
use super::light_files::{LightFiles, SharedLight};
use crate::lighting::environment::{borrowed_map, borrowed_settings, can_borrow, BorrowedVolume};
use crate::lighting::volumes::BakedVolumes;
use crate::lighting::MapLight;

/// The light around the models of a viewport. Its owner calls [`advance`](Self::advance) before each picture and gives
/// [`surroundings`](Self::surroundings) to it.
pub struct EnvironmentLight {
    host: Arc<Host>,
    project: ProjectId,
    asked: Arc<Asked>,
    files: Arc<LightFiles>,
    light: Light,
    lit: LitPlaces,
}

struct Asked {
    /// There can be something else to show
    is_stale: AtomicBool,
    tell: Box<dyn Fn() + Send + Sync>,
}

impl Asked {
    fn again(&self) {
        self.is_stale.store(true, Relaxed);
        (self.tell)();
    }
}

impl EnvironmentLight {
    /// What the menu of such a viewport offers, for its options
    pub fn options(game: ProjectType) -> LightOptions {
        LightOptions { volumes: can_borrow(game), map: can_borrow(game) }
    }

    /// `resources` load the textures, which are kept while this is there. Don't lock the project around this.
    pub fn new(stage: &Stage, project: ProjectId, resources: &Arc<Resources>) -> Result<Self> {
        let viewport = stage.viewport.clone();
        let asked = Arc::new(Asked { is_stale: true.into(), tell: Box::new(move || viewport.changed()) });
        let files = stage.host.read_project(project, |project| {
            project.parts.get::<Environments>()?.0.lock().push(Arc::downgrade(&asked));
            SharedLight::of(project)
        })?;
        let again = {
            let asked = asked.clone();
            Arc::new(move || asked.again())
        };
        let light = Light::new(resources, &stage.card, stage.host.shared.get(), files.clone(), again);
        Ok(Self { host: stage.host.clone(), project, asked, files, light, lit: LitPlaces::default() })
    }

    /// Looks for the light again if something has changed: a setting, a file, or a texture that is there now
    pub fn advance(&mut self) {
        if !self.asked.is_stale.swap(false, Relaxed) {
            return;
        }
        let settings = self.host.shared.get::<Settings>();
        let viewport = &settings.viewport;
        let read = |project: &Project| -> Result<_> {
            let model = project.parts.get::<ProjectModel>()?;
            let Some(map) = borrowed_map(project, viewport)? else { return Ok(None) };
            let gparam = |name: &str| self.files.gparams.get(model, name);
            let light = match viewport.Viewport_Map_Lighting {
                true => MapLight::of(project, &map, &borrowed_settings(viewport), gparam)?,
                false => None,
            };
            Ok(Some((map, light, model.clone())))
        };
        let (map, light, project) = match self.host.read_project(self.project, read) {
            Ok(Some(found)) => found,
            // Without a map, or with the project being closed
            _ => {
                self.light.set_scene(SceneLight::default());
                self.light.update(&[], None, &settings);
                return;
            }
        };
        self.light.set_scene(SceneLight::of_map(light));
        let game = project.descriptor.project_type;
        let mut bakes = None;
        self.lit = LitPlaces::default();
        if Features::new(viewport, game, false).has_full_lighting() {
            let (asked, name) = (self.asked.clone(), map.clone());
            let read = move || BakedVolumes::read(&project, &name);
            let volumes = self.files.volumes.get(&map, move || asked.again(), read);
            if let Some(shown) = volumes.and_then(|volumes| BorrowedVolume::of(game, &volumes, viewport)) {
                self.lit = LitPlaces::of_volume(shown.place);
                bakes = Some(shown.bakes);
            }
        }
        self.light.update(&[LitMap { name: &map, lit: &self.lit }], bakes, &settings);
    }

    pub fn surroundings(&self) -> Surroundings<'_> {
        self.light.surroundings()
    }
}

/// The borrowed lights of the viewports of a project
#[derive(Clone, Default)]
pub(super) struct Environments(Arc<Mutex<Vec<Weak<Asked>>>>);

impl Part for Environments {}

/// Tells them of changes
struct Listener {
    project: ProjectId,
    environments: Weak<Mutex<Vec<Weak<Asked>>>>,
    files: Weak<LightFiles>,
}

impl Environments {
    /// Has the files read again that are saved, also those for the maps of the project
    pub fn listen(&self, host: &Host, project: ProjectId, files: &Arc<LightFiles>) {
        let (environments, files) = (Arc::downgrade(&self.0), Arc::downgrade(files));
        host.subscribe(Arc::new(Listener { project, environments, files }));
    }
}

impl EventSink for Listener {
    fn send(&self, event: &Event) {
        match event {
            Event::SettingsChanged(_) => {}
            Event::FilesChanged(change) if change.project == self.project => {
                if let Some(files) = self.files.upgrade() {
                    files.forget_saved();
                }
            }
            // Loaded params say so with this, and they name the GPARAMs of some maps
            Event::ViewChanged(change) if change.project == self.project && change.editor == "param" => {}
            _ => return,
        }
        let Some(environments) = self.environments.upgrade() else { return };
        let mut there = Vec::new();
        environments.lock().retain(|asked| {
            let asked = asked.upgrade();
            there.extend(asked.clone());
            asked.is_some()
        });
        there.iter().for_each(|asked| asked.again());
    }
}
