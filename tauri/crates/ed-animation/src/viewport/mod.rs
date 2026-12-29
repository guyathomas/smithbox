//! One live stage for the Animation Editor. The existing timeline owns
//! the playhead. A drag pauses it at its original key frame and publishes
//! a single undoable clip edit through the animation bank.
mod gizmo;
mod overlay;
mod owner;
mod prepare;

use crate::bank::{self, EDITOR};
use ed_map::scene::rendering::{self, Preview};
use ed_preview::{
    composition::{CharacterFiles, Characters},
    wardrobe::{self, Dressing, NamedPart},
};
use owner::{Owner, State};
use parking_lot::Mutex;
use prepare::{Key, Pending};
use sb_contract::{event::ViewChange, AppError, DocId, Project, ProjectId, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_render::{
    editor::{self, Assets},
    presenter::ViewportId,
    viewport_host::{Stage, ViewportOptions},
};
use sb_viewport::{BoundingBox, GridEditor};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    r.task("animation/viewport/open", |cx: TaskContext, (): ()| open_capture(&cx));
    r.task("animation/viewport/sync", sync);
    r.edit("animation/viewport/pose", pose);
    r.edit("animation/viewport/choose", choose);
    r.edit("animation/viewport/frame", |p, id| {
        let scene = editor::state::<Scene>(p, id)?;
        if let Some(bounds) = scene.state.lock().bounds() {
            owner::frame(&scene.stage, bounds)
        }
        Ok(())
    });
}

#[derive(Clone, Copy, Deserialize, TS, PartialEq)]
struct Transition {
    clip: u32,
    before: u32,
    frames: usize,
    blend: usize,
}

#[derive(Default, Clone, PartialEq)]
struct Choices {
    dressing: Dressing,
    transition: Option<Transition>,
}

struct Scene {
    project: ProjectId,
    stage: Stage,
    assets: Arc<Assets>,
    preview: Arc<Preview>,
    choices: Mutex<Choices>,
    state: Mutex<State>,
    worker: Mutex<()>,
}

#[derive(Deserialize, TS)]
struct Sync {
    viewport: ViewportId,
    reload: bool,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct AnimationPicture {
    docs: Vec<DocId>,
    ticket: u32,
    clip: Option<u32>,
    model: Option<String>,
    loaded: bool,
    rigged: bool,
    frames: usize,
    frame_duration: f32,
    lead: usize,
    blend: usize,
    hold: Option<i32>,
    warning: Option<String>,
    comparison_missing: bool,
    composite: bool,
    outfit: Dressing,
    parts: Vec<NamedPart>,
}

#[derive(Deserialize, TS)]
struct Pose {
    viewport: ViewportId,
    ticket: u32,
    clip: u32,
    at: f32,
    scale: f32,
}

#[derive(Deserialize, TS)]
struct Choose {
    viewport: ViewportId,
    choice: AnimationChoice,
}

#[derive(Deserialize, TS)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
enum AnimationChoice {
    Clothes { outfit: Dressing },
    Transition { preview: Option<Transition> },
    Ik { reach: bool, keep_end: bool },
}

fn choose(p: &mut Project, args: Choose) -> Result<()> {
    let scene = editor::state::<Scene>(p, args.viewport)?;
    match args.choice {
        AnimationChoice::Clothes { outfit } => {
            outfit.validate(&Characters::of(p)?)?;
            scene.choices.lock().dressing = outfit
        }
        AnimationChoice::Transition { preview } => {
            if let Some(t) = preview {
                let open = bank::opened(p)?;
                if open.selected().is_none_or(|s| s.id != t.clip) {
                    return Ok(());
                }
                open.source(t.before)?;
            }
            let mut choices = scene.choices.lock();
            if choices.transition == preview {
                return Ok(());
            }
            choices.transition = preview
        }
        AnimationChoice::Ik { reach, keep_end } => {
            scene.state.lock().ik = gizmo::Ik { reach, keep_end };
            return Ok(());
        }
    }
    bank::emit(p, ViewChange::Active);
    Ok(())
}

fn pose(p: &mut Project, args: Pose) -> Result<()> {
    let scene = editor::state::<Scene>(p, args.viewport)?;
    let mut state = scene.state.lock();
    if args.ticket != state.ticket || state.current.as_ref().and_then(|c| c.key.clip) != Some(args.clip) {
        return Ok(());
    }
    if !args.at.is_finite() || !args.scale.is_finite() {
        return Err(AppError::invalid("Invalid playback position"));
    }
    state.held = None;
    state.scale = args.scale.clamp(0.25, 8.);
    let end =
        state.current.as_ref().and_then(|c| c.motion.as_ref()).map_or(0, |m| m.edited.frame_count().saturating_sub(1));
    let at = args.at.clamp(0., end as f32);
    if state.at != at {
        state.at = at;
        if state.capture.is_none() {
            state.dirty = true;
            scene.stage.viewport.changed();
        }
    }
    Ok(())
}

/// The caller owns this lease. Release it after a temporary capture.
pub fn open_capture(cx: &TaskContext) -> Result<ViewportId> {
    let project = cx.project()?;
    let game = cx.read(|p| Ok(p.parts.get::<ProjectModel>()?.descriptor.project_type))?;
    let options =
        ViewportOptions { editor: EDITOR, game, grids: Some(GridEditor::Animation), lights: Preview::lights(game) };
    let id = editor::open(cx, options, |stage, assets| {
        let scene = Arc::new(Scene {
            project,
            stage: stage.clone(),
            preview: Preview::new(stage, &assets),
            assets,
            choices: Mutex::default(),
            state: Mutex::new(State::new()),
            worker: Mutex::default(),
        });
        (Owner::new(scene.clone()), scene)
    })?;
    let linked = cx.edit(|p| {
        let scene = editor::state::<Scene>(p, id)?;
        rendering::attach(p, id, 0, &scene.preview);
        Ok(id)
    });
    if linked.is_err() {
        let _ = cx.uncancellable().edit(|p| editor::release(p, id));
    }
    linked
}

fn sync(cx: TaskContext, args: Sync) -> Result<AnimationPicture> {
    let scene = cx.read(|p| editor::state::<Scene>(p, args.viewport))?;
    let _guard = scene.worker.lock();
    let docs = scene.preview.sync(&cx, args.reload, None)?;
    CharacterFiles::prepare_body(&cx)?;
    loop {
        cx.check()?;
        let choices = scene.choices.lock().clone();
        let (key, character) = cx.read(|p| {
            editor::check_open(p, args.viewport)?;
            let key = Key::of(p, &choices.dressing, choices.transition)?;
            Ok((key, bank::opened(p).ok().map(|o| o.character.clone())))
        })?;
        let changed = args.reload || scene.state.lock().current.as_ref().map(|item| &item.key) != key.as_ref();
        let prepared = if changed {
            match (&key, character) {
                (Some(key), Some(character)) => {
                    let _loading = scene.stage.changes.start_load();
                    Some(Pending::load(&cx, &scene, key.clone(), character, args.reload))
                }
                _ => None,
            }
        } else {
            None
        };
        cx.check()?;
        let picture = cx.read(|p| {
            editor::check_open(p, args.viewport)?;
            if *scene.choices.lock() != choices || Key::of(p, &choices.dressing, choices.transition)? != key {
                return Ok(None);
            }
            let mut state = scene.state.lock();
            if changed {
                state.install(&scene.stage, prepared.transpose()?)?
            }
            let current = state.current.as_ref();
            let key = current.map(|c| &c.key);
            let motion = current.and_then(|c| c.motion.as_ref());
            let parts = if let Some(key) = key { wardrobe::describe(p, key.appearance())? } else { vec![] };
            let mut docs = docs.clone();
            if let Some(key) = key {
                docs.extend(key.docs())
            }
            Ok(Some(AnimationPicture {
                docs,
                ticket: state.ticket,
                clip: key.and_then(|k| k.clip),
                model: current.map(|c| c.character.name.clone()),
                loaded: current.is_some_and(|c| c.actor.is_some()),
                rigged: state.ready(),
                frames: motion.map_or(0, |m| m.edited.frame_count()),
                frame_duration: motion.map_or(1. / 30., |m| m.edited.frame_duration),
                lead: motion.map_or(0, |m| m.lead),
                blend: motion.map_or(0, |m| m.blend),
                hold: state.held,
                comparison_missing: motion.is_some_and(|m| m.comparison_missing),
                warning: current.and_then(|c| c.warning.clone()),
                composite: key.is_some_and(Key::composite),
                outfit: choices.dressing,
                parts,
            }))
        })?;
        if let Some(picture) = picture {
            scene.stage.viewport.changed();
            return Ok(picture);
        }
    }
}

pub fn synchronize(cx: &TaskContext) -> Result<Option<BoundingBox>> {
    let viewport = cx.read(|p| editor::lookup(p, EDITOR, 0))?;
    sync(cx.clone(), Sync { viewport, reload: false })?;
    cx.read(|p| {
        let scene = editor::state::<Scene>(p, viewport)?;
        let bounds = scene.state.lock().bounds();
        Ok(bounds)
    })
}

pub struct Previous {
    viewport: ViewportId,
    key: Key,
    ticket: u32,
    serial: u64,
    pub frame: i32,
    pub frames: i32,
}
impl Previous {
    /// The timeline can keep running during a still. A new clip, edit or
    /// transition supersedes it even if the owner hasn't drawn again yet.
    pub fn current(&self, p: &Project) -> bool {
        let Ok(scene) = editor::state::<Scene>(p, self.viewport) else {
            return false;
        };
        let choices = scene.choices.lock();
        let Ok(Some(key)) = Key::of(p, &choices.dressing, choices.transition) else {
            return false;
        };
        let state = scene.state.lock();
        key == self.key && state.ticket == self.ticket && state.capture.is_some() && state.serial == self.serial
    }

    pub fn restore(self, p: &Project) -> Result<()> {
        let scene = editor::state::<Scene>(p, self.viewport)?;
        let mut state = scene.state.lock();
        if state.capture.is_some() && self.serial == state.serial {
            state.capture = None;
            state.dirty = true;
            scene.stage.viewport.changed();
        }
        Ok(())
    }
}

pub fn pause(p: &Project, frame: Option<i32>) -> Result<Previous> {
    let viewport = editor::lookup(p, EDITOR, 0)?;
    let scene = editor::state::<Scene>(p, viewport)?;
    let choices = scene.choices.lock();
    let key =
        Key::of(p, &choices.dressing, choices.transition)?.ok_or_else(|| AppError::not_found("Select a clip first"))?;
    let mut state = scene.state.lock();
    if state.capture.is_some() {
        return Err(AppError::conflict("An animation capture is in progress"));
    }
    let item = state.current.as_ref().filter(|c| c.key == key).ok_or_else(|| AppError::conflict("The clip changed"))?;
    if item.actor.is_none() {
        return Err(AppError::not_found("Character model not found"));
    }
    // A model with no selected clip is captured in its bind pose.
    let (frames, lead) = match &item.motion {
        Some(motion) => ((motion.edited.frame_count() - motion.lead) as i32, motion.lead as i32),
        None if key.clip.is_none() => (0, 0),
        None => return Err(AppError::not_found("Select a readable clip first")),
    };
    let frame =
        frame.unwrap_or_else(|| (state.at.round_ties_even() as i32).saturating_sub(lead)).clamp(0, (frames - 1).max(0));
    state.capture = Some(frame + lead);
    state.serial = state.serial.wrapping_add(1);
    state.dirty = true;
    scene.stage.viewport.changed();
    Ok(Previous { viewport, key, ticket: state.ticket, serial: state.serial, frame, frames })
}

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-animation/viewport", register)
}
