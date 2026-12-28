//! The playhead in the window sends a frame and rate. Sample it on the
//! render thread, independently of webview repaint speed, also for FX.
use super::{
    cameras,
    gizmo::{Motion, Pending, Selection, Target},
    ground::Standing,
    overlay::{Moving, Preview},
    prepare::Current,
    timing::Clock,
    Scene,
};
use crate::ui::{scene, views, words};
use ed_map::scene::rendering;
use sb_contract::{event::ViewChange, Project};
use sb_io::{Matrix4x4, Vector2, Vector3};
use sb_render::{
    presenter::Change,
    scene_pipeline::SceneLight,
    viewport_host::{Stage, Surroundings, ToolFrame, ViewportOwner},
};
use sb_settings::{MousebindId, Settings, ViewportSettings};
use sb_viewport::{Drag, GizmoTarget, Transform, ViewportCamera};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Instant};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub(super) enum Pick {
    Place,
    Actor,
}
#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub serial: u32,
    pub pick: Pick,
    pub point: Option<Vector3>,
}
#[derive(Clone, Copy)]
pub(super) struct Still {
    pub serial: u64,
    pub frame: f32,
    pub through: bool,
}

#[derive(Default)]
pub(super) struct State {
    pub current: Option<Current>,
    pub ticket: u32,
    pub clock: Clock,
    pub capture: Option<Still>,
    pub capture_serial: u64,
    pub dirty: bool,
    pub frame: f32,
    pub playing: bool,
    pub through: bool,
    pub selection: Option<Selection>,
    pub standing: Standing,
    pub pending: Option<Pending>,
    pub writing: bool,
    groups: Option<(u32, bool, Option<String>)>,
    pub preview: Option<Motion>,
    pub warning: Option<String>,
    pub picking: Option<Pick>,
    pub pick_request: u32,
    pub hit: Option<Hit>,
    pub scale: f32,
    first: bool,
    moving: Moving,
    eye: Option<(Vector3, Vector3)>,
}

impl State {
    pub fn busy(&self) -> bool {
        self.capture.is_some() || self.pending.is_some() || self.writing
    }

    pub fn install(&mut self, p: &Project, scene: &Scene, next: Option<Current>) {
        let active = |c: &Current| (c.script.key.doc, c.script.key.cut);
        let switched = self.current.as_ref().map(active) != next.as_ref().map(active);
        if let Some(mut previous) = self.current.take() {
            previous.unbind();
        }
        self.current = next;
        self.ticket = self.ticket.wrapping_add(1);
        self.dirty = true;
        self.first = switched;
        self.warning = None;
        self.capture = None;
        self.preview = None;
        self.pending = None;
        self.moving = Moving::default();
        self.eye = None;
        self.picking = None;
        self.hit = None;
        if switched {
            self.frame = 0.;
            self.playing = false;
            self.clock = Clock::default();
        }
        if let Some(current) = &mut self.current {
            current.bind();
            if p.shared.get::<Settings>().cutscene_editor.CutsceneEditor_Diagnostics_Log {
                if switched {
                    if let Ok(text) = scene::describe(p, scene.view) {
                        let map = current.map.as_ref().map_or("none", |m| m.key.name.as_str());
                        tracing::info!("{text}\n  map: {map}");
                    }
                }
                if let Some(fx) = &current.effects {
                    fx.diagnose(&current.script, &current.actors);
                }
            }
            self.frame = self.frame.clamp(0., (current.script.frames - 1) as f32);
            if let Some(audio) = &mut current.audio {
                audio.arm(self.frame, self.playing)
            }
        }
        self.groups(p, scene);
    }
    pub fn groups(&mut self, p: &Project, scene: &Scene) {
        let settings = p.shared.get::<Settings>();
        if let Some((current, map)) = self.current.as_ref().and_then(|c| Some((c, c.map.as_ref()?))) {
            let chosen = super::chosen(p, &current.script.key.file, &map.key.name);
            let key =
                (self.ticket, settings.cutscene_editor.CutsceneEditor_Map_Use_Draw_Groups, chosen.map(str::to_owned));
            if self.groups.as_ref() != Some(&key) {
                self.standing = map.apply(&current.script, &settings, chosen);
                self.groups = Some(key);
                if settings.cutscene_editor.CutsceneEditor_Diagnostics_Log {
                    let group = &self.standing;
                    let count = group.active.iter().map(|w| w.count_ones()).sum::<u32>();
                    let summary = words(
                        p,
                        "CUTSCENE_Map_Groups_Log",
                        &[
                            &group.on.as_deref().unwrap_or("-"),
                            &count,
                            &group.visible,
                            &map.backdrop.parts.len(),
                            &group.hidden_cast,
                        ],
                    );
                    tracing::info!("{summary}");
                }
            }
        } else {
            self.standing = Standing::default();
            self.groups = None;
        }
        self.dirty = true;
        scene.stage.viewport.changed();
    }
    pub fn select(&mut self, p: &Project, scene: &Scene) {
        let selection = Selection::of(p, scene.view);
        if selection != self.selection {
            self.selection = selection;
            self.preview = None;
            self.moving.refresh();
        }
        self.dirty = true;
        scene.stage.viewport.changed();
    }
    pub fn target(&self, stage: &Stage) -> Option<GizmoTarget<Target>> {
        if self.busy() || self.picking.is_some() {
            return None;
        }
        let settings = stage.host.shared.get::<Settings>();
        self.selection?.target(
            &self.current.as_ref()?.script,
            self.ticket,
            self.frame,
            settings.cutscene_editor.CutsceneEditor_Look_Through_Camera,
            &settings,
        )
    }
    fn draw(
        &mut self,
        scene: &Scene,
        now: Instant,
        camera: &mut ViewportCamera,
        lights: &mut Vec<SceneLight>,
    ) -> Change {
        let stage = &scene.stage;
        let settings = stage.host.shared.get::<Settings>();
        let Some(current) = &mut self.current else {
            lights.clear();
            if std::mem::take(&mut self.through) {
                camera.fov_override = None
            }
            return if std::mem::take(&mut self.dirty) { Change::Still } else { Change::None };
        };
        let script = &current.script;
        let (frame, playing) = self.capture.map_or_else(|| self.clock.sample(now), |c| (c.frame, false));
        let frame = frame.clamp(0., (script.frames - 1) as f32);
        let through = self.capture.map_or(settings.cutscene_editor.CutsceneEditor_Look_Through_Camera, |c| c.through);
        let active = cameras::active(&script.cameras, frame).map(|shot| Motion::camera(self.preview.as_ref(), shot));
        let moved = Motion::placements(self.preview.as_ref(), &script.placements);
        let placements = &*moved;
        let was_through = self.through;
        self.through = through && active.is_some_and(|shot| shot.place(camera, placements, frame, &settings));
        if was_through && !self.through {
            camera.fov_override = None;
        }
        if self.first && !self.through {
            if let Some(start) = cameras::active(&script.cameras, 0.).filter(|c| c.has_track()) {
                camera.transform = start.transform(placements, 0., &settings);
            }
        }
        self.first = false;
        let eye = (camera.transform.position, Vector3::UNIT_Z.rotate(camera.transform.rotation));
        let changed = self.dirty || self.frame != frame || self.playing != playing || self.through != was_through;
        self.dirty = false;
        self.frame = frame;
        self.playing = playing;
        if changed {
            let resources = &scene.assets.resources;
            for (role, actor) in script.roles.iter().zip(&mut current.actors) {
                if let Some(actor) = actor {
                    let offset = Motion::actor(self.preview.as_ref(), role.id);
                    actor.draw(
                        role,
                        placements,
                        offset,
                        frame,
                        script.vertices.get(&role.id),
                        resources.default_pool(),
                    );
                }
            }
            if let Some(audio) = &mut current.audio {
                audio.update(now, frame, playing, &settings, stage)
            }
        }
        if changed || self.eye != Some(eye) {
            self.eye = Some(eye);
            lights.clear();
            if let Some(fx) = &mut current.effects {
                let locations = |id, dummy, historical| {
                    let Some((i, r)) = script.roles.iter().enumerate().find(|(_, r)| r.id == id) else {
                        return Matrix4x4::IDENTITY;
                    };
                    let root = Motion::actor(self.preview.as_ref(), r.id) * r.cut_root(placements, historical);
                    current.actors[i]
                        .as_ref()
                        .map_or_else(|| r.root(historical, root), |a| a.at(r, dummy, historical, root))
                };
                if let Err(error) = fx.draw(frame, eye.0, eye.1, placements, locations) {
                    self.warning = Some(error.message)
                }
                lights.extend_from_slice(fx.player.lights());
            }
        }
        let preview = Preview { motion: self.preview.as_ref(), placements };
        let path = current.path.update(stage, script, preview, now).unwrap_or_else(|e| {
            self.warning = Some(e.message);
            false
        });
        let moving = self
            .moving
            .update(stage, (current, preview), frame, cameras::aspect(camera), self.through, now)
            .unwrap_or_else(|e| {
                self.warning = Some(e.message);
                false
            });
        if playing || moving || path {
            Change::Moving
        } else if changed {
            Change::Still
        } else {
            Change::None
        }
    }
}

pub(super) struct Owner {
    scene: Arc<Scene>,
    environment: rendering::Frame,
    lights: Vec<SceneLight>,
    pressed: Option<Vector2>,
}
impl Owner {
    pub fn new(scene: Arc<Scene>) -> Self {
        Self { scene, environment: Default::default(), lights: vec![], pressed: None }
    }
    fn paint(&mut self, now: Instant, camera: &mut ViewportCamera, capturing: bool) -> Change {
        let change = {
            let mut state = self.scene.state.lock();
            // A held shot belongs only to the offscreen camera. Connected
            // canvases can still request frames while a capture settles.
            if !capturing && state.capture.is_some() {
                return Change::None;
            }
            state.draw(&self.scene, now, camera, &mut self.lights)
        };
        if self.environment.refresh(&self.scene.preview) && change == Change::None {
            Change::Still
        } else {
            change
        }
    }
    fn notify(&self) {
        let _ = self.scene.stage.host.read_project(self.scene.project, |p| {
            views::emit(p, self.scene.view, ViewChange::Active);
            Ok(())
        });
    }
}
impl ViewportOwner for Owner {
    type Target = Target;
    fn surroundings(&self, _: Vector3, _: &ViewportSettings) -> Surroundings<'_> {
        Surroundings { lights: &self.lights, ..self.environment.surroundings() }
    }
    fn advance(&mut self, now: Instant, camera: &mut ViewportCamera, _: &ViewportSettings) -> Change {
        self.paint(now, camera, false)
    }
    fn advance_capture(&mut self, now: Instant, camera: &mut ViewportCamera, _: &ViewportSettings) -> Change {
        self.paint(now, camera, true)
    }
    fn holds_camera(&self) -> bool {
        let state = self.scene.state.lock();
        state.capture.is_some() || state.through
    }
    fn refuses_edits(&self) -> bool {
        let state = self.scene.state.lock();
        state.busy()
    }
    fn target(&mut self, _: &ViewportSettings) -> Option<GizmoTarget<Target>> {
        self.scene.state.lock().target(&self.scene.stage)
    }
    fn selection(&mut self, _: &ViewportSettings) -> Option<Transform> {
        self.scene.state.lock().target(&self.scene.stage).map(|t| t.place)
    }
    fn drag(&mut self, drag: &Drag<Target>) {
        self.pressed = None;
        let mut state = self.scene.state.lock();
        if state.ticket != drag.what.ticket || state.selection != Some(drag.what.selection) || state.busy() {
            return;
        }
        let Some(current) = state.current.as_ref() else { return };
        let motion = Motion::from_drag(&current.script, drag, &self.scene.stage.host.shared.get::<Settings>());
        let pending = if drag.is_over {
            motion.clone().map(|motion| Pending {
                motion,
                key: current.script.key.clone(),
                selected: drag.what.selection,
            })
        } else {
            None
        };
        if let Some(current) = state.current.as_mut() {
            current.path.refresh();
        }
        state.preview = motion;
        state.dirty = true;
        state.moving.refresh();
        let update = pending.is_some();
        state.pending = pending;
        drop(state);
        if update {
            self.notify()
        }
    }
    fn use_tools(&mut self, tools: &mut ToolFrame) -> bool {
        let mut state = self.scene.state.lock();
        let Some(pick) = state.picking else {
            self.pressed = None;
            return false;
        };
        let select = MousebindId::Viewport_Picking_Action;
        let pointer = tools.input.pointer;
        if tools.input.is_mouse_pressed(select) {
            self.pressed = tools.can_pick.then_some(pointer)
        }
        if !tools.input.is_mouse_released(select) {
            return self.pressed.is_some();
        }
        let Some(start) = self.pressed.take().filter(|_| tools.can_pick) else { return false };
        if (pointer - start).length() > 5. * state.scale.clamp(0.25, 8.) {
            return false;
        }
        let point =
            state.current.as_ref().and_then(|c| c.map.as_ref()?.ground.point(tools.ray.origin, tools.ray.direction));
        let serial = state.hit.map_or(1, |h| h.serial.wrapping_add(1));
        state.hit = Some(Hit { pick, point, serial });
        if point.is_some() {
            state.picking = None
        }
        drop(state);
        self.notify();
        true
    }
}
