//! Record a view, replay a recorded path and share it with the Cutscene Editor.
mod motion;
mod player;
mod store;

pub use motion::{rotation_from_view, CameraClip, Sample};
pub use player::{CameraMode, CameraStatus};
pub use store::{ClipFile, ClipInfo, Store};

use parking_lot::Mutex;
use player::Transport;
use sb_contract::{AppError, Part, Project, Registry, Result, TaskContext};
use sb_io::Matrix4x4;
use sb_project::project_model::ProjectModel;
use sb_render::editor;
use sb_render::presenter::ViewportId;
use sb_render::viewport_host::{ViewportHandle, ViewportHandles};
use sb_settings::Settings;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, Weak};
use std::time::Instant;
use ts_rs::TS;

pub type Placement = fn(&Project, ViewportId, Option<&str>) -> Result<(String, Matrix4x4)>;

struct Mounted {
    place: Placement,
    transport: Weak<Mutex<Transport>>,
    pending: Pending,
}
type Pending = Arc<Mutex<Option<Arc<CameraClip>>>>;

#[derive(Default)]
struct Players(HashMap<ViewportId, Mounted>);
impl Part for Players {}

impl Players {
    /// Reuse the take of a closed viewport if it failed to write. Other takes wait for a later
    /// view. A take is removed only after a successful save or when the project closes.
    fn recover(&mut self) -> Pending {
        let mut found = None;
        self.0.retain(|_, item| {
            if item.transport.strong_count() != 0 {
                return true;
            }
            if item.pending.lock().is_none() {
                return false;
            }
            if found.is_none() {
                found = Some(item.pending.clone());
                return false;
            }
            true
        });
        found.unwrap_or_default()
    }
}

/// Playback replaces the camera position and facing and locks manual navigation until it ends.
#[derive(Default)]
pub struct Playback(Mutex<Weak<Mutex<Transport>>>);
impl Playback {
    pub fn active(&self) -> bool {
        self.0.lock().upgrade().is_some_and(|state| matches!(*state.lock(), Transport::Playing { .. }))
    }
}

/// The editor supplies map placement on demand, using its current selection for a new recording.
/// The viewport owns the hook. Only failed writes survive a closed viewport.
pub fn attach(project: &mut Project, id: ViewportId, camera: &ViewportHandle, place: Placement, playback: &Playback) {
    let all = project.parts.get_or_default::<Players>();
    let pending = all.recover();
    let initial = pending.lock().clone().map_or(Transport::Idle, |clip| Transport::Pending { clip, saving: false });
    let state = Arc::new(Mutex::new(initial));
    let transport = Arc::downgrade(&state);
    *playback.0.lock() = transport.clone();
    camera.set_camera_hook("camera-clip", Some(Arc::new(move |now, camera, _| state.lock().advance(now, camera))));
    all.0.insert(id, Mounted { place, transport, pending });
}

struct Player {
    camera: ViewportHandle,
    state: Arc<Mutex<Transport>>,
    pending: Pending,
    place: Placement,
}

fn player(project: &Project, id: ViewportId) -> Result<Player> {
    editor::check_open(project, id)?;
    let players = project.parts.get::<Players>()?;
    let get = || {
        let item = players.0.get(&id)?;
        let camera = project.shared.get::<ViewportHandles>().get(id)?;
        Some(Player { camera, state: item.transport.upgrade()?, place: item.place, pending: item.pending.clone() })
    };
    get().ok_or_else(|| AppError::not_found("The recording viewport is closed"))
}

fn store(cx: &TaskContext) -> Result<Store> {
    cx.read(|project| Ok(Store::for_game(project.parts.get::<ProjectModel>()?.descriptor.project_type)))
}

#[derive(Debug, Deserialize, TS)]
struct PlayClip {
    viewport: ViewportId,
    file: ClipFile,
}
#[derive(Debug, Deserialize, TS)]
struct RenameClip {
    file: ClipFile,
    name: String,
}

fn play(cx: TaskContext, args: PlayClip) -> Result<bool> {
    let clip = store(&cx)?.load(&args.file)?;
    cx.check()?;
    cx.edit(|project| {
        let mounted = player(project, args.viewport)?;
        let (map, world) = (mounted.place)(project, args.viewport, Some(&clip.map_id))?;
        let loaded = clip.map_id.is_empty() || !map.is_empty();
        mounted.state.lock().play(clip, world)?;
        mounted.camera.changed();
        Ok(loaded)
    })
}

fn start(project: &mut Project, id: ViewportId) -> Result<()> {
    let mounted = player(project, id)?;
    let (map, world) = (mounted.place)(project, id, None)?;
    let settings = project.shared.get::<Settings>();
    mounted.state.lock().start(Instant::now(), &mounted.camera.camera(), &settings, map, world)?;
    mounted.camera.changed();
    Ok(())
}

fn stop(cx: TaskContext, id: ViewportId) -> Result<Option<ClipInfo>> {
    let files = store(&cx)?;
    let Player { camera, state, pending, .. } = cx.read(|project| player(project, id))?;
    let settings = cx.shared().get::<Settings>();
    let result = state.lock().finish(Instant::now(), &camera.camera(), &settings)?;
    camera.changed();
    let Some(take) = result else { return Ok(None) };
    let saved = files.save_new((*take).clone());
    *pending.lock() = saved.is_err().then_some(take);
    state.lock().saved(saved.is_ok());
    saved.map(Some)
}

pub fn register(r: &mut Registry) {
    r.query("preview/clips/status", |project, id: ViewportId| {
        let state = player(project, id)?.state;
        let status = state.lock().status(Instant::now());
        Ok(status)
    });
    r.edit("preview/clips/start", start);
    r.task("preview/clips/stop", stop);
    r.task("preview/clips/play", play);
    r.task("preview/clips/list", |cx, (): ()| store(&cx)?.list_with(|| cx.check()));
    r.task("preview/clips/rename", |cx, args: RenameClip| store(&cx)?.rename(&args.file, &args.name));
    r.task("preview/clips/remove", |cx, file: ClipFile| store(&cx)?.remove(&file));
}

#[cfg(test)]
mod tests;
