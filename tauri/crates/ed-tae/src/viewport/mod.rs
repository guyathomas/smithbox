//! One scene and timeline transport for each numbered Time Act view.
//! Selection, graph edits and clothing changes all prepare immutable
//! inputs before the presentation thread accepts a pose.
pub(crate) mod combo;
mod details;
mod effects;
mod magic;
mod media;
mod prepare;
mod rumble;
mod snapshot;
mod sound;
mod state;

use crate::{
    tae_data::{TimeActBanks, EDITOR},
    tae_edit::TimeActViews,
};
use ed_map::scene::rendering::{self, Frame, Preview};
use ed_preview::{
    composition::{CharacterFiles, Characters, Hand},
    wardrobe::{self, Dressing, MaskChoice, MaskRows, NamedPart},
};
use parking_lot::Mutex;
use prepare::Pending;
use sb_contract::{AppError, DocId, Project, Registry, Result, TaskContext};
use sb_io::Vector3;
use sb_project::project_model::ProjectModel;
use sb_render::{
    editor::{self, Assets},
    presenter::{Change, ViewportId},
    viewport_host::{Stage, Surroundings, ViewportOptions, ViewportOwner},
};
use sb_settings::{Settings, ViewportSettings};
use sb_viewport::{GridEditor, ViewportCamera};
use serde::{Deserialize, Serialize};
use snapshot::{Choices, Key, Snapshot};
use state::{State, TaeAction, TaeStatus};
use std::{sync::Arc, time::Instant};
use ts_rs::TS;

pub fn register(r: &mut Registry) {
    combo::register(r);
    r.task("tae/viewport/open", open);
    r.task("tae/viewport/sync", sync);
    r.query("tae/viewport/status", |p, id| {
        let scene = editor::state::<Scene>(p, id)?;
        let status = scene.state.lock().status(&p.shared.get::<Settings>().time_act_editor);
        Ok(status)
    });
    r.edit("tae/viewport/control", control);
    r.edit("tae/viewport/choose", choose);
    r.query("tae/viewport/models", |p, (): ()| {
        let banks = p.parts.get::<TimeActBanks>()?;
        Ok(banks
            .model_sources()
            .filter(|s| s.model.is_some())
            .map(|s| Model { id: s.uid, name: s.name.clone() })
            .collect::<Vec<_>>())
    });
    r.query("tae/viewport/materials", |p, (): ()| Ok(crate::playback::floor::Floors::of(p).materials()));
    r.query("tae/viewport/spells", |p, (): ()| {
        let rows = ed_projectile::projectile_sim::ProjectileParams::of(p)
            .ok()
            .and_then(|params| params.spells())
            .map(|s| {
                s.param().rows().iter().map(|row| (row.id, row.name.clone().unwrap_or_default())).collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Ok(rows)
    });
    r.query("tae/viewport/masks", |p, id| {
        let scene = editor::state::<Scene>(p, id)?;
        let name = scene.state.lock().current.as_ref().and_then(|s| s.key.subject.as_ref()).map(|s| s.name.clone());
        match name {
            Some(name) => MaskRows::of(p, &name),
            None => Ok(MaskRows::Missing),
        }
    });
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
struct Control {
    viewport: ViewportId,
    animation: Option<u32>,
    action: TaeAction,
}
#[derive(Deserialize, TS)]
struct Choose {
    viewport: ViewportId,
    choice: TaeChoice,
}
#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
enum TaeChoice {
    Variable { name: String, value: f32 },
    ResetVariables,
    Clothes { outfit: Dressing },
    Mask { row: Option<MaskChoice> },
    Model { source: Option<u32> },
}
#[derive(Serialize, TS)]
struct Model {
    id: u32,
    name: String,
}
#[derive(Serialize, TS)]
struct Caption {
    id: u32,
    text: String,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct TaePicture {
    spell_param: Option<String>,
    magic_status: String,
    effects_available: bool,
    sounds_available: bool,
    status: TaeStatus,
    source: Option<u32>,
    docs: Vec<DocId>,
    model: Option<String>,
    override_id: Option<u32>,
    outfit: Dressing,
    mask: Option<MaskChoice>,
    parts: Vec<NamedPart>,
    animation: Option<String>,
    composite: bool,
    states: Vec<(i32, String)>,
    captions: Vec<Caption>,
    behavior: Option<details::Behavior>,
    has_clip: bool,
    loaded: bool,
    warning: Option<String>,
}

impl TaePicture {
    fn of(p: &Project, scene: &Scene, choices: Choices, mut docs: Vec<DocId>) -> Result<Self> {
        let state = scene.state.lock();
        let current =
            state.current.as_ref().ok_or_else(|| AppError::conflict("The view changed during playback preparation"))?;
        let take = current.take.as_ref();
        let key = &current.key;
        let subject = current.subject.as_ref();
        let options = p.shared.get::<Settings>();
        let status = state.status(&options.time_act_editor);
        let parts = match &key.subject {
            Some(s) => wardrobe::describe(p, &s.appearance)?,
            None => vec![],
        };
        let mut captions = vec![];
        if let Some(take) = take {
            for event in &take.events.0 {
                if let Some(visual) = current.visuals.get(&event.uid) {
                    captions.push(Caption { id: event.uid, text: visual.status.clone() });
                }
            }
        }
        docs.extend(key.docs());
        Ok(Self {
            status,
            source: key.source,
            docs,
            spell_param: ed_projectile::projectile_sim::ProjectileParams::of(p)
                .ok()
                .and_then(|params| params.spells())
                .map(|s| s.name.clone()),
            magic_status: crate::playback::resolve::Params::of(p).magic(
                &p.shared.get::<sb_settings::Localization>(),
                options.time_act_editor.TimeActEditor_Cast_Magic_ID,
                options.time_act_editor.TimeActEditor_Cast_Magic_Charged,
            ),
            effects_available: key.media.available,
            sounds_available: key.media.audio.is_some(),
            model: key.subject.as_ref().map(|s| s.name.clone()),
            override_id: choices.model,
            outfit: choices.clothes,
            mask: key.mask,
            parts,
            animation: take.map(|t| t.name.clone()),
            states: details::states(p, current),
            composite: key.subject.as_ref().is_some_and(|s| ed_preview::composition::is_composite(&s.name)),
            captions,
            behavior: current.behavior.as_ref().map(|e| details::Behavior::of(e, !key.variables.is_empty())),
            has_clip: take.and_then(|t| t.clip()).is_some(),
            loaded: subject.is_some(),
            warning: current.warning.clone().or_else(|| subject.and_then(|s| s.warning.clone())),
        })
    }
}

struct Scene {
    view: u32,
    stage: Stage,
    assets: Arc<Assets>,
    preview: Arc<Preview>,
    worker: Mutex<()>,
    choices: Mutex<Choices>,
    state: Mutex<State>,
}

struct Owner {
    scene: Arc<Scene>,
    environment: Frame,
    lights: Vec<sb_render::scene_pipeline::SceneLight>,
}

impl ViewportOwner for Owner {
    type Target = ();
    fn surroundings(&self, _eye: Vector3, _settings: &ViewportSettings) -> Surroundings<'_> {
        Surroundings { lights: &self.lights, ..self.environment.surroundings() }
    }
    fn advance(&mut self, now: Instant, camera: &mut ViewportCamera, settings: &ViewportSettings) -> Change {
        let scene = &self.scene;
        let mut state = scene.state.lock();
        let change = state.advance(scene, now, &camera.view(settings));
        camera.shake = state.media.shake;
        self.lights.clear();
        state.media.lights(&mut self.lights);
        drop(state);
        if self.environment.refresh(&scene.preview) && change == Change::None {
            Change::Still
        } else {
            change
        }
    }
}

fn open(cx: TaskContext, args: Open) -> Result<ViewportId> {
    let game = cx.read(|p| {
        p.parts.get::<TimeActViews>()?.get(args.view)?;
        Ok(p.parts.get::<ProjectModel>()?.descriptor.project_type)
    })?;
    let options =
        ViewportOptions { editor: EDITOR, game, grids: Some(GridEditor::TimeAct), lights: Preview::lights(game) };
    let id = editor::open_view(&cx, options, args.view, |stage, assets| {
        let scene = Arc::new(Scene {
            view: args.view,
            preview: Preview::new(stage, &assets),
            stage: stage.clone(),
            assets,
            worker: Mutex::default(),
            choices: Mutex::default(),
            state: Mutex::default(),
        });
        (Owner { scene: scene.clone(), environment: Frame::default(), lights: vec![] }, scene)
    })?;
    let linked = cx.edit(|p| {
        let scene = editor::state::<Scene>(p, id)?;
        p.parts.get::<TimeActViews>()?.get(args.view)?;
        rendering::attach(p, id, args.view, &scene.preview);
        Ok(id)
    });
    if linked.is_err() {
        let _ = cx.uncancellable().edit(|p| editor::release(p, id));
    }
    linked
}

fn sync(cx: TaskContext, args: Sync) -> Result<TaePicture> {
    let scene = cx.read(|p| editor::state::<Scene>(p, args.viewport))?;
    let _guard = scene.worker.lock();
    let docs = scene.preview.sync(&cx, args.reload, None)?;
    CharacterFiles::prepare_body(&cx)?;
    loop {
        cx.check()?;
        let choices = scene.choices.lock().clone();
        let snapshot = cx.read(|p| {
            let key = Key::of(p, scene.view, &choices)?;
            let state = scene.state.lock();
            if !args.reload
                && !state.combo.as_ref().is_some_and(combo::Running::selecting)
                && state.current.as_ref().is_some_and(|current| current.key == key)
                && state.media.current(p, &scene.stage)
            {
                return Ok(None);
            }
            drop(state);
            Snapshot::read(p, key).map(Some)
        })?;
        let pending = if let Some(snapshot) = snapshot {
            let _load = scene.stage.changes.start_load();
            Some(Pending::load(&cx, &scene, snapshot, args.reload)?)
        } else {
            None
        };
        cx.check()?;
        let published = cx.read(|p| {
            editor::check_open(p, args.viewport)?;
            if *scene.choices.lock() != choices {
                return Ok(None);
            }
            let key = Key::of(p, scene.view, &choices)?;
            let mut state = scene.state.lock();
            if let Some(prepared) = pending {
                if key != prepared.prepared.key || !prepared.media.current(p, &scene.stage) {
                    return Ok(None);
                }
                let changed = prepared.replacement
                    || state.current.as_ref().is_none_or(|old| {
                        !old.key.matches_transport(&key)
                            || old.take.as_ref().map(|t| (t.frame_duration(), t.duration()))
                                != prepared.prepared.take.as_ref().map(|t| (t.frame_duration(), t.duration()))
                    });
                state.install(&scene, prepared, &p.shared.get::<Settings>().time_act_editor);
                if changed {
                    TimeActViews::playback_changed(p, scene.view);
                }
            } else {
                if state.combo.as_ref().is_some_and(combo::Running::selecting)
                    || state.current.as_ref().is_none_or(|current| current.key != key)
                    || !state.media.current(p, &scene.stage)
                {
                    return Ok(None);
                }
                state.refresh();
            }
            drop(state);
            TaePicture::of(p, &scene, choices, docs.clone()).map(Some)
        })?;
        if let Some(picture) = published {
            scene.stage.viewport.changed();
            return Ok(picture);
        }
    }
}

fn control(p: &mut Project, args: Control) -> Result<TaeStatus> {
    let scene = editor::state::<Scene>(p, args.viewport)?;
    let mut state = scene.state.lock();
    if state.current.as_ref().and_then(|c| c.key.animation) != args.animation {
        return Err(AppError::conflict("The current animation changed"));
    }
    let moves = matches!(
        &args.action,
        TaeAction::Play { .. } | TaeAction::Stop | TaeAction::Step { .. } | TaeAction::Seek { .. }
    );
    state.control(&scene, args.action)?;
    if moves {
        state.changed();
    }
    scene.stage.viewport.changed();
    Ok(state.status(&p.shared.get::<Settings>().time_act_editor))
}

fn choose(p: &mut Project, args: Choose) -> Result<()> {
    let scene = editor::state::<Scene>(p, args.viewport)?;
    let mut choices = scene.choices.lock();
    match args.choice {
        TaeChoice::Variable { name, value } => {
            details::validate(scene.state.lock().current.as_ref(), &name, value)?;
            choices.variables.set(&name, value);
        }
        TaeChoice::ResetVariables => choices.variables.clear(),
        TaeChoice::Clothes { outfit } => {
            outfit.validate(&Characters::of(p)?)?;
            choices.clothes = outfit;
        }
        TaeChoice::Mask { row } => {
            let state = scene.state.lock();
            let model = state
                .current
                .as_ref()
                .and_then(|c| c.key.subject.as_ref())
                .ok_or_else(|| AppError::not_found("Select a model first"))?;
            if let Some(row) = row {
                row.masks(p, &model.name)?;
            }
            choices.mask = row.map(|row| (model.source, row));
        }
        TaeChoice::Model { source } => {
            if let Some(uid) = source {
                if p.parts.get::<TimeActBanks>()?.source(uid)?.model.is_none() {
                    return Err(AppError::not_found("The source has no model"));
                }
            }
            choices.model = source;
        }
    }
    drop(choices);
    TimeActViews::playback_changed(p, scene.view);
    Ok(())
}

/// The property grid resolves the same weapon variation as the event simulation.
pub(crate) fn weapon(p: &Project, view: u32, name: &str, hand: Hand) -> Option<i32> {
    let id = editor::lookup(p, EDITOR, view).ok()?;
    let scene = editor::state::<Scene>(p, id).ok()?;
    let state = scene.state.lock();
    let model = state.current.as_ref()?.key.subject.as_ref()?;
    if !model.name.eq_ignore_ascii_case(name) {
        return None;
    }
    model.appearance.parts.iter().find(|p| p.hand == Some(hand))?.weapon
}

pub(crate) fn timing(p: &Project, view: u32, animation: u32) -> Option<(f32, f32)> {
    let viewport = editor::lookup(p, EDITOR, view).ok()?;
    let scene = editor::state::<Scene>(p, viewport).ok()?;
    let state = scene.state.lock();
    let take = state.take().filter(|t| t.uid == animation)?;
    Some((take.frame_duration(), take.duration()))
}

/// The caller owns the returned lease and must release it after capture.
pub fn open_capture(cx: &TaskContext, view: u32) -> Result<ViewportId> {
    open(cx.clone(), Open { view })
}

/// Reconcile pending selection and document changes before a capture.
pub fn synchronize(cx: &TaskContext, view: u32) -> Result<Option<sb_viewport::BoundingBox>> {
    let viewport = cx.read(|p| editor::lookup(p, EDITOR, view))?;
    sync(cx.clone(), Sync { viewport, reload: false })?;
    cx.read(|p| {
        let scene = editor::state::<Scene>(p, viewport)?;
        let choices = scene.choices.lock();
        let key = Key::of(p, view, &choices)?;
        let state = scene.state.lock();
        let current = state
            .current
            .as_ref()
            .filter(|current| current.key == key)
            .ok_or_else(|| AppError::conflict("The animation changed during playback setup"))?;
        Ok(current.subject.as_ref().and_then(|s| s.actor.bounds()))
    })
}

pub struct Previous {
    pub time: f32,
    viewport: ViewportId,
    key: Key,
    revision: u64,
    rig_revision: u64,
    clock: crate::playback::Clock,
}

impl Previous {
    /// A late readback must still depict the requested take, rig and time.
    pub fn current(&self, p: &Project) -> bool {
        let Ok(scene) = editor::state::<Scene>(p, self.viewport) else {
            return false;
        };
        let choices = scene.choices.lock();
        if !Key::of(p, scene.view, &choices).is_ok_and(|key| key == self.key) {
            return false;
        }
        let state = scene.state.lock();
        state.capturing && state.revision == self.revision && state.rig_revision == self.rig_revision
    }

    /// A manual seek or a new selection while the GPU was reading back
    /// takes precedence over restoring the clock captured before it.
    pub fn restore(self, p: &Project) -> Result<()> {
        let scene = editor::state::<Scene>(p, self.viewport)?;
        let mut state = scene.state.lock();
        if state.capturing && self.revision == state.revision {
            let mut clock = self.clock;
            clock.looping = state.clock.looping;
            clock.speed = state.clock.speed;
            clock.disabled.clone_from(&state.clock.disabled);
            clock.time = clock.time.min(state.take().map_or(0., |take| take.duration()));
            if self.rig_revision != state.rig_revision {
                clock.clear_fade();
            }
            state.clock = clock;
            state.changed();
            state.refresh();
            scene.stage.viewport.changed();
        }
        Ok(())
    }
}

/// Hold a still frame for a capture. Restore even if the capture fails.
pub fn pause(p: &Project, view: u32, seconds: Option<f32>) -> Result<Previous> {
    let viewport = editor::lookup(p, EDITOR, view)?;
    let scene = editor::state::<Scene>(p, viewport)?;
    let choices = scene.choices.lock();
    let key = Key::of(p, scene.view, &choices)?;
    let mut state = scene.state.lock();
    if state.capturing {
        return Err(AppError::conflict("A capture is in progress in this Time Act view"));
    }
    let selected = p.parts.get::<TimeActViews>()?.get(view)?.animation();
    if selected != state.take().map(|t| t.uid) || state.current.as_ref().is_none_or(|item| item.key != key) {
        return Err(AppError::conflict("The animation changed while preparing a capture"));
    }
    let clock = state.clock.clone();
    let seconds = seconds.unwrap_or(state.clock.time);
    state.control(&scene, TaeAction::Seek { seconds })?;
    state.capturing = true;
    scene.stage.viewport.changed();
    Ok(Previous {
        viewport,
        key,
        revision: state.revision,
        rig_revision: state.rig_revision,
        clock,
        time: state.clock.time,
    })
}

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-tae/viewport", register)
}
