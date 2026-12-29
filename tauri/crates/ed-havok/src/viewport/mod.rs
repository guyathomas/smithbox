//! Behavior character viewer. A graph selection offers clip generators in
//! the same order as the outline. Playback, equipment, rendering settings
//! and the clip catalog use the preview services shared with the Model Editor.
mod plan;
mod selection;
mod stage;

use crate::{bank::BEHAVIOR, editor_ui};
use ed_map::scene::rendering::{self, Preview};
use ed_preview::{
    animation::{self, Controller},
    composition::{is_composite, CharacterFiles, Characters},
    wardrobe::{self, Dressing, NamedPart},
};
use parking_lot::Mutex;
use plan::{Intent, Last, Plan};
use sb_contract::{event::ViewChange, AppError, DocId, HistoryId, Project, Registry, Result, TaskContext};
use sb_render::{
    editor::{self, Assets},
    presenter::ViewportId,
    viewport_host::{Stage, ViewportOptions},
};
use sb_viewport::BoundingBox;
use serde::{Deserialize, Serialize};
use std::sync::{atomic::AtomicBool, Arc};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.query("behavior/viewport/characters", selection::list);
    r.task("behavior/viewport/open", |cx: TaskContext, args: Open| open_capture(&cx, args.view));
    r.task("behavior/viewport/sync", |cx: TaskContext, args: Sync| {
        draw(&cx, args, &Request::default()).map(|pair| pair.0)
    });
    r.edit("behavior/viewport/choose", choose);
}

#[derive(Default)]
struct State {
    last: Last,
    intent: Intent,
    serial: u64,
    outfit: Dressing,
    capture: Option<u64>,
    next_capture: u64,
}

struct Scene {
    view: u32,
    stage: Stage,
    assets: Arc<Assets>,
    preview: Arc<Preview>,
    player: Arc<Controller>,
    travel: AtomicBool,
    state: Mutex<State>,
    worker: Mutex<()>,
}

#[derive(Deserialize, TS)]
struct Open {
    view: u32,
}
#[derive(Deserialize, TS)]
struct Sync {
    viewport: ViewportId,
    reload: bool,
}
#[derive(Deserialize, TS)]
struct Choose {
    viewport: ViewportId,
    choice: BehaviorChoice,
}
#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
enum BehaviorChoice {
    Character { name: Option<String> },
    Clothes { outfit: Dressing },
    Play { animation: String },
    Frame,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct BehaviorPicture {
    docs: Vec<DocId>,
    character: Option<String>,
    loaded: bool,
    requested: Option<String>,
    missing: bool,
    clips: Vec<selection::Clip>,
    warning: Option<String>,
    composite: bool,
    outfit: Dressing,
    parts: Vec<NamedPart>,
}

fn choose(project: &mut Project, args: Choose) -> Result<()> {
    let scene = editor::state::<Scene>(project, args.viewport)?;
    let mut state = scene.state.lock();
    match args.choice {
        BehaviorChoice::Character { name } => {
            let name = name.map(|n| n.to_ascii_lowercase());
            if let Some(name) = name.as_deref() {
                selection::model_path(project, name)?;
            }
            state.intent.character = Some(name);
        }
        BehaviorChoice::Clothes { outfit } => {
            outfit.validate(&Characters::of(project)?)?;
            state.outfit = outfit
        }
        BehaviorChoice::Play { animation } => {
            if !state.last.clips.iter().any(|clip| clip.animation == animation) {
                return Err(AppError::conflict("The selected generator changed"));
            }
            state.intent.play = Some(animation)
        }
        BehaviorChoice::Frame => {
            if let Some(actor) = &state.last.actor {
                stage::frame(&scene.stage, actor)
            }
            return Ok(());
        }
    }
    state.capture = None;
    state.serial = state.serial.wrapping_add(1);
    drop(state);
    editor_ui::emit(project, HistoryId { editor: BEHAVIOR, view: scene.view }, ViewChange::Active);
    Ok(())
}

/// A temporary caller owns this lease and must release it.
pub fn open_capture(cx: &TaskContext, view: u32) -> Result<ViewportId> {
    let game = cx.read(|p| Ok(p.parts.get::<sb_project::project_model::ProjectModel>()?.descriptor.project_type))?;
    let options = ViewportOptions { editor: BEHAVIOR, game, grids: None, lights: Preview::lights(game) };
    let id = editor::open_view(cx, options, view, |stage, assets| {
        let scene = Arc::new(Scene {
            view,
            stage: stage.clone(),
            preview: Preview::new(stage, &assets),
            assets,
            player: Controller::new(stage),
            travel: AtomicBool::default(),
            state: Mutex::default(),
            worker: Mutex::default(),
        });
        (stage::Owner::new(scene.clone()), scene)
    })?;
    let linked = cx.edit(|p| {
        let scene = editor::state::<Scene>(p, id)?;
        animation::attach(p, id, &scene.player);
        rendering::attach(p, id, view, &scene.preview);
        Ok(id)
    });
    if linked.is_err() {
        let _ = cx.uncancellable().edit(|p| editor::release(p, id));
    }
    linked
}

#[derive(Default)]
struct Request {
    character: Option<String>,
    animation: Option<String>,
    time: Option<f32>,
    capture: bool,
}

fn draw(cx: &TaskContext, args: Sync, request: &Request) -> Result<(BehaviorPicture, Option<Previous>)> {
    let id = args.viewport;
    let scene = cx.read(|p| editor::state::<Scene>(p, id))?;
    let _worker = scene.worker.lock();
    cx.check()?;
    if request.capture && scene.state.lock().capture.is_some() {
        return Err(AppError::conflict("A behavior capture is in progress"));
    }
    let docs = scene.preview.sync(cx, args.reload, None)?;
    CharacterFiles::prepare_body(cx)?;
    let _changes = scene.stage.changes.start_load();
    loop {
        cx.check()?;
        let mut plan = cx.read(|p| {
            editor::check_open(p, id)?;
            Plan::of(p, &scene, args.reload, request)
        })?;
        let start = stage::prepare(cx, &scene, &mut plan, request)?;
        cx.check()?;
        let outcome = cx.read(|project| {
            editor::check_open(project, id)?;
            if !plan.still_current(project, &scene)? {
                return Ok(None);
            }
            let character = plan.item.name().map(str::to_owned);
            let composite = character.as_deref().is_some_and(is_composite);
            let parts = match plan.item.model.as_ref().filter(|_| composite) {
                Some(model) => wardrobe::describe(project, &model.appearance)?,
                None => vec![],
            };
            let answer = BehaviorPicture {
                docs: docs.clone(),
                character,
                loaded: plan.item.actor.is_some(),
                requested: plan.item.requested.clone(),
                missing: plan.item.missing,
                clips: plan.item.clips.clone(),
                warning: plan.item.warning.clone(),
                composite,
                outfit: plan.outfit.clone(),
                parts,
            };
            let capture = stage::install(&scene, plan, start, request, id)?;
            if request.capture {
                editor_ui::emit(project, HistoryId { editor: BEHAVIOR, view: scene.view }, ViewChange::Active);
            }
            Ok(Some((answer, capture)))
        })?;
        if let Some(outcome) = outcome {
            return Ok(outcome);
        }
    }
}

pub struct Previous {
    viewport: ViewportId,
    ticket: u64,
    token: animation::Ticket,
    resume: bool,
    target: u32,
    pub character: String,
    pub animation: Option<String>,
    pub time: Option<f32>,
    pub bounds: Option<BoundingBox>,
}

impl Previous {
    /// A transport edit, replacement, unload or newer request invalidates a capture.
    pub fn current(&self, project: &Project) -> bool {
        let Ok(scene) = editor::state::<Scene>(project, self.viewport) else { return false };
        let state = scene.state.lock();
        state.capture == Some(self.ticket) && scene.player.current(self.target, &self.token)
    }

    pub fn restore(self, project: &Project) -> Result<()> {
        let scene = editor::state::<Scene>(project, self.viewport)?;
        let mut state = scene.state.lock();
        if state.capture == Some(self.ticket) {
            state.capture = None;
            if let Some(actor) = state.last.actor.as_ref().filter(|a| a.target.id == self.target && self.resume) {
                scene.player.adjust(&actor.target, Some(&self.token), |animator| {
                    animator.set_playing(animator.duration() > 0.)
                });
            }
        }
        Ok(())
    }
}

/// Load the requested character or use the current one. Keep the chosen
/// character and clip after restoring transport, as the Behavior Editor does.
pub fn pause(
    cx: &TaskContext,
    view: u32,
    character: Option<String>,
    animation: Option<String>,
    time: Option<f32>,
) -> Result<Previous> {
    if time.is_some_and(|t| !t.is_finite()) {
        return Err(AppError::invalid("Invalid capture time"));
    }
    let viewport = cx.read(|p| editor::lookup(p, BEHAVIOR, view))?;
    let clean = |text: String| text.trim().to_owned();
    let request = Request {
        character: character.map(clean).filter(|s| !s.is_empty()).map(|s| s.to_ascii_lowercase()),
        animation: animation.map(clean).filter(|s| !s.is_empty()),
        time,
        capture: true,
    };
    draw(cx, Sync { viewport, reload: false }, &request)?
        .1
        .ok_or_else(|| AppError::not_found("No behavior character is loaded"))
}

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-havok/viewport", register)
}
