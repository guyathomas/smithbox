//! Animator, overlays, projected joint picking, and one transactional drag.
use super::{
    gizmo::{Ik, Stroke, Target},
    overlay::{root, Overlay},
    prepare::{Pending, Prepared},
    Scene,
};
use crate::{bank, keying};
use ed_map::scene::rendering;
use ed_preview::animation::Drive;
use sb_contract::{AppError, Result};
use sb_io::{Matrix4x4, Quaternion, Vector2, Vector3};
use sb_render::{
    presenter::Change,
    viewport_host::{Stage, Surroundings, ToolFrame, ViewportOwner},
};
use sb_settings::{MousebindId, ViewportSettings};
use sb_viewport::{BoundingBox, Drag, GizmoTarget, Transform, ViewportCamera};
use std::{sync::Arc, time::Instant};

/// The timeline owns the live clock. A capture temporarily overrides
/// the frame shown; the newest live frame is remembered underneath.
#[derive(Default)]
pub(super) struct State {
    pub current: Option<Prepared>,
    pub ticket: u32,
    pub held: Option<i32>,
    pub at: f32,
    pub capture: Option<i32>,
    pub serial: u64,
    pub ik: Ik,
    pub scale: f32,
    pub dirty: bool,
    drive: Option<Drive>,
    overlay: Option<Overlay>,
}

pub(super) fn frame(stage: &Stage, bounds: BoundingBox) {
    stage.viewport.move_camera(move |order| {
        let radius = ((bounds.max - bounds.min).length() * 0.5).max(0.5);
        let camera = &mut *order.camera;
        let fov = camera.fov_override.unwrap_or(order.settings.Viewport_Camera_FOV).clamp(1., 179.).to_radians();
        camera.transform.rotation = Quaternion::IDENTITY;
        camera.transform.position = bounds.center() - Vector3::UNIT_Z * (radius / (fov * 0.5).sin());
    })
}

impl State {
    pub fn new() -> Self {
        Self { scale: 1., ..Self::default() }
    }
    pub fn bounds(&self) -> Option<BoundingBox> {
        self.current.as_ref()?.actor.as_ref()?.bounds()
    }
    pub fn ready(&self) -> bool {
        self.drive.is_some()
    }
    pub fn install(&mut self, stage: &Stage, pending: Option<Pending>) -> Result<()> {
        let old_doc = self.current.as_ref().map(|c| c.key.doc());
        let old_id = self.current.as_ref().and_then(|c| c.key.clip);
        let Some(Pending { item, replace, drive }) = pending else {
            if let Some(drive) = &mut self.drive {
                drive.unbind()
            }
            *self = Self {
                ik: self.ik,
                serial: self.serial,
                ticket: self.ticket.wrapping_add(1),
                scale: self.scale,
                ..Self::default()
            };
            return Ok(());
        };
        if self.overlay.is_none() && item.motion.is_some() {
            self.overlay = Some(Overlay::new(stage)?)
        }
        if item.motion.is_none() {
            self.overlay = None
        }
        if replace {
            if let Some(old) = &mut self.drive {
                old.unbind()
            }
            self.drive = drive;
            if let Some(drive) = &mut self.drive {
                drive.bind()
            }
        }
        if let Some(drive) = &mut self.drive {
            drive.animator.show(item.motion.as_ref().map(|motion| motion.playback.clone()));
        }
        if old_doc != Some(item.key.doc()) || old_id != item.key.clip {
            self.at = 0.;
            self.capture = None;
            self.held = None;
        }
        self.ticket = self.ticket.wrapping_add(1);
        self.current = Some(item);
        if old_doc != self.current.as_ref().map(|c| c.key.doc()) {
            if let Some(bounds) = self.bounds() {
                frame(stage, bounds)
            }
        }
        self.dirty = true;
        Ok(())
    }
    fn displayed(&self) -> f32 {
        let Some(motion) = self.current.as_ref().and_then(|c| c.motion.as_ref()) else { return 0. };
        self.capture.map_or(self.at, |f| f as f32).clamp(0., (motion.edited.frame_count() - 1) as f32)
    }
    fn draw(&mut self, stage: &Stage) -> Change {
        let at = self.displayed();
        let Some(item) = &mut self.current else { return Change::None };
        let moving = item.motion.as_mut().is_some_and(|m| m.paths.update());
        if !std::mem::take(&mut self.dirty) {
            return if moving { Change::Moving } else { Change::None };
        }
        let mut world = Matrix4x4::IDENTITY;
        if let Some(drive) = &mut self.drive {
            if let Some(motion) = &item.motion {
                drive.animator.seek(at * motion.edited.frame_duration);
                world = root(&motion.edited, at, item.key.style.travel);
            }
            drive.update(0.);
        }
        if let Some(actor) = &item.actor {
            actor.show(true, world, item.key.opacity)
        }
        if let Some(overlay) = &mut self.overlay {
            if let Some(motion) = &item.motion {
                overlay.draw(stage, &item.key.style, item.character.skeleton(), motion, at);
            }
        }
        if moving {
            Change::Moving
        } else {
            Change::Still
        }
    }
    fn target(&self) -> Option<GizmoTarget<Target>> {
        let item = self.current.as_ref()?;
        if item.key.transition.is_some() || self.capture.is_some() {
            return None;
        }
        let motion = item.motion.as_ref()?;
        let frame = self.displayed();
        Target::for_bone(
            item.key.doc(),
            item.key.clip?,
            &motion.edited,
            item.character.skeleton(),
            *item.key.selected.first()?,
            frame.round_ties_even() as i32,
            root(&motion.edited, frame, item.key.style.travel),
        )
    }
    fn stroke(&self) -> Option<Stroke> {
        let current = self.current.as_ref()?;
        Some(Stroke::new(current.motion.as_ref()?.edited.clone(), current.key.selected.clone(), self.ik))
    }
}

pub(super) struct Owner {
    scene: Arc<Scene>,
    lighting: rendering::Frame,
    pressed: Option<Vector2>,
    drag: Option<Stroke>,
    blocked: bool,
}
impl Owner {
    pub(super) fn new(scene: Arc<Scene>) -> Self {
        Self { scene, lighting: Default::default(), pressed: None, drag: None, blocked: false }
    }
    fn apply(&mut self, drag: &Drag<Target>) -> Result<()> {
        if self.blocked {
            return Ok(());
        }
        let scene = &self.scene;
        if self.drag.is_none() {
            self.drag = scene.state.lock().stroke()
        }
        let Some(stroke) = &mut self.drag else { return Ok(()) };
        let valid = scene.stage.host.edit_project(scene.project, |p| {
            if !stroke.apply(p, drag)? {
                return Ok(false);
            }
            let mut state = scene.state.lock();
            state.ticket = state.ticket.wrapping_add(1);
            state.held = Some(drag.what.frame);
            state.at = drag.what.frame as f32;
            state.dirty = true;
            Ok(true)
        })?;
        self.blocked = !valid;
        Ok(())
    }
}

impl ViewportOwner for Owner {
    type Target = Target;
    fn surroundings(&self, _: Vector3, _: &ViewportSettings) -> Surroundings<'_> {
        self.lighting.surroundings()
    }
    fn advance(&mut self, _: Instant, camera: &mut ViewportCamera, _: &ViewportSettings) -> Change {
        camera.speed_factor = 0.15;
        let change = self.scene.state.lock().draw(&self.scene.stage);
        if self.lighting.refresh(&self.scene.preview) && change == Change::None {
            Change::Still
        } else {
            change
        }
    }
    fn target(&mut self, _: &ViewportSettings) -> Option<GizmoTarget<Target>> {
        self.scene.state.lock().target()
    }
    fn selection(&mut self, _: &ViewportSettings) -> Option<Transform> {
        self.scene.state.lock().target().map(|t| t.place)
    }
    fn drag(&mut self, drag: &Drag<Target>) {
        self.pressed = None;
        if let Err(error) = self.apply(drag) {
            self.blocked = true;
            tracing::warn!("Animation handle: {error}");
        }
        if drag.is_over {
            self.drag = None;
            self.blocked = false;
        }
    }
    fn use_tools(&mut self, tools: &mut ToolFrame) -> bool {
        let input = tools.input;
        let select = MousebindId::Viewport_Picking_Action;
        if input.is_mouse_pressed(select) {
            self.pressed = tools.can_pick.then_some(input.pointer)
        }
        if !input.is_mouse_released(select) {
            return false;
        }
        let Some(from) = self.pressed.take().filter(|_| tools.can_pick) else { return false };
        let scene = &self.scene;
        let state = scene.state.lock();
        let dpi = state.scale.clamp(0.25, 8.);
        if state.capture.is_some() || (input.pointer - from).length() > 5. * dpi {
            return false;
        }
        let Some(current) = &state.current else { return false };
        if !current.key.style.skeleton {
            return false;
        }
        let right = Vector3::UNIT_X.rotate(tools.camera.transform.rotation);
        let Some(bone) = state.overlay.as_ref().and_then(|o| o.pick(&tools.eye.view, right, input.pointer, dpi)) else {
            return false;
        };
        let doc = current.key.doc();
        let clip = current.key.clip;
        drop(state);
        let result = scene.stage.host.edit_project(scene.project, |p| {
            let open = bank::opened(p)?;
            if open.doc != doc || open.selected().map(|s| s.id) != clip {
                return Err(AppError::conflict("The clip changed"));
            }
            keying::select_bone(p, bone, input.ctrl())
        });
        if let Err(error) = result {
            tracing::warn!("Animation bone pick: {error}")
        }
        true
    }
}
