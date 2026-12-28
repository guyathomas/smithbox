//! One viewport per cutscene view. Models, map geometry, camera tracks,
//! effects and sound are prepared without holding the project lock. The
//! presenter owns drawing and writes back a drag only when it is released.
mod actors;
mod audio;
mod cameras;
mod commands;
mod effects;
mod fades;
mod gizmo;
mod ground;
mod overlay;
mod owner;
mod poses;
mod prepare;
#[cfg(test)]
mod samples;
mod snapshot;
mod timing;
mod vertices;
use ed_map::scene::rendering::Preview;
use ed_preview::wardrobe::Dressing;
use parking_lot::Mutex;
use sb_contract::{Part, ProjectId};
use sb_render::{editor::Assets, viewport_host::Stage};
use std::{collections::HashMap, sync::Arc};
#[derive(Debug, Default)]
struct Choices {
    outfits: HashMap<u32, Dressing>,
    collisions: HashMap<(String, String), String>,
}
impl Part for Choices {}
struct Scene {
    state: Mutex<owner::State>,
    project: ProjectId,
    view: u32,
    stage: Stage,
    assets: Arc<Assets>,
    preview: Arc<Preview>,
    worker: Mutex<()>,
}
fn chosen<'a>(p: &'a sb_contract::Project, file: &str, map: &str) -> Option<&'a str> {
    let key = (file.to_ascii_lowercase(), map.to_ascii_lowercase());
    p.parts.get::<Choices>().ok()?.collisions.get(&key).map(String::as_str)
}
fn outfit(p: &Project, view: u32) -> Dressing {
    p.parts.get::<Choices>().ok().and_then(|c| c.outfits.get(&view)).cloned().unwrap_or_default()
}

use super::{scene, CutsceneViews, EDITOR};
use commands::CutscenePicture;
use ed_map::scene::rendering;
use ed_preview::composition::{CharacterFiles, Characters};
use prepare::{Current, Reuse};
use sb_contract::{AppError, Project, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_render::{editor, presenter::ViewportId, viewport_host::ViewportOptions};
use sb_settings::Settings;
use sb_viewport::BoundingBox;
use serde::Deserialize;
use snapshot::{Key, Snapshot};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.task("cutscene/viewport/open", |cx: TaskContext, view| open_capture(&cx, view));
    r.task("cutscene/viewport/sync", |cx: TaskContext, args: Sync| sync(&cx, args));
    r.task("cutscene/viewport/finish", |cx: TaskContext, id| finish(&cx, id));
    r.query("cutscene/viewport/overlay", commands::overlay);
    r.edit("cutscene/viewport/pose", commands::pose);
    r.edit("cutscene/viewport/choose", commands::choose);
}
pub(super) fn closed(p: &mut Project, view: u32) {
    if let Ok(choices) = p.parts.get_mut::<Choices>() {
        choices.outfits.remove(&view);
    }
}

/// Escape steps back from choosing a position before it clears a camera
/// key or timeline selection. A view without a canvas cannot be picking.
pub(super) fn cancel_pick(p: &Project, view: u32) -> bool {
    let Ok(id) = editor::lookup(p, EDITOR, view) else { return false };
    let Ok(scene) = editor::state::<Scene>(p, id) else { return false };
    let mut state = scene.state.lock();
    if state.picking.take().is_none() {
        return false;
    }
    state.hit = None;
    scene.stage.viewport.changed();
    true
}

#[derive(Deserialize, TS)]
struct Sync {
    viewport: ViewportId,
    reload: bool,
}

/// The caller owns the lease and releases it after a temporary capture.
pub fn open_capture(cx: &TaskContext, view: u32) -> Result<ViewportId> {
    let project = cx.project()?;
    let game = cx.read(|p| {
        p.parts.get::<CutsceneViews>()?.get(view)?;
        Ok(p.parts.get::<ProjectModel>()?.descriptor.project_type)
    })?;
    let options = ViewportOptions { editor: EDITOR, game, grids: None, lights: Preview::lights(game) };
    let id = editor::open_view(cx, options, view, |stage, assets| {
        let scene = Arc::new(Scene {
            project,
            view,
            stage: stage.clone(),
            preview: Preview::new(stage, &assets),
            assets,
            state: Mutex::default(),
            worker: Mutex::default(),
        });
        (owner::Owner::new(scene.clone()), scene)
    })?;
    let linked = cx.edit(|p| {
        let scene = editor::state::<Scene>(p, id)?;
        rendering::attach(p, id, view, &scene.preview);
        Ok(id)
    });
    if linked.is_err() {
        let _ = cx.uncancellable().edit(|p| editor::release(p, id));
    }
    linked
}

fn verify(p: &Project, view: u32, id: ViewportId) -> Result<()> {
    editor::check_open(p, id)?;
    p.parts.get::<CutsceneViews>()?.get(view)?;
    if editor::lookup(p, EDITOR, view)? != id {
        return Err(AppError::cancelled());
    }
    Ok(())
}
/// The selected HKT remains unavailable for a second drag from the
/// moment the first is taken until its replacement reaches the viewport.
struct Writing<'a>(&'a Scene);
impl Drop for Writing<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state.lock();
        state.writing = false;
        state.preview = None;
        state.dirty = true;
        self.0.stage.viewport.changed();
    }
}
/// On unmount, give the final drag a chance to commit. Do not start a new
/// map or model load merely to discard it as soon as the canvas closes.
fn finish(cx: &TaskContext, id: ViewportId) -> Result<()> {
    let scene = cx.read(|p| editor::state::<Scene>(p, id))?;
    let _worker = scene.worker.lock();
    let pending = {
        let mut state = scene.state.lock();
        let Some(pending) = state.pending.take() else { return Ok(()) };
        state.writing = true;
        pending
    };
    let _writing = Writing(&scene);
    pending.finish(cx, id, scene.view)
}

fn sync(cx: &TaskContext, input: Sync) -> Result<CutscenePicture> {
    let id = input.viewport;
    let scene = cx.read(|p| editor::state::<Scene>(p, id))?;
    let _worker = scene.worker.lock();
    let view = scene.view;
    cx.check()?;
    cx.read(|p| verify(p, view, id))?;
    let mut writing = None;
    let docs = scene.preview.sync(cx, input.reload, None)?;
    if cx.read(|p| Ok(Characters::of(p).is_ok()))? {
        CharacterFiles::prepare_body(cx)?;
    }
    loop {
        cx.check()?;
        let pending = {
            let mut state = scene.state.lock();
            if state.pending.is_some() {
                state.writing = true;
                debug_assert!(writing.is_none());
                writing = Some(Writing(&scene));
            }
            state.pending.take()
        };
        if let Some(edit) = pending {
            edit.finish(cx, id, view)?;
        }
        scene::read(cx, view)?;
        let (key, replace, data, reuse) = cx.read(|p| {
            verify(p, view, id)?;
            let key = Key::of(p, view)?;
            let (replace, reuse) = {
                let state = scene.state.lock();
                let current = state.current.as_ref();
                let replace = input.reload
                    || current.map(|c| &c.script.key) != key.as_ref()
                    || current.and_then(|c| c.effects.as_ref()).is_some_and(|fx| !fx.current(p, &scene.stage));
                let reuse = if replace && !input.reload {
                    current.map(Current::reuse).unwrap_or_default()
                } else {
                    Reuse::default()
                };
                (replace, reuse)
            };
            let data = if let Some(key) = key.as_ref().filter(|_| replace) {
                Snapshot::of(p, view, key.clone())?
            } else {
                None
            };
            Ok((key, replace, data, reuse))
        })?;
        let prepared = data.map(|data| Current::prepare(cx, &scene, data, reuse, input.reload));
        cx.check()?;
        let page = cx.read(|p| {
            verify(p, view, id)?;
            if Key::of(p, view)? != key {
                return Ok(None);
            }
            let mut state = scene.state.lock();
            // A release arriving while the original snapshot loaded
            // belongs to the previous picture. Process it before replacing that picture.
            if state.pending.is_some() {
                return Ok(None);
            }
            if replace {
                state.install(p, &scene, prepared.transpose()?);
            } else {
                state.groups(p, &scene);
            }
            state.select(p, &scene);
            Ok(Some(CutscenePicture::of(p, view, &state, docs.clone())?))
        })?;
        if let Some(page) = page {
            return Ok(page);
        }
    }
}

pub struct Previous {
    id: ViewportId,
    view: u32,
    serial: u64,
    groups: Option<(bool, Option<String>)>,
    pub file: String,
    pub cut: usize,
    pub frame: f32,
    pub bounds: Option<BoundingBox>,
}

// A draw-group change updates the existing backdrop without rebuilding
// the cut, so it must be checked separately from the preparation key.
fn display_groups(p: &Project, key: &Key) -> Option<(bool, Option<String>)> {
    let map = key.map.as_ref()?;
    let enabled = p.shared.get::<Settings>().cutscene_editor.CutsceneEditor_Map_Use_Draw_Groups;
    Some((enabled, chosen(p, &key.file, &map.name).map(str::to_owned)))
}

impl Previous {
    pub fn current(&self, p: &Project) -> bool {
        if verify(p, self.view, self.id).is_err() {
            return false;
        }
        let Ok(scene) = editor::state::<Scene>(p, self.id) else { return false };
        let Ok(Some(key)) = Key::of(p, self.view) else { return false };
        let state = scene.state.lock();
        state.capture.is_some_and(|c| c.serial == self.serial)
            && state
                .current
                .as_ref()
                .is_some_and(|c| c.script.key == key && c.effects.as_ref().is_none_or(|fx| fx.current(p, &scene.stage)))
            && self.groups == display_groups(p, &key)
    }
    pub fn restore(self, p: &Project) -> Result<()> {
        let scene = editor::state::<Scene>(p, self.id)?;
        let mut state = scene.state.lock();
        if state.capture.is_some_and(|c| c.serial == self.serial) {
            state.capture = None;
            state.dirty = true;
            scene.stage.viewport.changed();
        }
        Ok(())
    }
}

/// A still overrides the live pose only until readback. Orbit and explicit
/// cameras use the free view. Capture never changes the user's preference.
pub fn pause(cx: &TaskContext, view: u32, at: Option<f32>, through: bool) -> Result<Previous> {
    if at.is_some_and(|time| !time.is_finite()) {
        return Err(AppError::invalid("Invalid capture frame"));
    }
    let id = cx.read(|p| editor::lookup(p, EDITOR, view))?;
    let page = sync(cx, Sync { viewport: id, reload: false })?;
    cx.read(|p| {
        verify(p, view, id)?;
        let scene = editor::state::<Scene>(p, id)?;
        let key = Key::of(p, view)?;
        let mut state = scene.state.lock();
        if state.busy() || state.preview.is_some() || state.ticket != page.ticket {
            return Err(AppError::conflict("Another operation is using this cutscene preview"));
        }
        let current = state
            .current
            .as_ref()
            .filter(|c| key.as_ref() == Some(&c.script.key))
            .ok_or_else(|| AppError::not_found("No cut is open in the Cutscene Editor"))?;
        let frame = at.unwrap_or(state.frame).clamp(0., (current.script.frames - 1) as f32);
        let serial = state.capture_serial.wrapping_add(1);
        let previous = Previous {
            id,
            view,
            serial,
            groups: display_groups(p, &current.script.key),
            file: current.script.key.file.clone(),
            cut: current.script.key.at,
            frame,
            bounds: current.bounds(frame),
        };
        state.capture_serial = serial;
        state.capture = Some(owner::Still { serial, frame, through });
        state.dirty = true;
        scene.stage.viewport.changed();
        Ok(previous)
    })
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-cutscene/viewport", register)
}
