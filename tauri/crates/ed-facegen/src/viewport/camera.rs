//! Face-scale camera presets and continuous rotation about the last target.
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use std::time::Instant;

use sb_contract::{AppError, Result};
use sb_io::{Quaternion, Vector3};
use sb_render::presenter::Change;
use sb_settings::ViewportSettings;
use sb_viewport::{BoundingBox, ViewportCamera};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Deserialize, TS)]
pub enum Angle {
    Front,
    ThreeQuarter,
    Profile,
    Back,
}

#[derive(Deserialize, TS)]
#[serde(tag = "kind")]
pub enum FaceCameraAction {
    FrameFace,
    FrameBody,
    Angle { angle: Angle },
    Spin { playing: bool },
    Speed { speed: f32 },
}
#[derive(Clone, Copy, Serialize, TS)]
pub struct FaceCamera {
    pub playing: bool,
    pub speed: f32,
}

#[derive(Default, Clone, Copy)]
pub struct Bounds {
    pub head: Option<BoundingBox>,
    pub body: Option<BoundingBox>,
}

pub struct Framing {
    initial: bool,
    pending: bool,
    body: bool,
    yaw: f32,
    pub settings: FaceCamera,
    last: Option<Instant>,
}
impl Default for Framing {
    fn default() -> Self {
        Self {
            initial: true,
            pending: true,
            body: false,
            yaw: 0.,
            settings: FaceCamera { playing: false, speed: 20. },
            last: None,
        }
    }
}
impl Framing {
    pub fn control(&mut self, action: FaceCameraAction) -> Result<FaceCamera> {
        match action {
            FaceCameraAction::FrameFace => self.frame(false),
            FaceCameraAction::FrameBody => self.frame(true),
            FaceCameraAction::Angle { angle } => {
                self.initial = false;
                self.pending = true;
                self.yaw = match angle {
                    Angle::Front => 0.,
                    Angle::ThreeQuarter => FRAC_PI_4,
                    Angle::Profile => FRAC_PI_2,
                    Angle::Back => PI,
                }
            }
            FaceCameraAction::Spin { playing } => {
                self.settings.playing = playing;
                self.last = None;
            }
            FaceCameraAction::Speed { speed } => {
                if !(5.0..=90.0).contains(&speed) {
                    return Err(AppError::invalid("The turntable speed must be between 5 and 90 degrees per second"));
                }
                self.settings.speed = speed;
            }
        }
        Ok(self.settings)
    }

    fn frame(&mut self, body: bool) {
        self.initial = false;
        self.pending = true;
        self.body = body;
        self.yaw = 0.;
    }

    fn target(&self, bounds: Bounds) -> (Vector3, f32) {
        let sphere = |b: BoundingBox, min: f32| ((b.min + b.max) * 0.5, (b.min.distance(b.max) * 0.5).max(min));
        if self.body {
            bounds.body.map_or((Vector3::new(0., 0.9, 0.), 1.1), |b| sphere(b, 0.5))
        } else {
            bounds.head.map_or((Vector3::new(0., 1.58, 0.), 0.22), |b| sphere(b, 0.11))
        }
    }

    pub fn advance(
        &mut self,
        now: Instant,
        camera: &mut ViewportCamera,
        settings: &ViewportSettings,
        bounds: Bounds,
    ) -> Change {
        camera.speed_factor = 0.05;
        if self.initial && bounds.head.is_some() {
            self.frame(false)
        }
        if !self.pending && !self.settings.playing {
            return Change::None;
        }
        let (center, radius) = self.target(bounds);
        let distance = if self.pending {
            self.pending = false;
            let fov = camera.fov_override.unwrap_or(settings.Viewport_Camera_FOV);
            radius / (0.5 * fov.to_radians()).sin().max(0.001)
        } else {
            camera.transform.position.distance(center)
        };
        if self.settings.playing {
            let elapsed = self.last.replace(now).map_or(0., |last| now.saturating_duration_since(last).as_secs_f32());
            self.yaw = (self.yaw + self.settings.speed.to_radians() * elapsed) % TAU;
        }
        let rotation = Quaternion::from_axis_angle(Vector3::UNIT_Y, self.yaw);
        camera.transform.rotation = rotation;
        camera.transform.position = center - Vector3::UNIT_Z.rotate(rotation) * distance;
        camera.focus_distance = distance;
        if self.settings.playing {
            Change::Moving
        } else {
            Change::Still
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb_viewport::ViewportRect;
    use std::time::Duration;
    #[test]
    fn front_is_negative_z_and_a_rotating_profile_keeps_its_distance() {
        let settings = ViewportSettings { Viewport_Camera_FOV: 60., ..Default::default() };
        let mut camera = ViewportCamera::new(ViewportRect::default(), &settings);
        let mut framing = Framing::default();
        let now = Instant::now();
        let bounds = Bounds::default();
        framing.advance(now, &mut camera, &settings, bounds);
        assert!(camera.transform.position.distance(Vector3::new(0., 1.58, -0.44)) < 1e-5);
        framing.control(FaceCameraAction::Angle { angle: Angle::Profile }).unwrap();
        framing.control(FaceCameraAction::Spin { playing: true }).unwrap();
        framing.control(FaceCameraAction::Speed { speed: 90. }).unwrap();
        framing.advance(now, &mut camera, &settings, bounds);
        assert!(camera.transform.position.distance(Vector3::new(-0.44, 1.58, 0.)) < 1e-5);
        framing.advance(now + Duration::from_secs(1), &mut camera, &settings, bounds);
        assert!(camera.transform.position.distance(Vector3::new(0., 1.58, 0.44)) < 1e-5);
        framing.control(FaceCameraAction::FrameBody).unwrap();
        assert_eq!(framing.target(bounds), (Vector3::new(0., 0.9, 0.), 1.1));
    }
}
