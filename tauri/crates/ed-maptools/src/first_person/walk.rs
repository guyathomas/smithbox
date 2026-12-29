//! The camera is owned by the viewport thread. The UI only switches modes.
//! The last saved editor camera is restored by a queued camera order on exit.
use super::spawn::{Player, Spawn};
use sb_collision::world::{CollisionSet, Controller, Input, NO_MATERIAL};
use sb_io::Vector3;
use sb_render::viewport_host::{CameraOrder, Walk};
use sb_settings::{KeybindId, MapEditorSettings};
use sb_viewport::{Transform, ViewMode, ViewportCamera};
use serde::Serialize;
use ts_rs::TS;

const RELEASE: KeybindId = KeybindId::MapEditor_FirstPerson_Release;

#[derive(Debug, Clone, Serialize, TS)]
pub(super) struct Walking {
    pub captured: bool,
    pub feet: [f32; 3],
    pub grounded: bool,
    pub noclip: bool,
    pub material: Option<u32>,
}

pub(super) struct Session {
    saved: Transform,
    mode: ViewMode,
    pub body: Controller,
    pub captured: bool,
    pub message: Option<&'static str>,
    pub hidden: bool,
    starting: bool,
    had_focus: bool,
}

fn flat(look: Vector3) -> Vector3 {
    let forward = Vector3::new(look.x, 0., look.z);
    if forward.length_squared() < 1e-8 {
        Vector3::ZERO
    } else {
        forward.normalize()
    }
}

fn limited(v: Vector3) -> Vector3 {
    if v.length_squared() > 1. {
        v.normalize()
    } else {
        v
    }
}

fn read(input: &sb_viewport::Input, camera: &ViewportCamera) -> (Input, Vector3) {
    use KeybindId::*;
    let held = |id| if input.is_down(id) { 1.0 } else { 0.0 };
    let forward = held(MoveForward) - held(MoveBackward);
    let right = held(MoveRight) - held(MoveLeft);
    let m = camera.transform.rotation_matrix();
    let look = Vector3::new(m.m31, m.m32, m.m33).normalize();
    let side = flat(Vector3::new(m.m11, m.m12, m.m13)) * right;
    let command = Input {
        movement: limited(flat(look) * forward + side),
        fly: limited(look * forward + side),
        run: input.is_down(MapEditor_FirstPerson_Run),
        jump: input.is_pressed(MapEditor_FirstPerson_Jump),
        rise: input.is_down(MapEditor_FirstPerson_Jump),
    };
    (command, look)
}

impl Session {
    pub fn new(camera: ViewportCamera, config: &MapEditorSettings, set: &CollisionSet, spawn: Spawn) -> Self {
        let player = Player::new(config);
        let mut body = Controller::new(player.capsule, player.settings);
        body.kill_height = set.bounds().map_or(-50., |(min, _)| min.y - 50.);
        body.reset(spawn.feet);
        Self {
            saved: camera.transform,
            mode: camera.view_mode,
            body,
            message: None,
            captured: false,
            hidden: config.MapEditor_FirstPerson_Hide_Helpers,
            starting: true,
            had_focus: false,
        }
    }

    pub fn info(&self) -> Walking {
        let p = &self.body;
        Walking {
            captured: self.captured,
            feet: super::xyz(p.feet),
            grounded: p.grounded,
            noclip: p.noclip,
            material: (p.grounded && p.ground_material != NO_MATERIAL).then_some(p.ground_material),
        }
    }

    pub fn capture(&mut self, active: bool) {
        self.captured = active;
        self.had_focus = false;
    }

    pub fn restore(self, order: &mut CameraOrder, keep: bool, eye: f32) {
        if order.camera.view_mode != self.mode {
            order.camera.set_view_mode(self.mode, order.settings);
        }
        if keep {
            order.camera.transform.position = self.body.feet + Vector3::UNIT_Y * eye;
        } else {
            order.camera.transform = self.saved;
        }
    }

    /// Returns true only for a second release, which exits walking.
    pub fn frame(&mut self, frame: &mut Walk, world: &CollisionSet, player: Player, spawn: Spawn) -> bool {
        use KeybindId::*;
        let camera = &mut frame.camera;
        if self.starting {
            if camera.view_mode != ViewMode::Perspective {
                camera.set_view_mode(ViewMode::Perspective, frame.settings);
            }
            let yaw = camera.transform.euler().y;
            camera.transform.set_euler(Vector3::new(0., yaw, 0.));
            self.starting = false;
        }
        let body = &mut self.body;
        body.capsule = player.capsule;
        body.settings = player.settings;
        let input = &mut frame.input;
        // The Enter button grants pointer lock before the presenter receives
        // the first canvas key. Only a transition away is a focus loss.
        let lost_focus = self.had_focus && !frame.has_focus;
        self.had_focus = frame.has_focus;
        if lost_focus {
            self.captured = false;
        } else if input.is_pressed(RELEASE) {
            if !self.captured {
                return true;
            }
            self.captured = false;
        } else if self.captured {
            let mut angles = camera.transform.euler();
            let rate = camera.turn_speed * frame.settings.Viewport_Camera_Sensitivity;
            angles.y += input.motion.x * rate;
            angles.x = (angles.x + input.motion.y * rate).clamp(-1.55, 1.55);
            angles.z = 0.;
            camera.transform.set_euler(angles);
            let (command, look) = read(input, camera);
            if input.is_pressed(MapEditor_FirstPerson_Noclip) {
                self.message = if !body.set_noclip(world, !body.noclip) {
                    Some("Noclip_Stuck")
                } else if body.noclip {
                    Some("Noclip_On")
                } else {
                    None
                };
            }
            if input.is_pressed(MapEditor_FirstPerson_Teleport) {
                let eye = body.feet + Vector3::UNIT_Y * player.eye;
                self.message =
                    match Controller::find_standing_spot(world, body.capsule, body.settings, eye, look, 5000.) {
                        Some((feet, _)) => {
                            body.teleport(feet);
                            None
                        }
                        None if world.ray_cast(eye, look, 5000.).is_some() => Some("Teleport_No_Room"),
                        None => Some("Teleport_Nothing"),
                    };
            }
            body.update(world, command, input.dt);
            if body.fell_out {
                body.reset(spawn.feet);
                self.message = Some("Fell_Out");
            }
        }
        camera.transform.position = body.interpolated_feet() + Vector3::UNIT_Y * player.eye;
        false
    }
}
