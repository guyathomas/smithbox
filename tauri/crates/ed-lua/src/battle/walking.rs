//! First person on the Lua viewer's flat floor. Movement belongs to the
//! renderer frame, while interrupt firings and timed target effects use
//! the same clock as the NPC's Time Act.
use super::geometry::{direction, flat, yaw, Scene};
use sb_io::Vector3;
use sb_render::viewport_host::{CameraOrder, Walk};
use sb_settings::{KeybindId, LuaEditorSettings};
use sb_viewport::{MouseButton, Transform, ViewMode, ViewportCamera};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Attack,
    Guard,
    Estus,
    Roll,
    Jump,
}

use Action::*;

impl Action {
    pub fn key(self) -> &'static str {
        match self {
            Attack => "LUA_FirstPerson_Action_Attack",
            Guard => "LUA_FirstPerson_Action_Guard",
            Estus => "LUA_FirstPerson_Action_Estus",
            Roll => "LUA_FirstPerson_Action_Roll",
            Jump => "LUA_FirstPerson_Action_Jump",
        }
    }

    fn settings(self, cfg: &LuaEditorSettings) -> (&str, &str, f32) {
        match self {
            Attack => (
                &cfg.LuaEditor_FirstPerson_Attack_Interrupt,
                &cfg.LuaEditor_FirstPerson_Attack_SpEffects,
                cfg.LuaEditor_FirstPerson_Attack_Duration,
            ),
            Guard => (
                &cfg.LuaEditor_FirstPerson_Guard_Interrupt,
                &cfg.LuaEditor_FirstPerson_Guard_SpEffects,
                cfg.LuaEditor_FirstPerson_Guard_Duration,
            ),
            Estus => (
                &cfg.LuaEditor_FirstPerson_Estus_Interrupt,
                &cfg.LuaEditor_FirstPerson_Estus_SpEffects,
                cfg.LuaEditor_FirstPerson_Estus_Duration,
            ),
            Roll => (
                &cfg.LuaEditor_FirstPerson_Roll_Interrupt,
                &cfg.LuaEditor_FirstPerson_Roll_SpEffects,
                cfg.LuaEditor_FirstPerson_Roll_Duration,
            ),
            Jump => (
                &cfg.LuaEditor_FirstPerson_Jump_Interrupt,
                &cfg.LuaEditor_FirstPerson_Jump_SpEffects,
                cfg.LuaEditor_FirstPerson_Jump_Duration,
            ),
        }
    }
}

pub(super) fn parse_ids(text: &str) -> impl Iterator<Item = i32> + '_ {
    let mut seen = HashSet::new();
    text.split([',', ' ', ';']).filter_map(|s| s.trim().parse().ok()).filter(move |&id| id > 0 && seen.insert(id))
}

#[derive(Debug)]
pub(super) struct Walking {
    pub captured: bool,
    pub guarding: bool,
    pub feet: Vector3,
    pub front: Vector3,
    pub effects: BTreeMap<i32, f32>,
    pub last: Option<(Action, f32)>,
    vertical: f32,
    roll_left: f32,
    roll_dir: Vector3,
    saved: Transform,
    mode: ViewMode,
    starting: bool,
    skip: bool,
    focused: bool,
}

/// The caller applies these in order, so the effects are already on the
/// player when a script asks about them in its interrupt handler.
pub(super) enum Change {
    Activate(i32),
    Fire(Action, String),
}

impl Walking {
    pub fn new(camera: ViewportCamera, scene: Scene) -> Self {
        let feet = flat(scene.point());
        let offset = flat(scene.character.unwrap_or_default().feet - feet);
        let front = if offset.length_squared() > 1e-4 { offset.normalize() } else { Vector3::UNIT_Z };
        Self {
            captured: true,
            guarding: false,
            feet,
            front,
            effects: BTreeMap::new(),
            last: None,
            vertical: 0.0,
            roll_left: 0.0,
            roll_dir: Vector3::ZERO,
            saved: camera.transform,
            mode: camera.view_mode,
            starting: true,
            skip: true,
            focused: false,
        }
    }

    pub fn restore(self, order: &mut CameraOrder) {
        self.restore_to(order.camera, order.settings);
    }

    pub fn restore_to(self, camera: &mut ViewportCamera, settings: &sb_settings::ViewportSettings) {
        if camera.view_mode != self.mode {
            camera.set_view_mode(self.mode, settings);
        }
        camera.transform = self.saved;
    }

    pub fn capture(&mut self, captured: bool) {
        if !captured {
            self.guarding = false;
        }
        self.captured = captured;
        self.focused = false;
        self.skip = true;
    }

    pub fn expire(&mut self, now: f32) {
        self.effects.retain(|_, until| *until >= now);
    }

    fn keep(&mut self, action: Action, cfg: &LuaEditorSettings, now: f32, changes: &mut Vec<Change>) {
        let (_, ids, duration) = action.settings(cfg);
        let until = now + duration.max(0.05);
        for id in parse_ids(ids) {
            let current = self.effects.get(&id).copied().filter(|&end| end >= now);
            self.effects.insert(id, current.unwrap_or_default().max(until));
            if current.is_none() {
                changes.push(Change::Activate(id));
            }
        }
    }

    fn perform(
        &mut self,
        action: Action,
        cfg: &LuaEditorSettings,
        now: f32,
        character: Vector3,
        changes: &mut Vec<Change>,
    ) {
        self.last = Some((action, now));
        self.keep(action, cfg, now, changes);
        let (interrupt, _, _) = action.settings(cfg);
        if !interrupt.is_empty() {
            changes.push(Change::Fire(action, interrupt.trim().to_owned()));
        }
        if action == Attack && cfg.LuaEditor_FirstPerson_Attack_Damaged {
            let d = flat(character - self.feet);
            let in_front = d.length() < 1e-4 || d.normalize().dot(self.front) >= (std::f32::consts::PI / 3.0).cos();
            if d.length() <= cfg.LuaEditor_FirstPerson_Attack_Reach && in_front {
                changes.push(Change::Fire(action, "Damaged".to_owned()));
            }
        }
    }

    fn grounded(&self) -> bool {
        self.feet.y <= 0.0 && self.vertical <= 0.0
    }

    fn move_by(&mut self, cfg: &LuaEditorSettings, dt: f32, movement: Option<(Vector3, bool)>) {
        if self.roll_left > 0.0 {
            let speed = cfg.LuaEditor_FirstPerson_Roll_Distance / cfg.LuaEditor_FirstPerson_Roll_Time.max(0.05);
            self.feet += self.roll_dir * speed * dt.min(self.roll_left);
            self.roll_left -= dt;
        } else if let Some((movement, run)) = movement {
            let movement = if movement.length_squared() > 1.0 { movement.normalize() } else { movement };
            let speed = if self.guarding {
                cfg.LuaEditor_FirstPerson_Walk_Speed * 0.5
            } else if run {
                cfg.LuaEditor_FirstPerson_Run_Speed
            } else {
                cfg.LuaEditor_FirstPerson_Walk_Speed
            };
            self.feet += movement * speed * dt;
            self.roll_dir = if movement.length_squared() > 1e-4 { movement.normalize() } else { self.front };
        }
        if self.feet.y > 0.0 || self.vertical > 0.0 {
            self.vertical -= 20.0 * dt;
            self.feet.y += self.vertical * dt;
            if self.feet.y <= 0.0 {
                self.feet.y = 0.0;
                self.vertical = 0.0;
            }
        }
    }

    fn act(
        &mut self,
        cfg: &LuaEditorSettings,
        input: &sb_viewport::Input,
        now: f32,
        character: Vector3,
    ) -> Vec<Change> {
        use KeybindId::*;
        let mut changes = vec![];
        if input.is_button_pressed(MouseButton::Left) {
            self.perform(Attack, cfg, now, character, &mut changes);
        }
        let held = input.is_button_down(MouseButton::Right);
        if held && !self.guarding {
            self.perform(Guard, cfg, now, character, &mut changes);
        } else if held {
            self.keep(Guard, cfg, now, &mut changes);
        }
        self.guarding = held;
        if input.is_pressed(LuaEditor_FirstPerson_Estus) {
            self.perform(Estus, cfg, now, character, &mut changes);
        }
        if input.is_pressed(LuaEditor_FirstPerson_Roll) && self.grounded() && self.roll_left <= 0.0 {
            self.roll_left = cfg.LuaEditor_FirstPerson_Roll_Time;
            if self.roll_dir.length_squared() < 1e-4 {
                self.roll_dir = self.front;
            }
            self.perform(Roll, cfg, now, character, &mut changes);
        }
        if input.is_pressed(MapEditor_FirstPerson_Jump) && self.grounded() {
            self.vertical = cfg.LuaEditor_FirstPerson_Jump_Speed;
            self.feet.y = 0.001;
            self.perform(Action::Jump, cfg, now, character, &mut changes);
        }
        changes
    }

    /// None on the second release press. Browser pointer lock grants the
    /// capture outside this frame, including when a click resumes the walk.
    pub fn frame(
        &mut self,
        frame: &mut Walk,
        cfg: &LuaEditorSettings,
        now: f32,
        character: Vector3,
    ) -> Option<Vec<Change>> {
        use KeybindId::*;
        let camera = &mut frame.camera;
        if self.starting {
            self.starting = false;
            if camera.view_mode != ViewMode::Perspective {
                camera.set_view_mode(ViewMode::Perspective, frame.settings);
            }
            camera.transform.set_euler(Vector3::new(0.0, yaw(self.front), 0.0));
        }
        let input = &frame.input;
        let lost = self.focused && !frame.has_focus;
        self.focused = frame.has_focus;
        if lost {
            self.capture(false);
        } else if input.is_pressed(MapEditor_FirstPerson_Release) {
            if !self.captured {
                return None;
            }
            self.capture(false);
        }
        let movement = self.captured.then(|| {
            let mut angles = camera.transform.euler();
            let speed = camera.turn_speed * frame.settings.Viewport_Camera_Sensitivity;
            angles.y += input.motion.x * speed;
            angles.x = (angles.x + input.motion.y * speed).clamp(-1.55, 1.55);
            angles.z = 0.0;
            camera.transform.set_euler(angles);
            let m = camera.transform.rotation_matrix();
            self.front = direction(Vector3::new(m.m31, 0.0, m.m33), self.front);
            let side = direction(Vector3::new(m.m11, 0.0, m.m13), Vector3::UNIT_X);
            let held = |key| if input.is_down(key) { 1.0 } else { 0.0 };
            let movement =
                self.front * (held(MoveForward) - held(MoveBackward)) + side * (held(MoveRight) - held(MoveLeft));
            (movement, input.is_down(MapEditor_FirstPerson_Run))
        });
        self.move_by(cfg, input.dt, movement);
        let changes = if self.captured && !std::mem::take(&mut self.skip) {
            self.act(cfg, input, now, character)
        } else {
            vec![]
        };
        camera.transform.position = self.feet + Vector3::UNIT_Y * cfg.LuaEditor_FirstPerson_Eye_Height;
        Some(changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_settings::Settings;
    #[test]
    fn close_attacks_deal_damage_once_and_active_effects_are_only_extended() {
        let settings = Settings::default();
        let mut walk = Walking::new(ViewportCamera::new(Default::default(), &settings.viewport), Scene::default());
        let mut cfg = settings.lua_editor;
        cfg.LuaEditor_FirstPerson_Attack_SpEffects = "301 301".into();
        let mut changes = vec![];
        let front = walk.feet + walk.front;
        walk.perform(Attack, &cfg, 0., front, &mut changes);
        assert!(
            matches!(&changes[..],[Change::Activate(301),Change::Fire(Attack,s),Change::Fire(Attack,d)] if s=="FindAttack"&&d=="Damaged")
        );
        changes.clear();
        walk.perform(Attack, &cfg, 0.3, walk.feet - walk.front, &mut changes);
        assert!(matches!(&changes[..],[Change::Fire(Attack,s)] if s=="FindAttack"));
        walk.expire(0.79);
        assert!(walk.effects.contains_key(&301));
        walk.expire(0.81);
        assert!(walk.effects.is_empty());
    }
    #[test]
    fn diagonal_walk_normalizes_guard_slows_and_roll_clamps_last_tick() {
        let settings = Settings::default();
        let cfg = &settings.lua_editor;
        let mut walk = Walking::new(ViewportCamera::new(Default::default(), &settings.viewport), Scene::default());
        let start = walk.feet;
        walk.guarding = true;
        walk.move_by(cfg, 0.5, Some((Vector3::UNIT_X + Vector3::UNIT_Z, true)));
        assert!(((walk.feet - start).length() - cfg.LuaEditor_FirstPerson_Walk_Speed * 0.25).abs() < 1e-5);
        walk.roll_left = cfg.LuaEditor_FirstPerson_Roll_Time;
        let start = walk.feet;
        walk.move_by(cfg, 1., None);
        assert!(((walk.feet - start).length() - cfg.LuaEditor_FirstPerson_Roll_Distance).abs() < 1e-5);
        walk.vertical = cfg.LuaEditor_FirstPerson_Jump_Speed;
        walk.move_by(cfg, 0.05, None);
        assert!(walk.feet.y > 0.);
        walk.move_by(cfg, 0.5, None);
        assert!(walk.grounded());
    }
}
