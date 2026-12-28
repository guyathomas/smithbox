//! An FX editor view has its own transport and live instance. Resolve and
//! upload the effect on a worker, then replace it in one frame. No FX file is
//! read, compiled or changed on the render thread.
pub mod capture;
mod debug;
mod owner;
mod playback;
mod shapes;

use ed_map::scene::rendering::{self, Preview};
use parking_lot::{Mutex, RwLock};
use sb_contract::{AppError, DocId, Project, Registry, Result, TaskContext};
use sb_fxmodel::fx_model::{FxEffect, ItemId};
use sb_project::project_model::ProjectModel;
use sb_render::{
    debug_primitives::PrimitiveProxy,
    editor::{self, Assets},
    presenter::ViewportId,
    viewport_host::{Stage, ViewportOptions},
};
use sb_settings::Settings;
use sb_viewport::{BoundingBox, GridEditor};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};
use ts_rs::TS;

use crate::core::EDITOR;
use crate::display::{Library, Stats};
use crate::ui_list::FxViews;
use playback::{FxControl, Playback};

pub fn register(r: &mut Registry) {
    r.service::<dyn sb_render::fx::effects::Provider>(Arc::new(crate::display::Provider));
    r.task("fx/viewport/open", open);
    r.task("fx/viewport/sync", sync);
    r.edit("fx/viewport/control", control);
    r.query("fx/viewport/status", status);
}

#[derive(Deserialize, TS)]
struct OpenFxViewport {
    view: u32,
}

#[derive(Deserialize, TS)]
struct DrawFx {
    viewport: ViewportId,
    reload: bool,
}

#[derive(Deserialize, TS)]
struct ControlFx {
    viewport: ViewportId,
    action: FxControl,
}

#[derive(Serialize, TS, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct FxPicture {
    doc: Option<DocId>,
    effect: Option<i32>,
    nodes: usize,
    shapes: usize,
    state: usize,
    states: usize,
    untyped: usize,
    unmapped: Vec<(String, usize)>,
    missing: Vec<String>,
    preview_params: Vec<DocId>,
}

#[derive(Serialize, TS, Default, Clone)]
#[serde(rename_all = "camelCase")]
struct FxStatus {
    time: f32,
    playing: bool,
    external: Vec<(i32, f32)>,
    state: i32,
    finished: bool,
    terminated: bool,
    nodes: usize,
    particles: usize,
    volumes: usize,
    cap: Option<(usize, usize)>,
    proxy_missing: bool,
    markers: usize,
    selected: bool,
    stats: Stats,
    error: Option<String>,
}

struct Scene {
    preview: Arc<Preview>,
    stage: Stage,
    assets: Arc<Assets>,
    view: u32,
    loading: Mutex<()>,
    current: RwLock<Option<Arc<Prepared>>>,
    playback: Mutex<Playback>,
    report: RwLock<(FxStatus, Option<BoundingBox>)>,
}

struct Prepared {
    key: Key,
    library: Arc<Library>,
    effect: i32,
    picture: FxPicture,
    bounds: BoundingBox,
    full_bounds: BoundingBox,
    _wires: Vec<PrimitiveProxy>,
}

#[derive(Clone, PartialEq, Eq)]
struct Key {
    doc: DocId,
    revision: u32,
    selected: Option<ItemId>,
    hidden: HashSet<ItemId>,
    state: usize,
    shapes: bool,
    axes: bool,
}

struct Snapshot {
    key: Key,
    effect: Arc<FxEffect>,
    id: i32,
}

impl Snapshot {
    fn of(project: &Project, view: u32) -> Result<Option<Self>> {
        let Some(entry) = FxViews::shown(project, view)? else { return Ok(None) };
        let Some(effect) = entry.effect() else { return Ok(None) };
        let state = project.parts.get::<FxViews>()?.get(view)?;
        let settings = project.shared.get::<Settings>();
        let fx = &settings.fx_editor;
        let doc = entry.id();
        let key = Key {
            doc,
            revision: entry.revision(),
            selected: state.item().and_then(|item| shapes::owner(effect, item)),
            hidden: state.tree.hidden.iter().filter_map(|&(id, item)| (id == doc).then_some(item)).collect(),
            state: state.tree.state,
            shapes: fx.FxEditor_Viewport_Display_Emitter_Shapes,
            axes: fx.FxEditor_Viewport_Display_Node_Axes,
        };
        Ok(Some(Self { key, effect: effect.clone(), id: entry.effect_id() }))
    }
    fn prepare(self, cx: &TaskContext, scene: &Scene, params: Vec<DocId>, reload: bool) -> Result<Prepared> {
        let Self { key, effect, id } = self;
        let library = Library::selected(cx, &scene.stage, &scene.assets, key.doc, reload)?;
        let Some(def) = library.effect(id) else {
            return Err(AppError::refused(format!("Could not display f{id}. {}", library.missing().join(", "))));
        };
        let states = effect.states().len();
        let state = key.state.min(states.saturating_sub(1));
        let shapes = shapes::Shapes::build(&effect, key.selected, state, key.shapes, key.axes);
        let picture = FxPicture {
            doc: Some(key.doc),
            effect: Some(id),
            nodes: shapes.nodes,
            shapes: shapes.shapes,
            state,
            states,
            untyped: def.untyped_actions,
            unmapped: def.unmapped.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            missing: library.missing().to_vec(),
            preview_params: params,
        };
        let bounds = debug::frame(shapes.lines.bounds(), false);
        let full_bounds = if key.shapes && key.axes {
            bounds
        } else {
            // Manual framing includes every emitter even while helper layers are hidden.
            debug::frame(shapes::Shapes::build(&effect, None, state, true, true).lines.bounds(), false)
        };
        let wires = shapes.lines.draw(&scene.stage)?;
        Ok(Prepared { key, library, effect: id, picture, bounds, full_bounds, _wires: wires })
    }
}

/// A disconnected viewport for one capture when no panel is mounted.
/// The caller owns this lease and releases it with editor::release.
pub fn open_capture(cx: &TaskContext, view: u32) -> Result<ViewportId> {
    open(cx.clone(), OpenFxViewport { view })
}

fn open(cx: TaskContext, args: OpenFxViewport) -> Result<ViewportId> {
    let game = cx.read(|p| {
        p.parts.get::<FxViews>()?.get(args.view)?;
        Ok(p.parts.get::<ProjectModel>()?.profile.project_type)
    })?;
    let options = ViewportOptions { editor: EDITOR, game, grids: Some(GridEditor::Fx), lights: Preview::lights(game) };
    let id = editor::open_view(&cx, options, args.view, |stage, assets| {
        let scene = Arc::new(Scene {
            preview: Preview::new(stage, &assets),
            stage: stage.clone(),
            assets,
            view: args.view,
            loading: Mutex::default(),
            current: RwLock::default(),
            playback: Mutex::default(),
            report: RwLock::default(),
        });
        (owner::Owner::new(scene.clone()), scene)
    })?;
    let linked = cx.edit(|p| {
        let scene = editor::state::<Scene>(p, id)?;
        p.parts.get::<FxViews>()?.get(scene.view)?;
        rendering::attach(p, id, scene.view, &scene.preview);
        Ok(id)
    });
    if linked.is_err() {
        let _ = cx.uncancellable().edit(|p| editor::release(p, id));
    }
    linked
}

fn sync(cx: TaskContext, args: DrawFx) -> Result<FxPicture> {
    let scene = cx.read(|p| editor::state::<Scene>(p, args.viewport))?;
    let _sync = scene.loading.lock();
    cx.check()?;
    let present = scene.current.read().clone();
    let Some(snapshot) = cx.read(|p| Snapshot::of(p, scene.view))? else {
        *scene.current.write() = None;
        *scene.report.write() = Default::default();
        scene.stage.viewport.changed();
        return Ok(FxPicture::default());
    };
    let params = scene.preview.sync(&cx, args.reload, None)?;
    let same = present.as_ref().is_some_and(|old| old.key.doc == snapshot.key.doc);
    if !args.reload {
        if let Some(old) =
            present.as_ref().filter(|old| old.key == snapshot.key && old.picture.preview_params == params)
        {
            if cx.read(|p| Ok(old.library.is_current(p)))? {
                scene.stage.viewport.changed();
                return Ok(old.picture.clone());
            }
        }
    }
    let _load = scene.stage.changes.start_load();
    let prepared = Arc::new(snapshot.prepare(&cx, &scene, params, args.reload)?);
    cx.read(|p| {
        if !prepared.library.is_current(p) || !Snapshot::of(p, scene.view)?.is_some_and(|now| now.key == prepared.key) {
            return Err(AppError::conflict("The selected effect changed during preview."));
        }
        let mut current = scene.current.write();
        if !same {
            scene.playback.lock().reset();
            *scene.report.write() = Default::default();
            if p.shared.get::<Settings>().fx_editor.FxEditor_Viewport_Auto_Frame {
                editor::frame(&scene.stage.viewport, prepared.bounds);
            }
        }
        *current = Some(prepared.clone());
        Ok(())
    })?;
    scene.stage.viewport.changed();
    Ok(prepared.picture.clone())
}

fn control(project: &mut Project, args: ControlFx) -> Result<()> {
    let scene = editor::state::<Scene>(project, args.viewport)?;
    if let FxControl::Frame { selected } = args.action {
        let selection = scene.report.read().1.filter(|_| selected);
        if let Some(bounds) =
            selection.map(|b| debug::frame(b, true)).or_else(|| scene.current.read().as_ref().map(|p| p.full_bounds))
        {
            editor::frame(&scene.stage.viewport, bounds);
        }
    } else {
        scene.playback.lock().change(args.action, &project.shared.get::<Settings>().fx_editor)?;
    }
    scene.stage.viewport.changed();
    Ok(())
}

fn status(project: &Project, id: ViewportId) -> Result<FxStatus> {
    let scene = editor::state::<Scene>(project, id)?;
    let mut status = scene.report.read().0.clone();
    let playback = scene.playback.lock();
    status.time = playback.time;
    status.playing = playback.playing;
    status.external = playback.values.iter().map(|(&id, &value)| (id, value)).collect();
    Ok(status)
}
