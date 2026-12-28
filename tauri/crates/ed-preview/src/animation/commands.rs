use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Instant;

use super::{Active, Controller};
use sb_contract::{AppError, Part, Project, Registry, Result, TaskContext};
use sb_project::project_model::ProjectModel;
use sb_render::editor;
use sb_render::presenter::ViewportId;
use sb_resources::animation_data::is_supported_game;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Default)]
struct Views(HashMap<ViewportId, Weak<Controller>>);
impl Part for Views {}

/// Expose the controls of a view. A registration never keeps the view alive.
pub fn attach(project: &mut Project, viewport: ViewportId, controller: &Arc<Controller>) {
    let views = project.parts.get_or_default::<Views>();
    views.0.retain(|_, weak| weak.strong_count() > 0);
    views.0.insert(viewport, Arc::downgrade(controller));
}

pub fn controller(project: &Project, viewport: ViewportId) -> Result<Arc<Controller>> {
    editor::check_open(project, viewport)?;
    project
        .parts
        .get::<Views>()?
        .0
        .get(&viewport)
        .and_then(Weak::upgrade)
        .ok_or_else(|| AppError::not_found("This view has no animation controller"))
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
struct Playing {
    target: u32,
    model: String,
    index: u32,
    animation: String,
    playing: bool,
    looping: bool,
    speed: f32,
    root_motion: bool,
    time: f32,
    duration: f32,
    frame: f32,
}

impl Playing {
    fn of(active: &Active) -> Option<Self> {
        let target = active.target.upgrade()?;
        let animator = &active.drive.animator;
        let index = animator.animation()?;
        Some(Self {
            target: target.id,
            model: target.source.name.clone(),
            index: index as u32,
            animation: active.data.package.animations().get(index)?.name.clone(),
            playing: animator.is_playing(),
            looping: animator.looping,
            speed: animator.speed,
            root_motion: animator.movement().apply_root,
            time: animator.time(),
            duration: animator.duration(),
            frame: animator.frame(),
        })
    }
}

#[derive(Debug, Serialize, TS)]
struct AnimationStatus {
    supported: bool,
    target: Option<u32>,
    model: Option<String>,
    active: Vec<Playing>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
struct Selected {
    viewport: ViewportId,
    target: u32,
}

#[derive(Debug, Serialize, TS)]
struct AnimationChoice {
    id: i32,
    name: String,
    // Missing until a decode has actually failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    unreadable: Option<bool>,
}

#[derive(Debug, Serialize, TS)]
struct Catalog {
    source: String,
    animations: Vec<AnimationChoice>,
}

#[derive(Debug, Deserialize, TS)]
struct Play {
    selected: Selected,
    index: u32,
    hold: bool,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase", tag = "kind", content = "value")]
enum Action {
    Pause(bool),
    Seek(f32),
    Speed(f32),
    Loop(bool),
    RootMotion(bool),
    Stop,
}

#[derive(Debug, Deserialize, TS)]
struct Control {
    selected: Selected,
    action: Action,
}

fn status(project: &Project, viewport: ViewportId) -> Result<AnimationStatus> {
    let player = controller(project, viewport)?;
    let current = player.selected();
    let model = project.parts.get::<ProjectModel>()?;
    let active = player.active.lock().values().filter_map(Playing::of).collect();
    Ok(AnimationStatus {
        supported: is_supported_game(model.descriptor.project_type),
        target: current.as_ref().map(|target| target.id),
        model: current.map(|target| target.source.name.clone()),
        active,
    })
}

fn list(cx: TaskContext, selected: Selected) -> Result<Option<Catalog>> {
    let player = cx.read(|project| controller(project, selected.viewport))?;
    let target = player.selected_as(selected.target)?;
    let data = player.load(&cx, &target)?;
    cx.read(|project| controller(project, selected.viewport)?.selected_as(selected.target))?;
    Ok(data.map(|data| Catalog {
        source: data.package.source_model().to_owned(),
        animations: data
            .package
            .animations()
            .iter()
            .map(|item| AnimationChoice {
                id: item.id,
                name: item.name.clone(),
                unreadable: item.is_unreadable().then_some(true),
            })
            .collect(),
    }))
}

fn play(cx: TaskContext, args: Play) -> Result<()> {
    let player = cx.read(|project| controller(project, args.selected.viewport))?;
    let (target, ticket) = {
        let selection = player.selection.read();
        let target = selection
            .upgrade()
            .filter(|current| current.id == args.selected.target)
            .ok_or_else(|| AppError::conflict("The selected model changed"))?;
        let version = player.selection_change.load(Ordering::Acquire);
        let ticket = player.queue.lock().enqueue([target.id], Some(version));
        (target, ticket)
    };
    let prepared = player
        .prepare(&cx, &target, |_| Some(args.index as usize))?
        .ok_or_else(|| AppError::not_found("The model has no animation package"))?;
    cx.check()?;
    cx.read(|project| {
        let current = controller(project, args.selected.viewport)?;
        if !Arc::ptr_eq(&player, &current) || !player.start(prepared, args.hold, &ticket)? {
            return Err(AppError::conflict("The animation preview changed"));
        }
        Ok(())
    })
}

fn control(project: &mut Project, args: Control) -> Result<()> {
    let player = controller(project, args.selected.viewport)?;
    let id = args.selected.target;
    if matches!(args.action, Action::Stop) {
        player.stop(Some(id));
        return Ok(());
    }
    let mut queue = player.queue.lock();
    let mut all = player.active.lock();
    let active = all.get_mut(&id).ok_or_else(|| AppError::conflict("The animation is no longer playing"))?;
    let animator = &mut active.drive.animator;
    match args.action {
        Action::Pause(paused) => {
            if !paused && animator.time() >= animator.duration() {
                animator.seek(0.0);
            }
            animator.set_playing(!paused && animator.duration() > 0.0);
        }
        Action::Seek(seconds) if seconds.is_finite() => {
            animator.set_playing(false);
            animator.seek(seconds);
        }
        Action::Speed(value) if value.is_finite() => animator.speed = value.clamp(0.05, 2.0),
        Action::Loop(value) => animator.looping = value,
        Action::RootMotion(value) => {
            let mut movement = animator.movement();
            movement.apply_root = value;
            animator.set_movement(movement);
        }
        _ => return Err(AppError::invalid("Invalid animation control")),
    }
    active.last = Instant::now();
    active.drive.update(0.0);
    queue.stop(Some(id));
    drop(all);
    drop(queue);
    player.changed();
    Ok(())
}

pub fn register(r: &mut Registry) {
    r.query("preview/animation/status", status);
    r.task("preview/animation/list", list);
    r.task("preview/animation/play", play);
    r.edit("preview/animation/control", control);
    r.edit("preview/animation/stop-all", |project, viewport: ViewportId| {
        controller(project, viewport)?.stop(None);
        Ok(())
    });
}

#[test]
fn bindings() {
    sb_contract::bindings::assert_bindings("ed-preview/animation", register);
}
