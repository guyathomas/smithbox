//! Work that can touch files is kept off the drawing thread. The live
//! controller and its selection belong to this viewport, even while the
//! animation pane is closed.
use super::{plan::Plan, selection, Previous, Request, Scene};
use ed_map::scene::rendering;
use ed_preview::animation::{Actor, Ticket};
use sb_contract::{AppError, Result, TaskContext};
use sb_io::{Matrix4x4, Vector3};
use sb_render::{
    presenter::{Change, ViewportId},
    viewport_host::{Stage, Surroundings, ViewportOwner},
};
use sb_settings::ViewportSettings;
use sb_viewport::ViewportCamera;
use std::{
    sync::{atomic::Ordering, Arc},
    time::Instant,
};

pub(super) struct Owner {
    scene: Arc<Scene>,
    lighting: rendering::Frame,
}

impl Owner {
    pub fn new(scene: Arc<Scene>) -> Self {
        Self { scene, lighting: Default::default() }
    }
}
impl ViewportOwner for Owner {
    type Target = ();
    fn surroundings(&self, _: Vector3, _: &ViewportSettings) -> Surroundings<'_> {
        self.lighting.surroundings()
    }
    fn advance(&mut self, now: Instant, _: &mut ViewportCamera, _: &ViewportSettings) -> Change {
        let player = &self.scene.player;
        // The catalog can start a clip without a behavior selection.
        if let Some(target) = player.selected() {
            let root = self.scene.travel.load(Ordering::Relaxed);
            if player.with_animator(&target, |a| a.movement().apply_root != root) == Some(true) {
                player.adjust(&target, None, |a| {
                    let mut movement = a.movement();
                    movement.apply_root = root;
                    a.set_movement(movement);
                });
            }
        }
        let changed = player.advance(now);
        if self.lighting.refresh(&self.scene.preview) && changed == Change::None {
            Change::Still
        } else {
            changed
        }
    }
}

pub(super) fn frame(stage: &Stage, actor: &Actor) {
    if let Some(bounds) = actor.bounds() {
        stage.viewport.move_camera(move |order| order.camera.fit_box(bounds, order.settings));
    }
}

#[derive(Default)]
pub(super) struct Start {
    ticket: Option<Ticket>,
    clip: Option<ed_preview::animation::Prepared>,
}

fn superseded() -> AppError {
    AppError::conflict("A newer request changed the behavior character's animation")
}

pub(super) fn prepare(cx: &TaskContext, scene: &Scene, plan: &mut Plan, request: &Request) -> Result<Start> {
    let player = &scene.player;
    let mut start = Start::default();
    let item = &mut plan.item;
    if plan.replace {
        if let Some(model) = &item.model {
            match model.load(cx, scene) {
                Ok(actor) => item.actor = Some(actor),
                Err(error) => item.warning = Some(error.message),
            }
        }
    }
    let Some(actor) = &item.actor else { return Ok(start) };
    let target = &actor.target;
    if request.capture {
        start.ticket = Some(player.reserve(target.id).ok_or_else(superseded)?)
    }
    let Some(name) = &plan.play else { return Ok(start) };
    start.ticket.get_or_insert_with(|| player.queue([target.id]));
    item.warning = None;
    item.missing = false;
    match player.prepare(cx, target, |package| selection::choose(package, plan.game, name)) {
        Ok(Some(ready)) => start.clip = Some(ready),
        Ok(None) => item.missing = true,
        Err(error) => {
            cx.check()?;
            item.warning = Some(error.message)
        }
    }
    Ok(start)
}

/// The caller validated the selection and still holds the project read lock.
/// Nothing above this point changes a visible pose.
pub(super) fn install(
    scene: &Scene,
    plan: Plan,
    start: Start,
    request: &Request,
    id: ViewportId,
) -> Result<Option<Previous>> {
    let mut state = scene.state.lock();
    let player = &scene.player;
    let prior = state.last.actor.as_ref().and_then(|a| player.with_animator(&a.target, |p| (p.time(), p.is_playing())));
    let mut capture = None;
    if let (Some(actor), Some(ticket)) = (&plan.item.actor, start.ticket) {
        let target = &actor.target;
        if let Some(prepared) = start.clip {
            let hold = request.capture || plan.keep_time && prior.is_some_and(|(_, playing)| !playing);
            if !player.start(prepared, hold, &ticket)? {
                return Err(superseded());
            }
        } else if plan.play.is_some() {
            if request.capture {
                return Err(AppError::not_found("That animation is unavailable for this character"));
            }
            if !player.missing(target, &ticket) {
                return Err(superseded());
            }
        }
        if !plan.item.missing && plan.item.warning.is_none() || request.capture {
            let time = player.adjust(target, Some(&ticket), |a| {
                if let Some((time, playing)) = prior.filter(|_| plan.keep_time && plan.replace) {
                    a.seek(time);
                    a.set_playing(playing)
                }
                let mut movement = a.movement();
                movement.apply_root = plan.options.travel;
                a.set_movement(movement);
                if request.capture {
                    a.set_playing(false);
                    if let Some(time) = request.time.or_else(|| request.animation.as_ref().map(|_| 0.)) {
                        a.seek(time)
                    }
                }
                a.time()
            });
            if !player.current(target.id, &ticket) || plan.play.is_some() && time.is_none() {
                return Err(superseded());
            }
            if request.capture {
                state.next_capture = state.next_capture.wrapping_add(1);
                capture = Some(Previous {
                    viewport: id,
                    ticket: state.next_capture,
                    token: ticket,
                    resume: prior.is_some_and(|(_, playing)| playing),
                    target: target.id,
                    character: actor.name.clone(),
                    animation: plan.item.requested.clone(),
                    time,
                    bounds: actor.bounds(),
                });
            }
        }
    }
    scene.travel.store(plan.options.travel, Ordering::Relaxed);
    if plan.replace {
        if let Some(old) = &state.last.actor {
            player.stop(Some(old.target.id));
            old.show(false, Matrix4x4::IDENTITY, 1.);
        }
        player.select(plan.item.actor.as_ref().map(|a| &a.target));
        if let Some(actor) = &plan.item.actor {
            actor.show(true, Matrix4x4::IDENTITY, 1.);
            frame(&scene.stage, actor)
        }
    }
    if request.capture || plan.replace || plan.play.is_some() {
        state.capture = capture.as_ref().map(|previous| previous.ticket);
    }
    state.intent = Default::default();
    state.last = plan.item;
    scene.stage.viewport.changed();
    Ok(capture)
}
