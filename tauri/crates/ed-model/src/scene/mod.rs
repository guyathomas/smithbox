//! The viewport of the Model Editor: the model of a view, its bones, dummies and collision. Package `visual-model-scene`
//! (`docs/packages/visual-model-scene.md`). C#: `ModelUniverse`, `ModelViewportView` and the drawing part of
//! `ModelContainer`.
//!
//! - [`picture`]: what the viewport has to know of the project, read in one go.
//! - [`resources`]: which textures a model needs, and the loads that all viewports of a project share.
//! - [`shown`]: what is in the scene.
//! - [`owner`]: the editor's side of the viewport, which keeps the scene as the project is.
//! - [`commands`]: what the page can ask.
//!
//! The model is always drawn from what the editor holds, not from the file: it is written into memory and loaded like a
//! file. After an edit that is done again on a thread of its own, and the one that is drawn stays until the new one is there.

mod commands;
mod owner;
mod picture;
mod resources;
mod shown;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, OnceLock, Weak};

use ed_map::scene::EnvironmentLight;
use parking_lot::Mutex;
use sb_contract::services::ProjectExtension;
use sb_contract::{AppError, Event, EventSink, Host, Part, Project, ProjectId, Registry, Result, TaskContext};
use sb_render::presenter::ViewportId;
use sb_render::viewport_host::{self, Graphics, ViewportHandle, ViewportOptions};
use sb_settings::Settings;
use sb_viewport::GridEditor;

use crate::model_core::EDITOR;
use owner::Owner;
use resources::ModelResources;
use shown::Shown;

pub use commands::ModelLabel;

pub fn register(r: &mut Registry) {
    r.service::<dyn ProjectExtension>(Arc::new(Extension));
    commands::register(r);
}

struct Extension;

impl ProjectExtension for Extension {
    fn opened(&self, host: &Arc<Host>, project: &mut Project) -> Result<()> {
        project.parts.insert(ModelScenes(Arc::new(Scenes {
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

/// The viewports of the Model Editor of a project
#[derive(Clone)]
struct ModelScenes(Arc<Scenes>);

impl Part for ModelScenes {}

struct Scenes {
    host: Weak<Host>,
    project: ProjectId,
    /// Once a viewport was opened
    resources: Mutex<Option<Arc<ModelResources>>>,
    /// Held while they are made
    making: Mutex<()>,
    open: Mutex<HashMap<ViewportId, Arc<Open>>>,
    is_listening: OnceLock<()>,
}

/// A viewport that is open. Don't lock the project while something in it is locked.
struct Open {
    /// Of the Model Editor
    view: u32,
    handle: ViewportHandle,
    /// The project may have something new
    is_stale: AtomicBool,
    /// The model is to be made anew, also when the user has switched off that this happens by itself
    is_refresh_wanted: AtomicBool,
    shows_meshes: AtomicBool,
    shows_collision: AtomicBool,
    shown: Mutex<Shown>,
}

impl Open {
    fn tell(&self) {
        self.is_stale.store(true, Relaxed);
        self.handle.changed();
    }
}

impl ModelScenes {
    fn of(project: &Project) -> Result<Self> {
        Ok(project.parts.get::<Self>()?.clone())
    }

    /// `NotFound` when it is closed
    fn open_viewport(&self, viewport: ViewportId) -> Result<Arc<Open>> {
        let open = self.0.open.lock().get(&viewport).cloned();
        open.ok_or_else(|| AppError::not_found("The viewport is closed"))
    }

    /// Those of the graphics card that is there now
    fn resources(&self, cx: &TaskContext) -> Result<Arc<ModelResources>> {
        let _making = self.0.making.lock();
        let card = cx.shared().get::<Graphics>().card(cx.shared())?;
        if let Some(made) = self.0.resources.lock().clone().filter(|made| Arc::ptr_eq(&made.card, &card)) {
            return Ok(made);
        }
        let made = Arc::new(ModelResources::new(cx, card)?);
        let before = self.0.resources.lock().replace(made.clone());
        drop(before);
        Ok(made)
    }

    fn open(&self, cx: &TaskContext, view: u32) -> Result<ViewportId> {
        let resources = self.resources(cx)?;
        self.0.is_listening.get_or_init(|| cx.host().subscribe(Arc::new(Listener(Arc::downgrade(&self.0)))));
        let game = resources.resources.default_pool().project().descriptor.project_type;
        let options = ViewportOptions {
            editor: EDITOR,
            game,
            grids: Some(GridEditor::Model),
            lights: EnvironmentLight::options(game),
        };
        let mut opened = None;
        let (id, stage) = viewport_host::open(cx.host(), options, |stage| {
            let open = Arc::new(Open {
                view,
                handle: stage.viewport.clone(),
                is_stale: true.into(),
                is_refresh_wanted: false.into(),
                shows_meshes: true.into(),
                shows_collision: true.into(),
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
            Event::ViewChanged(change) => change.project == scenes.project && change.editor == EDITOR,
            Event::SettingsChanged(_) => {
                let resources = scenes.resources.lock().clone();
                if let Some((resources, host)) = resources.zip(scenes.host.upgrade()) {
                    resources.set_settings(&host.shared.get::<Settings>());
                }
                false
            }
            _ => false,
        };
        if is_ours {
            scenes.open.lock().values().for_each(|open| open.tell());
        }
    }
}
