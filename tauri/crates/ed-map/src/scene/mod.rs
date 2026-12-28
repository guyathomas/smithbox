//! The viewport of the Map Editor: the parts, regions, lights and collision of the maps of a view. Package `map-scene`
//! (`docs/packages/map-scene.md`). C#: `MapViewportView`, `MapViewportHandler`, `MapResourceHandler`, `BasicFilters` and the
//! drawing part of `Entity` and `MsbEntity`.
//!
//! - [`groups`]: which draw groups an object has.
//! - [`drawn`]: what an object is drawn as. Only descriptions, without a graphics card.
//! - [`picture`]: what the viewport has to know of the project, read in one go.
//! - [`resources`]: which files a map needs, and the loads that all viewports of a project share.
//! - [`shown`]: what is in the scene.
//! - [`dress`]: what else the objects show, such as grass.
//! - [`owner`]: the editor's side of the viewport, which keeps the scene as the maps are.
//! - [`commands`]: what the page can ask.

mod commands;
mod drawn;
mod dress;
mod environment;
mod groups;
mod light;
mod light_files;
mod owner;
mod picture;
pub mod rendering;
mod resources;
mod shown;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, OnceLock, Weak};

use parking_lot::Mutex;
use sb_contract::event::ViewChange;
use sb_contract::services::ProjectExtension;
use sb_contract::{AppError, Event, EventSink, Host, Part, Project, ProjectId, Registry, Result, TaskContext};
use sb_render::presenter::ViewportId;
use sb_render::viewport_host::{self, Graphics, LightOptions, ViewportHandle, ViewportOptions};
use sb_settings::Settings;
use sb_viewport::GridEditor;

use crate::session::EDITOR;
use environment::Environments;
use light_files::SharedLight;
use owner::Owner;
use resources::MapResources;
use shown::Shown;

pub use drawn::{read_drawn, Drawn, Dress, MarkerShape, Member, Shadow, Shape};
pub use environment::EnvironmentLight;
pub use groups::{groups_of, Grouped, Groups};

pub fn register(r: &mut Registry) {
    r.service::<dyn ProjectExtension>(Arc::new(Extension));
    commands::register(r);
}

struct Extension;

impl ProjectExtension for Extension {
    fn opened(&self, host: &Arc<Host>, project: &mut Project) -> Result<()> {
        let (light, environments) = (SharedLight::default(), Environments::default());
        environments.listen(host, project.id, &light.0);
        project.parts.insert(light);
        project.parts.insert(environments);
        project.parts.insert(MapScenes(Arc::new(Scenes {
            host: Arc::downgrade(host),
            project: project.id,
            resources: Mutex::default(),
            making: Mutex::default(),
            open: Mutex::default(),
            is_listening: OnceLock::new(),
        })));
        Ok(())
    }
}

/// The viewports of the Map Editor of a project. A view can have several, each with its own camera.
#[derive(Clone)]
struct MapScenes(Arc<Scenes>);

impl Part for MapScenes {}

struct Scenes {
    host: Weak<Host>,
    project: ProjectId,
    /// Once a viewport was opened
    resources: Mutex<Option<Arc<MapResources>>>,
    /// Held while they are made
    making: Mutex<()>,
    open: Mutex<HashMap<ViewportId, Arc<Open>>>,
    is_listening: OnceLock<()>,
}

/// A viewport that is open. Don't lock the project while something in it is locked.
struct Open {
    /// Of the Map Editor
    view: u32,
    handle: ViewportHandle,
    /// The project may have something new
    is_stale: AtomicBool,
    /// Something that lights the maps is there, or another one
    has_new_light: AtomicBool,
    /// The objects whose files were loaded since the last picture
    loaded: Mutex<Vec<u32>>,
    /// What was worked out for them since then
    dressed: Mutex<Vec<dress::Made>>,
    shown: Mutex<Shown>,
}

impl Open {
    fn tell(&self) {
        self.is_stale.store(true, Relaxed);
        self.handle.changed();
    }
}

impl MapScenes {
    fn of(project: &Project) -> Result<Self> {
        Ok(project.parts.get::<Self>()?.clone())
    }

    /// `NotFound` when it is closed
    fn open_viewport(&self, viewport: ViewportId) -> Result<Arc<Open>> {
        let open = self.0.open.lock().get(&viewport).cloned();
        open.ok_or_else(|| AppError::not_found("The viewport is closed"))
    }

    /// Those of the graphics card that is there now
    fn resources(&self, cx: &TaskContext) -> Result<Arc<MapResources>> {
        let _making = self.0.making.lock();
        let card = cx.shared().get::<Graphics>().card(cx.shared())?;
        if let Some(made) = self.0.resources.lock().clone().filter(|made| Arc::ptr_eq(&made.card, &card)) {
            return Ok(made);
        }
        let made = Arc::new(MapResources::new(cx, card)?);
        let before = self.0.resources.lock().replace(made.clone());
        drop(before);
        Ok(made)
    }

    fn open(&self, cx: &TaskContext, view: u32) -> Result<ViewportId> {
        let resources = self.resources(cx)?;
        self.0.is_listening.get_or_init(|| cx.host().subscribe(Arc::new(Listener(Arc::downgrade(&self.0)))));
        let options = ViewportOptions {
            editor: EDITOR,
            game: resources.resources.default_pool().project().descriptor.project_type,
            grids: Some(GridEditor::Map),
            lights: LightOptions { volumes: true, map: true },
        };
        let mut opened = None;
        let (id, stage) = viewport_host::open(cx.host(), options, |stage| {
            let open = Arc::new(Open {
                view,
                handle: stage.viewport.clone(),
                is_stale: true.into(),
                has_new_light: false.into(),
                loaded: Mutex::default(),
                dressed: Mutex::default(),
                shown: Mutex::new(Shown::new(stage)),
            });
            opened = Some(open.clone());
            Owner::new(stage, self.0.project, open, &resources)
        })?;
        stage.show_resources(&resources.resources);
        self.0.open.lock().extend(opened.map(|open| (id, open)));
        // The project can have been closed meanwhile, and then nobody else closes it
        if !cx.host().is_open(self.0.project) {
            self.close(cx.host(), id);
        }
        Ok(id)
    }

    fn close(&self, host: &Host, viewport: ViewportId) {
        if self.0.open.lock().remove(&viewport).is_some() {
            viewport_host::close(host, viewport);
        }
    }
}

impl Drop for Scenes {
    fn drop(&mut self) {
        let Some(host) = self.host.upgrade() else { return };
        for viewport in self.open.get_mut().keys() {
            viewport_host::close(&host, *viewport);
        }
    }
}

/// Lets the viewports look at the project again after a change
struct Listener(Weak<Scenes>);

impl EventSink for Listener {
    fn send(&self, event: &Event) {
        let Some(scenes) = self.0.upgrade() else { return };
        let is_ours = match event {
            Event::DocChanged(change) => change.project == scenes.project,
            Event::ViewChanged(change) => {
                // Loaded params say so with this, and grass is in them
                let has_params = change.editor == "param" && change.change == ViewChange::Active;
                change.project == scenes.project && (change.editor == EDITOR || has_params)
            }
            Event::SettingsChanged(_) => {
                let resources = scenes.resources.lock().clone();
                if let Some((resources, host)) = resources.zip(scenes.host.upgrade()) {
                    resources.set_settings(&host.shared.get::<Settings>());
                }
                true
            }
            Event::FilesChanged(change) => {
                let is_ours = change.project == scenes.project;
                if let (true, Some(resources)) = (is_ours, scenes.resources.lock().as_ref()) {
                    resources.dressing.forget_saved();
                }
                is_ours
            }
            _ => false,
        };
        if is_ours {
            scenes.open.lock().values().for_each(|open| open.tell());
        }
    }
}
