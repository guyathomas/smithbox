//! The editor's sole viewport. The simulation and row selection belong to
//! the project. Lazy FX resources and buffered drawing belong to this scene.
pub mod capture;
mod effects;
mod geometry;
mod overlay;
mod owner;

use std::sync::Arc;

use ed_map::scene::rendering::{self, Preview};
use parking_lot::{Mutex, RwLock};
use sb_contract::{AppError, DocId, Project, ProjectId, Registry, Result, TaskContext};
use sb_io::{Quaternion, Vector3};
use sb_project::project_model::ProjectModel;
use sb_render::{
    editor::{self, Assets},
    fx::effects::{Library, Provider, Stats},
    presenter::ViewportId,
    viewport_host::{Stage, ViewportHandle, ViewportOptions},
};
use sb_settings::{ProjectileEditorSettings, Settings};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use effects::{flight_world, shots, Shot};
pub use geometry::{impacts, projectiles, trails, wall};

use crate::projectile_sim::{Playback, SimulationResult, Simulator};

const EDITOR: &str = "projectile";

pub fn register(r: &mut Registry) {
    r.task("projectile/viewport/open", open);
    r.task("projectile/viewport/sync", sync);
    r.query("projectile/viewport/status", |project, id| {
        let scene = editor::state::<Scene>(project, id)?;
        let report = scene.report.read().clone();
        Ok(report)
    });
    r.edit("projectile/viewport/frame", |project, id| {
        let scene = editor::state::<Scene>(project, id)?;
        let playback = scene.simulator.shown(project)?;
        frame(&scene.stage.viewport, playback.result.as_deref(), false);
        Ok(())
    });
}

struct Scene {
    stage: Stage,
    assets: Arc<Assets>,
    preview: Arc<Preview>,
    project: ProjectId,
    simulator: Simulator,
    loading: Mutex<()>,
    current: RwLock<Option<Arc<Prepared>>>,
    report: RwLock<ProjectileStatus>,
}

#[derive(Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct ProjectileStatus {
    time: f32,
    playing: bool,
    simulation: u32,
    stats: Stats,
    damage: Option<overlay::Damage>,
    error: Option<String>,
}

#[derive(Deserialize, TS)]
struct SyncProjectiles {
    viewport: ViewportId,
    reload: bool,
}

#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct ProjectilePicture {
    simulation: u32,
    effects_available: bool,
    effects: usize,
    missing: Vec<String>,
    preview_params: Vec<DocId>,
}

#[derive(PartialEq, Eq, Clone, Copy)]
struct Key {
    simulation: u32,
    row: Option<u32>,
    available: bool,
    flights: bool,
    hits: bool,
}

impl Key {
    fn of(project: &Project, playback: &Playback, s: &ProjectileEditorSettings) -> Self {
        let available = project.shared.service::<dyn Provider>().is_some_and(|f| f.available(project));
        let enabled = available && s.ProjectileEditor_Display_Fx;
        Self {
            simulation: playback.simulation,
            row: playback.selected.as_ref().map(|s| s.row),
            available,
            flights: enabled && s.ProjectileEditor_Display_Effects,
            hits: enabled && s.ProjectileEditor_Display_Hit_Effects,
        }
    }
}

struct Prepared {
    key: Key,
    library: Option<Arc<dyn Library>>,
    shots: Vec<Shot>,
    picture: ProjectilePicture,
}

impl Prepared {
    fn current(&self, project: &Project, stage: &Stage) -> bool {
        self.library.as_ref().is_none_or(|l| l.is_current(project, stage))
    }
}

fn open(cx: TaskContext, (): ()) -> Result<ViewportId> {
    let project = cx.project()?;
    let (game, simulator) =
        cx.read(|p| Ok((p.parts.get::<ProjectModel>()?.profile.project_type, p.parts.get::<Simulator>()?.clone())))?;
    let options = ViewportOptions { editor: EDITOR, game, grids: None, lights: Preview::lights(game) };
    let id = editor::open(&cx, options, |stage, assets| {
        let scene = Arc::new(Scene {
            stage: stage.clone(),
            preview: Preview::new(stage, &assets),
            assets,
            project,
            simulator,
            loading: Mutex::default(),
            current: RwLock::default(),
            report: RwLock::default(),
        });
        frame(&stage.viewport, None, true);
        (owner::Owner::new(scene.clone()), scene)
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

fn fit_distance(radius: f32, fov: f32, width: i32, height: i32) -> f32 {
    // The field of view is vertical. In the narrow space between two docks
    // the horizontal field can be smaller, cutting off the launch point.
    let half = 0.5 * fov.to_radians();
    let angle = if width > 0 && height > width { (half.tan() * width as f32 / height as f32).atan() } else { half };
    radius / angle.sin().max(0.001)
}

fn frame(viewport: &ViewportHandle, result: Option<&SimulationResult>, initial: bool) {
    let (center, radius) = result.map_or((Vector3::new(0., 1.5, 5.), 12.), |r| {
        ((r.bounds_min + r.bounds_max) * 0.5, ((r.bounds_max - r.bounds_min).length() * 0.5).max(2.))
    });
    viewport.move_camera(move |order| {
        let camera = &mut order.camera;
        if initial {
            camera.transform.rotation = Quaternion::from_yaw_pitch_roll(-0.7, 0.35, 0.);
        }
        let forward = camera.view(order.settings).forward;
        let fov = camera.fov_override.unwrap_or(order.settings.Viewport_Camera_FOV);
        let distance = fit_distance(radius, fov, camera.rect.width, camera.rect.height);
        camera.transform.position = center - forward * distance;
        camera.focus_distance = distance;
    });
}

fn sync(cx: TaskContext, args: SyncProjectiles) -> Result<ProjectilePicture> {
    let scene = cx.read(|p| editor::state::<Scene>(p, args.viewport))?;
    let _sync = scene.loading.lock();
    let snapshot = |project: &Project| {
        let playback = scene.simulator.shown(project)?;
        let settings = project.shared.get::<Settings>();
        let key = Key::of(project, &playback, &settings.projectile_editor);
        Ok((playback, key))
    };
    let (playback, key) = cx.read(snapshot)?;
    let preview_params = if playback.result.is_some() { scene.preview.sync(&cx, args.reload, None)? } else { vec![] };
    let present = scene.current.read().clone();
    if !args.reload {
        if let Some(old) = present.as_ref().filter(|p| p.key == key && p.picture.preview_params == preview_params) {
            if cx.read(|p| Ok(old.current(p, &scene.stage)))? {
                scene.stage.viewport.changed();
                return Ok(old.picture.clone());
            }
        }
    }
    let _load = scene.stage.changes.start_load();
    let shots = if key.flights || key.hits {
        cx.read(|p| effects::prepare(p, &playback, key.flights, key.hits))?
    } else {
        vec![]
    };
    let library = if shots.is_empty() {
        None
    } else {
        let mut ids: Vec<_> = shots.iter().map(|shot| shot.id).collect();
        ids.sort_unstable();
        ids.dedup();
        let provider =
            cx.shared().service::<dyn Provider>().ok_or_else(|| AppError::not_loaded("Effects unavailable."))?;
        Some(provider.load(&cx, &scene.stage, &scene.assets, &ids)?)
    };
    let picture = ProjectilePicture {
        simulation: key.simulation,
        effects_available: key.available,
        effects: shots.len(),
        missing: library.as_ref().map_or_else(Vec::new, |l| l.missing().to_vec()),
        preview_params,
    };
    let prepared = Arc::new(Prepared { key, library, shots, picture });
    cx.read(|p| {
        if !prepared.current(p, &scene.stage) || snapshot(p)?.1 != key {
            return Err(AppError::conflict("The selected bullets changed during preview."));
        }
        let old = present.as_ref().and_then(|p| p.key.row);
        if old != key.row
            && key.row.is_some()
            && (old.is_none() || p.shared.get::<Settings>().projectile_editor.ProjectileEditor_Frame_On_Select)
        {
            frame(&scene.stage.viewport, playback.result.as_deref(), false);
        }
        *scene.current.write() = Some(prepared.clone());
        *scene.report.write() = ProjectileStatus {
            simulation: key.simulation,
            time: playback.time,
            playing: playback.playing,
            ..Default::default()
        };
        Ok(())
    })?;
    scene.stage.viewport.changed();
    Ok(prepared.picture.clone())
}

#[test]
fn fit_the_whole_flight_also_between_narrow_docks() {
    let wide = fit_distance(6., 60., 900, 600);
    assert!((wide - 12.).abs() < 1e-5);
    assert_eq!(fit_distance(6., 60., 0, 0), wide);
    let narrow = fit_distance(6., 60., 450, 900);
    let half_width = (30_f32.to_radians().tan() * 0.5).atan();
    assert!((narrow * half_width.sin() - 6.).abs() < 1e-5);
}
