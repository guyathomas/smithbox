//! First-person spawn placement and walking. The collision world is shared with projection,
//! snapping and paint tools. A view never walks an out-of-date map or owns the OS pointer.
mod input;
mod spawn;
mod walk;

use crate::{capture, collision_world};
use ed_map::{
    entities::Places,
    scene,
    session::{MapSession, MapViews},
};
use parking_lot::Mutex;
use sb_collision::world::CollisionSet;
use sb_contract::{
    event::{ViewChange, ViewChanged},
    AppError, Event, Part, Project, ProjectType, Registry, Result,
};
use sb_io::Vector3;
use sb_project::project_model::ProjectModel;
use sb_settings::Settings;
use serde::{Deserialize, Serialize};
use spawn::{Player, Spawn, Validity};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
};
use ts_rs::TS;
use walk::{Session, Walking};

const TOOL: &str = "first-person";

pub fn register(r: &mut Registry) {
    r.query("map/first-person/supported", |p, _: ()| {
        let game = p.parts.get::<ProjectModel>()?.descriptor.project_type;
        Ok(!matches!(game, ProjectType::DB | ProjectType::Undefined))
    });
    r.query("map/first-person/status", status);
    r.edit("map/first-person/action", action);
}

#[derive(Default)]
struct Views(HashMap<u32, Arc<Hook>>);
impl Part for Views {}

struct Hook {
    index: u32,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    spawn: Option<Spawn>,
    checked: Weak<CollisionSet>,
    player: Option<Player>,
    hover: Option<Spawn>,
    picking: bool,
    swallow: bool,
    message: Option<&'static str>,
    session: Option<Session>,
    serial: u32,
    shown: bool,
}

#[derive(Deserialize, TS)]
struct Request {
    view: u32,
    action: Action,
}

#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
enum Action {
    Show,
    Refresh,
    Hide,
    Pick,
    Clear,
    FromCamera,
    FromSelection,
    Place { point: [f32; 3] },
    Enter,
    Capture { serial: u32, active: bool },
    Exit,
}

#[derive(Serialize, TS)]
struct Info {
    serial: u32,
    hit_filter: u32,
    ready: bool,
    viewport: bool,
    selection: bool,
    picking: bool,
    point: Option<[f32; 3]>,
    validity: Option<Validity>,
    walking: Option<Walking>,
    message: Option<String>,
}

fn xyz(v: Vector3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn selection(project: &Project, view: u32) -> Option<Vector3> {
    let session = project.parts.get::<MapSession>().ok()?;
    let selected = project.parts.get::<MapViews>().ok()?.get(view).ok()?.objects();
    let mut sum = Vector3::ZERO;
    let mut count = 0;
    for &id in selected {
        let Ok(map) = session.map_of(id) else { continue };
        if !map.entity(id).ok()?.kind().has_transform() {
            continue;
        }
        sum += Places::of(project, map).world_matrix(id).ok()?.translation();
        count += 1;
    }
    (count > 0).then(|| sum / count as f32)
}

fn hook(project: &Project, view: u32) -> Option<Arc<Hook>> {
    project.parts.get::<Views>().ok()?.0.get(&view).cloned()
}

fn changed(project: &Project, view: u32) {
    project.emit(Event::ViewChanged(ViewChanged {
        project: project.id,
        editor: "map".into(),
        view,
        change: ViewChange::Filter,
    }));
}

fn status(p: &Project, view: u32) -> Result<Info> {
    p.parts.get::<MapViews>()?.get(view)?;
    let world = collision_world::current(p, view);
    let instance = hook(p, view);
    let empty = State::default();
    let locked = instance.as_ref().map(|hook| hook.state.lock());
    let state = locked.as_deref().unwrap_or(&empty);
    let active = world.as_ref().is_some_and(|world| !world.meshes().is_empty());
    let checked = world.is_some_and(|set| state.checked.ptr_eq(&Arc::downgrade(&set)));
    let message = state.session.as_ref().and_then(|s| s.message).or(state.message);
    Ok(Info {
        serial: state.serial,
        hit_filter: if matches!(
            p.parts.get::<ProjectModel>()?.descriptor.project_type,
            ProjectType::DS2 | ProjectType::DS2S
        ) {
            100
        } else {
            8
        },
        ready: active,
        viewport: scene::stage(p, view).is_ok(),
        selection: selection(p, view).is_some(),
        picking: state.picking,
        point: state.spawn.map(|s| xyz(s.feet)),
        validity: state.spawn.filter(|_| checked).map(|s| s.state),
        walking: state.session.as_ref().map(Session::info),
        message: message.map(str::to_owned),
    })
}

impl State {
    fn draw(&self, project: &Project, view: u32) {
        if scene::stage(project, view).is_err() {
            return;
        }
        let settings = project.shared.get::<Settings>();
        let config = &settings.map_editor;
        let mut overlay = scene::Overlay::default();
        if self.shown && self.session.is_none() && config.MapEditor_ModelLoad_Collisions {
            let capsule = Player::new(config).capsule;
            for spot in [self.spawn, self.hover].into_iter().flatten() {
                spot.draw(&mut overlay, config, capsule);
            }
        }
        if let Err(error) = scene::set_overlay(project, view, TOOL, overlay) {
            tracing::warn!("Cannot draw first-person spawn: {error}");
        }
    }

    fn recheck(&mut self, set: &Arc<CollisionSet>, player: Player) {
        let weak = Arc::downgrade(set);
        if !self.checked.ptr_eq(&weak) {
            self.checked = weak;
            self.spawn = self.spawn.map(|v| player.settle(set, v.feet));
            if let Some(session) = &mut self.session {
                session.body.kill_height = set.bounds().map_or(-50., |(min, _)| min.y - 50.);
                session.message = Some("Rebuilt");
            }
        } else if self.player != Some(player) {
            self.spawn = self.spawn.map(|v| player.check(set, v.feet));
        }
        self.player = Some(player);
    }

    fn cancel_pick(&mut self) {
        self.picking = false;
        self.swallow = false;
        self.hover = None;
        self.message = None;
    }

    fn stop(&mut self, project: &Project, view: u32) {
        self.cancel_pick();
        if let Some(session) = self.session.take() {
            if let Ok(stage) = scene::stage(project, view) {
                let settings = project.shared.get::<Settings>();
                let keep = settings.map_editor.MapEditor_FirstPerson_Keep_Camera;
                let eye = Player::new(&settings.map_editor).eye;
                stage.viewport.move_camera(move |order| session.restore(order, keep, eye));
            }
            changed(project, view);
        }
    }
}

fn stop(project: &mut Project, view: u32) {
    if let Some(hook) = hook(project, view) {
        let mut state = hook.state.lock();
        state.stop(project, view);
        state.draw(project, view);
    }
}

fn action(p: &mut Project, request: Request) -> Result<Info> {
    let Request { view, action } = request;
    p.parts.get::<MapViews>()?.get(view)?;
    let instance = p
        .parts
        .get_or_default::<Views>()
        .0
        .entry(view)
        .or_insert_with(|| Arc::new(Hook { index: view, state: Mutex::new(State::default()) }))
        .clone();
    let key = format!("{TOOL}/{view}");
    let (world, building) = collision_world::current_and_building(p, view);
    let settings = p.shared.get::<Settings>();
    let player = Player::new(&settings.map_editor);
    let mut state = instance.state.lock();
    if let Some(world) = &world {
        state.recheck(world, player);
    }
    match action {
        Action::Show => {
            state.shown = true;
            scene::set_tools(p, view, &key, instance.clone());
        }
        Action::Hide | Action::Exit => {
            if matches!(action, Action::Hide) {
                state.shown = false;
                scene::remove_tools(p, view, &key);
            }
            state.stop(p, view);
        }
        Action::Refresh => {
            let enabled = settings.map_editor.MapEditor_ModelLoad_Collisions;
            let active = state.session.is_some() || state.picking || state.swallow;
            let lost_view = active && (!enabled || scene::stage(p, view).is_err());
            let no_ground = state.session.is_some() && world.as_ref().is_some_and(|s| s.meshes().is_empty());
            if lost_view || no_ground {
                state.stop(p, view);
            } else if state.picking {
                state.refresh_pick(enabled, building, world.as_ref());
            }
        }
        Action::Capture { active, serial } => {
            if serial == state.serial {
                if let Some(session) = &mut state.session {
                    session.capture(active);
                }
            }
        }
        _ if !state.shown => return Err(AppError::refused("First Person is closed")),
        _ if state.session.is_some() => return Err(AppError::refused("Leave first person before changing the spawn")),
        Action::Clear => {
            state.stop(p, view);
            state.spawn = None;
        }
        Action::Pick if state.picking => state.stop(p, view),
        _ => {
            let set = world
                .as_ref()
                .filter(|s| !s.meshes().is_empty())
                .ok_or_else(|| AppError::refused("Build collision before placing a spawn"))?;
            state.message = None;
            match action {
                Action::Pick => {
                    scene::stage(p, view)?;
                    if building {
                        return Err(AppError::refused("Wait for collision to finish building"));
                    }
                    state.picking = true;
                }
                Action::FromCamera | Action::FromSelection => {
                    let position = if matches!(action, Action::FromCamera) {
                        scene::stage(p, view)?.viewport.camera().transform.position
                    } else {
                        selection(p, view).ok_or_else(|| AppError::refused("Select a placed object"))?
                            + Vector3::UNIT_Y * 0.5
                    };
                    if let Some(spawn) = player.drop_from(set, position) {
                        state.spawn = Some(spawn);
                    } else {
                        state.message = Some("Nothing_Below");
                    }
                }
                Action::Place { point: [x, y, z] } => {
                    if ![x, y, z].iter().all(|v| v.is_finite()) {
                        return Err(AppError::invalid("Spawn must be finite"));
                    }
                    state.spawn = Some(player.check(set, Vector3::new(x, y, z)));
                }
                Action::Enter => {
                    let spawn = state
                        .spawn
                        .filter(|s| s.state == Validity::Ready)
                        .ok_or_else(|| AppError::refused("Choose a walkable spawn"))?;
                    let camera = scene::stage(p, view)?.viewport.camera();
                    state.picking = false;
                    state.swallow = false;
                    state.hover = None;
                    state.serial = state.serial.wrapping_add(1);
                    state.session = Some(Session::new(camera, &settings.map_editor, set, spawn));
                    changed(p, view);
                }
                _ => unreachable!(),
            }
        }
    }
    let owns = state.picking || state.swallow || state.session.is_some();
    if !matches!(action, Action::Capture { .. }) {
        state.draw(p, view);
    }
    drop(state);
    if owns {
        capture::take(p, view, TOOL, stop);
    } else {
        capture::release(p, view, TOOL);
    }
    status(p, view)
}

#[cfg(test)]
mod tests;
