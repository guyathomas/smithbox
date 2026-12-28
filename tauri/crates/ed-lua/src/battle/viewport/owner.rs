//! Render-thread updates. The project lock is released before submitting
//! bullet geometry or effect draws, which can allocate GPU resources.
use super::Scene;
use crate::{
    battle::{walking, Battle},
    sim::LuaFiredBy,
};
use ed_fx::display::Player;
use ed_map::scene::rendering::Frame;
use sb_contract::Result;
use sb_io::Vector3;
use sb_render::{
    debug_primitives::{BufferedLines, Lines},
    presenter::Change,
    viewport_host::{Surroundings, ViewportOwner, Walk},
};
use sb_settings::{GizmosMode, Settings, ViewportSettings};
use sb_viewport::{Drag, GizmoTarget, Transform, ViewportCamera};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub(super) struct Owner {
    scene: Arc<Scene>,
    environment: Frame,
    fx: Player,
    lines: BufferedLines,
    clock: Option<Instant>,
    drawn: Option<Instant>,
}

impl Owner {
    pub fn new(scene: Arc<Scene>) -> Self {
        Self {
            fx: Player::new(&scene.stage),
            scene,
            environment: Frame::default(),
            lines: BufferedLines::default(),
            clock: None,
            drawn: None,
        }
    }
    fn draw(
        &mut self,
        now: Instant,
        camera: &mut ViewportCamera,
        settings: &ViewportSettings,
        cfg: &Settings,
    ) -> Result<Change> {
        let mut state = self.scene.runtime.state.lock();
        if state.stage != Some(self.scene.token) {
            return Ok(Change::None);
        }
        let a = &mut state.actors;
        if a.frame_pending && a.walking.is_none() {
            if let Some(bounds) = a.bounds() {
                camera.fit_box(bounds, settings);
                a.frame_pending = false;
            }
        }
        let view = camera.view(settings);
        a.time.effect_count = a.time.draw(&mut self.fx, view.position, view.forward)?;
        if !self.lines.is_updating()
            && self.drawn.is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_millis(33))
        {
            let mut lines = Lines::default();
            a.time.lines(&cfg.lua_editor, |local, world| lines.extend_transformed(local, world));
            self.lines.show(&self.scene.stage, lines, false)?;
            self.drawn = Some(now);
        }
        let active = a.body.is_some()
            || a.target.is_some()
            || a.walking.is_some()
            || cfg.lua_editor.LuaEditor_Team_Role_Mode == 1 && state.situation.is_some();
        Ok(if self.lines.update() || active && state.capture.is_none() { Change::Moving } else { Change::None })
    }
    fn target(&self, state: &Battle) -> Option<Transform> {
        if state.stage != Some(self.scene.token) || state.actors.walking.is_some() || state.capture.is_some() {
            return None;
        }
        let pose = state.actors.scene().target?;
        Some(Transform::from_euler(pose.feet, Vector3::ZERO))
    }
}

impl ViewportOwner for Owner {
    type Target = u32;

    fn surroundings(&self, _: Vector3, _: &ViewportSettings) -> Surroundings<'_> {
        Surroundings { lights: self.fx.lights(), ..self.environment.surroundings() }
    }

    fn advance(&mut self, now: Instant, camera: &mut ViewportCamera, settings: &ViewportSettings) -> Change {
        let scene = &self.scene;
        let environment = self.environment.refresh(&scene.preview);
        let dt = self.clock.replace(now).map_or(0., |old| now.saturating_duration_since(old).as_secs_f32().min(0.25));
        let update = scene.stage.host.read_project(scene.project, |p| {
            let cfg = p.shared.get::<Settings>();
            let mut held = scene.runtime.state.lock();
            if held.stage != Some(scene.token) {
                return Ok(None);
            }
            if !held.book.matches(p) {
                held.stop();
                held.actors.player.stop();
                return Ok(None);
            }
            let dt = if scene.runtime.worker.is_locked() { 0. } else { dt };
            held.advance(p, dt, &cfg);
            Ok(Some(cfg))
        });
        let Ok(Some(cfg)) = update else { return Change::None };
        match self.draw(now, camera, settings, &cfg) {
            Ok(Change::None) if environment => Change::Still,
            Ok(change) => change,
            Err(error) => {
                self.scene.runtime.state.lock().actors.problem = Some(error.message);
                Change::Still
            }
        }
    }
    fn refuses_edits(&self) -> bool {
        let state = self.scene.runtime.state.lock();
        state.stage != Some(self.scene.token) || state.capture.is_some()
    }
    fn holds_camera(&self) -> bool {
        let state = self.scene.runtime.state.lock();
        state.stage == Some(self.scene.token) && state.actors.walking.is_some()
    }
    fn walk(&mut self, frame: &mut Walk) -> bool {
        let scene = &self.scene;
        if !self.holds_camera() {
            return false;
        }
        scene
            .stage
            .host
            .read_project(scene.project, |p| {
                let settings = p.shared.get::<Settings>();
                let cfg = &settings.lua_editor;
                let mut state = scene.runtime.state.lock();
                if state.stage != Some(scene.token) || state.capture.is_some() || !state.book.matches(p) {
                    return Ok(false);
                }
                let a = &mut state.actors;
                let feet = a.scene().character.unwrap_or_default().feet;
                let Some(mut walking) = a.walking.take() else {
                    return Ok(false);
                };
                let changes = a.body.as_ref().and_then(|_| walking.frame(frame, cfg, a.time.now, feet));
                let Some(changes) = changes else {
                    a.placement.walking_front = None;
                    walking.restore_to(frame.camera, frame.settings);
                    state.dirty = true;
                    return Ok(true);
                };
                a.walk(walking.feet, walking.front);
                a.walking = Some(walking);
                for change in changes {
                    match change {
                        walking::Change::Activate(id) => state.interrupts.target_sp_effect_activated(id),
                        walking::Change::Fire(action, kind) => {
                            state.fire(p, cfg, &kind, None, LuaFiredBy::Player(action.key()))
                        }
                    }
                }
                state.dirty = true;
                Ok(true)
            })
            .unwrap_or(false)
    }
    fn selection(&mut self, _: &ViewportSettings) -> Option<Transform> {
        Owner::target(self, &self.scene.runtime.state.lock())
    }
    fn target(&mut self, _: &ViewportSettings) -> Option<GizmoTarget<u32>> {
        let state = self.scene.runtime.state.lock();
        Some(GizmoTarget { what: state.stamp, place: Owner::target(self, &state)?, can_be_scaled: false })
    }
    fn drag(&mut self, drag: &Drag<u32>) {
        if drag.mode != GizmosMode::Translate {
            return;
        }
        let mut state = self.scene.runtime.state.lock();
        if drag.what != state.stamp || Owner::target(self, &state).is_none() {
            return;
        }
        let at = drag.to.position;
        if !at.x.is_finite() || !at.z.is_finite() {
            return;
        }
        state.actors.drag(Vector3::new(at.x, 0., at.z));
        state.dirty = true;
    }
}
