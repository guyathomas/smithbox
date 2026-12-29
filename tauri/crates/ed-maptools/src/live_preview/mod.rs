//! Region and model effects share the map's camera, depth and lighting.
//! Only the worker reads game files. The viewport advances the currently
//! published set while newer assets are still loading.
mod sources;

use ed_fx::{
    core::FxBank,
    display::{
        ambient::{Ambient, Emitter, Tick},
        Library,
    },
};
use ed_map::{scene, session::MapViews};
use parking_lot::Mutex;
use sb_contract::{AppError, Part, Project, ProjectType, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_render::{
    presenter::{Change, ViewportId},
    scene_pipeline::SceneLight,
    viewport_host::Stage,
};
use sb_settings::Settings;
use sb_viewport::CameraView;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
    time::Instant,
};
use ts_rs::TS;

const OWNER: &str = "maptools/effects";

pub fn register(r: &mut Registry) {
    r.query("map/effects/page", page);
    r.edit("map/effects/action", action);
    r.task("map/effects/refresh", refresh);
}

fn supported(game: ProjectType) -> bool {
    matches!(game, ProjectType::DS3 | ProjectType::SDT | ProjectType::ER | ProjectType::NR | ProjectType::AC6)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
enum Playback {
    #[default]
    Playing,
    Paused,
    Stopped,
}

#[derive(Clone, Serialize, TS)]
struct Info {
    object: u32,
    name: String,
    effect: i32,
    slot: u8,
    dummy: i32,
    row: Option<i32>,
}

#[derive(Serialize, TS)]
struct Page {
    supported: bool,
    available: bool,
    table: Option<String>,
    mode: Playback,
    speed: f32,
    total: usize,
    playing: usize,
    particles: usize,
    missing: usize,
    unreadable: usize,
    rows: Vec<Info>,
    error: Option<String>,
}

#[derive(Deserialize, TS)]
enum Action {
    Play,
    Pause,
    Restart,
    Stop,
    Speed(f32),
}

#[derive(Deserialize, TS)]
struct Request {
    view: u32,
    action: Action,
}

#[derive(Deserialize, TS)]
struct Scan {
    view: u32,
    viewport: ViewportId,
    reload: bool,
}

#[derive(Default)]
struct Views(HashMap<u32, Weak<Hook>>);
impl Part for Views {}

struct Hook {
    instance: u32,
    state: Mutex<State>,
}

impl Hook {
    fn current(p: &Project, view: u32) -> Option<Arc<Self>> {
        let active = p.parts.get::<Views>().ok()?.0.get(&view)?.upgrade()?;
        (p.parts.get::<MapViews>().ok()?.get(view).ok()?.instance() == active.instance).then_some(active)
    }
    fn install(p: &mut Project, view: u32) -> Result<Arc<Self>> {
        if let Some(s) = Self::current(p, view) {
            return Ok(s);
        }
        let instance = p.parts.get::<MapViews>()?.get(view)?.instance();
        let active = Arc::new(Self { instance, state: Mutex::new(State::default()) });
        scene::set_tools(p, view, OWNER, active.clone());
        p.parts.get_or_default::<Views>().0.insert(view, Arc::downgrade(&active));
        Ok(active)
    }
}

struct Control {
    mode: Playback,
    speed: f32,
}
impl Default for Control {
    fn default() -> Self {
        Self { mode: Playback::Playing, speed: 1. }
    }
}

#[derive(Default)]
struct State {
    control: Control,
    serial: u64,
    viewport: Option<ViewportId>,
    last: Option<Instant>,
    active: sources::Active,
    library: Option<Arc<Library>>,
    rigs: sources::Rigs,
    player: Ambient,
    playing: usize,
    particles: usize,
    missing: usize,
    error: Option<String>,
    changed: bool,
}

impl State {
    fn clear(&mut self) {
        self.serial = self.serial.wrapping_add(1);
        self.player.clear();
        self.last = None;
        self.library = None;
        self.active = Default::default();
        self.playing = 0;
        self.particles = 0;
        self.missing = 0;
        self.error = None;
        self.changed = true;
    }
    fn apply(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Play => self.control.mode = Playback::Playing,
            Action::Pause if self.control.mode != Playback::Stopped => self.control.mode = Playback::Paused,
            Action::Pause => return Ok(()),
            Action::Stop => {
                self.clear();
                self.control.mode = Playback::Stopped;
            }
            Action::Restart => {
                self.clear();
                self.control.mode = Playback::Playing;
            }
            Action::Speed(value) if (0.1..=4.).contains(&value) => self.control.speed = value,
            Action::Speed(_) => return Err(AppError::invalid("Choose an effect speed between 0.1 and 4")),
        }
        self.changed = true;
        self.last = None;
        Ok(())
    }

    fn clock(&mut self, now: Instant) -> f32 {
        let past = self.last.replace(now);
        if self.control.mode != Playback::Playing {
            return 0.;
        }
        past.map_or(0., |t| now.saturating_duration_since(t).as_secs_f32().min(0.1) * self.control.speed)
    }
}

impl scene::Tools for Hook {
    fn advance(
        &self,
        _view: u32,
        stage: &Stage,
        now: Instant,
        camera: &CameraView,
        lights: &mut Vec<SceneLight>,
    ) -> Change {
        let mut state = self.state.lock();
        let state = &mut *state;
        if state.viewport != stage.viewport.id() {
            return Change::None;
        }
        let changed = std::mem::take(&mut state.changed);
        let idle = if changed { Change::Still } else { Change::None };
        if !stage.host.shared.get::<Settings>().map_editor.MapEditor_Display_Effects {
            if state.library.is_some() {
                state.clear();
                return Change::Still;
            }
            return idle;
        }
        let elapsed = state.clock(now);
        let Some(library) = &state.library else {
            return idle;
        };
        let playing = state.control.mode == Playback::Playing;
        let tick = Tick { playing, elapsed, eye: camera.position, forward: camera.forward };
        match state.player.frame(stage, library, &state.active.emitters, tick) {
            Ok(stats) => {
                state.playing = stats.active;
                state.particles = stats.particles;
                state.missing = stats.missing;
                lights.extend_from_slice(state.player.lights());
                if playing && stats.active > 0 {
                    Change::Moving
                } else {
                    idle
                }
            }
            Err(error) => {
                state.clear();
                state.error = Some(error.message);
                state.control.mode = Playback::Stopped;
                Change::Still
            }
        }
    }
}

fn page(p: &Project, view: u32) -> Result<Page> {
    let game = p.parts.get::<ProjectModel>()?.descriptor.project_type;
    let active = Hook::current(p, view);
    let state = active.as_ref().map(|s| s.state.lock());
    let control = state.as_ref().map(|s| &s.control);
    Ok(Page {
        supported: supported(game),
        available: p.parts.get::<FxBank>().is_ok(),
        table: ed_map::param_links::sfx::table(game).map(str::to_owned),
        mode: control.map_or(Playback::Playing, |c| c.mode),
        speed: control.map_or(1., |c| c.speed),
        total: state.as_ref().map_or(0, |s| s.active.total),
        playing: state.as_ref().map_or(0, |s| s.playing),
        particles: state.as_ref().map_or(0, |s| s.particles),
        missing: state.as_ref().map_or(0, |s| s.missing),
        unreadable: state.as_ref().map_or(0, |s| s.active.unreadable),
        rows: state.as_ref().map_or_else(Vec::new, |s| s.active.rows.clone()),
        error: state.as_ref().and_then(|s| s.error.clone()),
    })
}

fn action(p: &mut Project, request: Request) -> Result<()> {
    let Request { view, action } = request;
    let state = Hook::install(p, view)?;
    state.state.lock().apply(action)?;
    if let Ok(stage) = scene::stage(p, view) {
        stage.viewport.changed();
    }
    Ok(())
}

fn refresh(cx: TaskContext, request: Scan) -> Result<()> {
    let Scan { view, viewport, reload } = request;
    let start = cx.edit(|p| {
        let game = p.parts.get::<ProjectModel>()?.descriptor.project_type;
        let settings = p.shared.get::<Settings>();
        if !supported(game) || !settings.map_editor.MapEditor_Display_Effects || p.parts.get::<FxBank>().is_err() {
            if let Some(hook) = Hook::current(p, view) {
                hook.state.lock().clear();
                if let Ok(stage) = scene::stage(p, view) {
                    stage.viewport.changed();
                }
            }
            return Ok(None);
        }
        let Ok(stage) = scene::stage(p, view) else {
            return Ok(None);
        };
        if stage.viewport.id() != Some(viewport) {
            return Ok(None);
        }
        let hook = Hook::install(p, view)?;
        let mut state = hook.state.lock();
        if state.control.mode == Playback::Stopped {
            return Ok(None);
        }
        if reload || state.viewport != Some(viewport) {
            state.clear();
            state.rigs.clear();
            state.viewport = Some(viewport);
        }
        state.serial = state.serial.wrapping_add(1);
        let snapshot = (state.serial, state.rigs.clone());
        drop(state);
        let assets = scene::resources(p, view)?;
        Ok(Some((hook, stage, assets, game, snapshot)))
    })?;
    let Some((hook, stage, assets, game, (serial, mut rigs))) = start else {
        return Ok(());
    };
    cx.check()?;
    let eye = stage.viewport.camera().transform.position;
    let options = sources::Options::of(&cx.shared().get::<Settings>(), game);
    let found = cx.read(|p| sources::scan(p, view, eye, options))?;
    let active = found.prepare(&cx, &mut rigs)?;
    let ids = active.emitters.iter().map(|s| s.effect).collect::<Vec<_>>();
    let library = if ids.is_empty() { None } else { Some(Library::load(&cx, &stage, &assets, &ids)?) };
    cx.check()?;
    cx.edit(|p| {
        let settings = p.shared.get::<Settings>();
        if !settings.map_editor.MapEditor_Display_Effects
            || sources::Options::of(&settings, game) != found.options
            || !Hook::current(p, view).is_some_and(|s| Arc::ptr_eq(&s, &hook))
            || scene::stage(p, view).ok().and_then(|s| s.viewport.id()) != Some(viewport)
            || library.as_ref().is_some_and(|lib| !lib.is_current(p))
        {
            return Ok(());
        }
        let mut state = hook.state.lock();
        if state.serial != serial {
            return Ok(());
        }
        let changed = state.active.emitters != active.emitters
            || match (&state.library, &library) {
                (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
                (None, None) => false,
                _ => true,
            };
        if changed && library.is_none() {
            state.clear();
        }
        state.library = library;
        state.rigs = rigs;
        state.active = active;
        if changed {
            state.changed = true;
            stage.viewport.changed();
        }
        Ok(())
    })
}

#[test]
fn bindings() {
    sb_contract::assert_bindings("ed-maptools/live-preview", register);
}

#[test]
fn speed_pause_and_restart_control_the_view_clock() {
    let mut state = State::default();
    let now = Instant::now();
    assert_eq!(state.clock(now), 0.);
    state.apply(Action::Speed(2.)).unwrap();
    assert!(state.apply(Action::Speed(0.)).is_err());
    state.clock(now);
    assert_eq!(state.clock(now + std::time::Duration::from_secs(2)), 0.2);
    state.apply(Action::Pause).unwrap();
    assert_eq!(state.clock(now), 0.);
    let old = state.serial;
    state.apply(Action::Stop).unwrap();
    assert_ne!(old, state.serial);
    state.apply(Action::Pause).unwrap();
    assert_eq!(state.control.mode, Playback::Stopped);
    state.apply(Action::Restart).unwrap();
    assert_eq!(state.control.mode, Playback::Playing);
    assert_eq!(state.control.speed, 2.);
}
