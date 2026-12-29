//! The same scene serves the editor dock and an offscreen capture.
//! Resource loading never holds a project or playback lock.
mod owner;
mod sync;

use super::Battle;
use crate::editor::LuaView;
use ed_map::scene::rendering::{self, Preview};
use parking_lot::Mutex;
use sb_contract::{AppError, Project, ProjectId, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_render::{
    editor::{self, Assets},
    presenter::ViewportId,
    viewport_host::{Stage, ViewportOptions},
};
use sb_viewport::{BoundingBox, GridEditor};
use std::sync::Arc;

const EDITOR: &str = "lua";

#[derive(Default)]
pub(super) struct Runtime {
    pub state: Mutex<Battle>,
    worker: Mutex<()>,
}

#[derive(Default)]
struct Slot(Arc<Runtime>);
impl sb_contract::Part for Slot {}

pub(crate) fn prepare(p: &mut Project) {
    p.parts.get_or_default::<Slot>();
}

pub(crate) fn unload(p: &Project) {
    if let Ok(slot) = p.parts.get::<Slot>() {
        // Scene::drop takes the same mutex, so release the lease last.
        let scene = current(p).ok();
        let mut held = slot.0.state.lock();
        let stage = held.stage;
        let walking = held.actors.walking.take();
        *held = Battle { stage, ..Battle::default() };
        drop(held);
        if let (Some(walk), Some(scene)) = (walking, scene) {
            scene.stage.viewport.move_camera(move |order| walk.restore(order));
        }
    }
}

pub(super) fn runtime(p: &Project) -> Result<Arc<Runtime>> {
    p.parts.get::<LuaView>()?;
    Ok(p.parts.get::<Slot>()?.0.clone())
}

pub(super) struct Scene {
    pub stage: Stage,
    pub token: u32,
    preview: Arc<Preview>,
    project: ProjectId,
    assets: Arc<Assets>,
    runtime: Arc<Runtime>,
}

impl Battle {
    fn unlink(&mut self) {
        self.stop();
        self.actors.player.stop();
        self.actors.walking = None;
        self.actors.body = None;
        self.actors.target = None;
        self.actors.placement.walking_front = None;
        self.actors.time.reset();
        self.actors.fresh = false;
        self.capture = None;
        self.stage = None;
        self.dirty = true;
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        let mut state = self.runtime.state.lock();
        if state.stage == Some(self.token) {
            state.unlink();
        }
    }
}

pub(super) fn current(p: &Project) -> Result<Arc<Scene>> {
    editor::state(p, editor::lookup(p, EDITOR, 0)?)
}

pub(super) fn register(r: &mut Registry) {
    r.task("lua/viewport/open", |cx: TaskContext, (): ()| open(&cx, 0, false));
    r.task("lua/battle/sync", |cx: TaskContext, args: sync::Sync| sync::sync(&cx, args));
}

fn valid(view: u32) -> Result<()> {
    if view == 0 {
        Ok(())
    } else {
        Err(AppError::not_found("Unknown Lua view"))
    }
}

/// Open an unmounted lease if the editor has no live viewport.
pub fn open_capture(cx: &TaskContext, view: u32) -> Result<ViewportId> {
    open(cx, view, true)
}

fn open(cx: &TaskContext, view: u32, detached: bool) -> Result<ViewportId> {
    valid(view)?;
    let project = cx.project()?;
    let (game, runtime, token) =
        cx.read(|p| Ok((p.parts.get::<ProjectModel>()?.descriptor.project_type, runtime(p)?, p.new_id())))?;
    // A panel can mount while a capture is deciding whether it needs a
    // private lease. Serialize both opens without holding the project lock.
    let _worker = runtime.worker.lock();
    if detached && cx.read(|p| Ok(editor::lookup(p, EDITOR, view).is_ok()))? {
        return Err(AppError::conflict("The Lua viewport opened while preparing a capture."));
    }
    let options = ViewportOptions { editor: EDITOR, game, grids: Some(GridEditor::Lua), lights: Preview::lights(game) };
    let id = editor::open_view(cx, options, view, |stage, assets| {
        let scene = Arc::new(Scene {
            token,
            preview: Preview::new(stage, &assets),
            stage: stage.clone(),
            assets,
            project,
            runtime: runtime.clone(),
        });
        (owner::Owner::new(scene.clone()), scene)
    })?;
    let linked = cx.edit(|p| {
        let scene = editor::state::<Scene>(p, id)?;
        if !Arc::ptr_eq(&scene.runtime, &self::runtime(p)?) || editor::lookup(p, EDITOR, view)? != id {
            return Err(AppError::conflict("The Lua view changed while opening."));
        }
        let mut state = scene.runtime.state.lock();
        state.unlink();
        state.stage = Some(token);
        rendering::attach(p, id, view, &scene.preview);
        Ok(id)
    });
    if linked.is_err() {
        let _ = cx.uncancellable().edit(|p| editor::release(p, id));
    }
    linked
}

/// Resolve current scripts, Npc rows and model resources, with the same stale
/// selection checks as the dock. Return both actors' world bounds.
pub fn synchronize(cx: &TaskContext, view: u32) -> Result<Option<BoundingBox>> {
    valid(view)?;
    let viewport = cx.read(|p| editor::lookup(p, EDITOR, view))?;
    let stamp = sync::sync(cx, sync::Sync { viewport: Some(viewport), reload: false })?;
    cx.read(|p| {
        let scene = editor::state::<Scene>(p, viewport)?;
        let state = scene.runtime.state.lock();
        if state.stamp != stamp || state.stage != Some(scene.token) || state.needs_sync(p) {
            return Err(AppError::conflict("The Lua scene changed during setup."));
        }
        Ok(state.actors.bounds())
    })
}

/// A pause belongs to one capture on one lease. Releasing an old capture
/// cannot unpause a second one or affect a newly opened view.
pub struct Previous {
    pub script: String,
    pub actor: Option<String>,
    pub target: Option<String>,
    /// Combined actor bounds at the instant playback was paused.
    pub bounds: Option<BoundingBox>,
    viewport: ViewportId,
    token: u32,
}

pub fn pause(p: &Project, view: u32) -> Result<Previous> {
    valid(view)?;
    let viewport = editor::lookup(p, EDITOR, view)?;
    let scene = editor::state::<Scene>(p, viewport)?;
    let mut state = scene.runtime.state.lock();
    if state.stage != Some(scene.token) || state.needs_sync(p) || state.capture.is_some() || scene.runtime.loading() {
        return Err(AppError::conflict("The Lua scene changed or is being captured."));
    }
    let token = p.new_id();
    state.capture = Some(token);
    Ok(Previous {
        script: state.book.name.clone(),
        actor: state.actors.body.as_ref().map(|b| b.character.name.clone()),
        target: state.actors.target.as_ref().map(|b| b.character.name.clone()),
        bounds: state.actors.bounds(),
        viewport,
        token,
    })
}

impl Previous {
    /// A pending capture may lose its lease or its script and row sources
    /// while the renderer prepares the frame.
    pub fn current(&self, p: &Project) -> bool {
        let Ok(scene) = editor::state::<Scene>(p, self.viewport) else { return false };
        let state = scene.runtime.state.lock();
        state.stage == Some(scene.token) && state.capture == Some(self.token) && !state.needs_sync(p)
    }

    pub fn restore(self, p: &Project) -> Result<()> {
        let scene = editor::state::<Scene>(p, self.viewport)?;
        let mut state = scene.runtime.state.lock();
        if state.capture == Some(self.token) {
            state.capture = None;
            scene.stage.viewport.changed();
        }
        Ok(())
    }
}
impl Runtime {
    pub fn loading(&self) -> bool {
        self.worker.is_locked()
    }
}
