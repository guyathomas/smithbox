//! Place a private camera. The user's viewport is never moved by a
//! capture, even if the tool is cancelled before readback finishes.
use super::*;
use sb_io::Vector3;
use sb_render::capture::CaptureOrbit;
use sb_settings::ViewportSettings;
use sb_viewport::{ViewportCamera, ViewportRect};

pub(super) fn number(c: &ToolCall, name: &str) -> ToolResult<Option<f32>> {
    c.number(name)
        .map(|v| {
            let value = v as f32;
            value.is_finite().then_some(value).ok_or_else(|| ToolError::new(format!("Give {name} as a finite number.")))
        })
        .transpose()
}
fn vector(c: &ToolCall, name: &str) -> ToolResult<Option<Vector3>> {
    c.trimmed(name)
        .map(|text| {
            let [x, y, z] = source::components::<3>(text)
                .filter(|p| p.iter().all(|n| n.is_finite()))
                .ok_or_else(|| ToolError::new(format!("'{text}' is not a valid {name}: give 'x, y, z'.")))?;
            Ok(Vector3::new(x, y, z))
        })
        .transpose()
}

#[derive(Default)]
pub(super) struct Orbit {
    position: Option<Vector3>,
    target: Option<Vector3>,
    yaw: Option<f32>,
    pitch: Option<f32>,
    distance: Option<f32>,
}
impl Orbit {
    pub(super) fn read(c: &ToolCall) -> ToolResult<Self> {
        Ok(Self {
            position: vector(c, "position")?,
            target: vector(c, "target")?,
            yaw: number(c, "yaw")?,
            pitch: number(c, "pitch")?,
            distance: number(c, "distance")?,
        })
    }
    pub fn specified(&self) -> bool {
        self.position.is_some()
            || self.target.is_some()
            || self.yaw.is_some()
            || self.pitch.is_some()
            || self.distance.is_some()
    }

    /// An unframed orbit needs the focus from the render thread. A queued
    /// camera move may be newer than the last published frame.
    pub(super) fn relative(&self, bounds: Option<BoundingBox>) -> Option<CaptureOrbit> {
        if bounds.is_some() || self.target.is_some() {
            return None;
        }
        (self.yaw.is_some() || self.pitch.is_some() || self.distance.is_some()).then_some(CaptureOrbit {
            yaw: self.yaw,
            pitch: self.pitch,
            distance: self.distance,
        })
    }

    /// True when this request supplies an absolute camera placement.
    pub(super) fn place(
        &self,
        camera: &mut ViewportCamera,
        size: [u32; 2],
        bounds: Option<BoundingBox>,
        settings: &ViewportSettings,
        editor: &str,
        detached: bool,
    ) -> ToolResult<bool> {
        camera.rect = ViewportRect::new(0, 0, size[0] as i32, size[1] as i32);
        if !self.specified() {
            // A mounted animation player already has the user's chosen
            // camera. Fit a detached player, or GPARAM's map, without
            // replacing its orientation with the orbit defaults.
            let player = matches!(editor, "animation" | "tae" | "lua" | ed_havok::bank::BEHAVIOR);
            if player && !detached {
                return Ok(false);
            }
            if player || editor == "gparam" {
                if let Some(bounds) = bounds {
                    camera.fit_box(bounds, settings);
                    return Ok(true);
                }
                return Ok(false);
            }
        }
        if let (Some(position), Some(target)) = (self.position, self.target) {
            let delta = target - position;
            let length = delta.length();
            if !length.is_finite() {
                return Err(ToolError::new("The camera position and target are too far apart."));
            }
            if length >= 0.0001 {
                let direction = delta / length;
                let yaw = direction.x.atan2(direction.z);
                let pitch = direction.y.clamp(-1., 1.).asin();
                let mut best = f32::NEG_INFINITY;
                let mut angles = Vector3::ZERO;
                for x in [pitch, -pitch] {
                    for y in [yaw, -yaw] {
                        let candidate = Vector3::new(x, y, 0.);
                        camera.transform.set_euler(candidate);
                        let forward = Vector3::UNIT_Z.transform(&camera.transform.rotation_matrix());
                        let dot = forward.dot(direction);
                        if dot > best {
                            best = dot;
                            angles = candidate;
                        }
                    }
                }
                camera.transform.set_euler(angles);
                camera.transform.position = position;
                camera.focus_distance = length;
                return Ok(true);
            }
            return Ok(false);
        }
        if bounds.is_none() && self.target.is_none() {
            return Ok(false);
        }
        let yaw = self.yaw.unwrap_or(35.);
        let pitch = self.pitch.unwrap_or(20.);
        camera.transform.set_euler(Vector3::new(pitch.to_radians(), yaw.to_radians(), 0.));
        if let Some(target) = self.target {
            camera.frame_position(target, self.distance.unwrap_or(10.), settings);
        } else if let Some(bounds) = bounds {
            if let Some(distance) = self.distance.filter(|n| *n > 0.) {
                camera.frame_position(bounds.center(), distance, settings);
            } else {
                camera.fit_box(bounds, settings);
            }
        }
        let p = camera.transform.position;
        if ![p.x, p.y, p.z, camera.focus_distance].into_iter().all(f32::is_finite) {
            return Err(ToolError::new("The requested camera position is outside the viewport's range."));
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_placement_points_forward_at_the_requested_target() {
        let settings = ViewportSettings::default();
        let mut camera = ViewportCamera::new(ViewportRect::new(0, 0, 512, 512), &settings);
        for position in [Vector3::new(4., 5., 6.), Vector3::new(-2., -1., 7.), Vector3::new(-3., 1., -3.)] {
            let target = Vector3::new(1., 0., 2.);
            let orbit = Orbit {
                position: Some(position),
                target: Some(target),
                distance: Some(99.),
                yaw: Some(89.),
                ..Default::default()
            };
            assert!(orbit.place(&mut camera, [640, 480], None, &settings, "map", false).unwrap());
            let forward = Vector3::UNIT_Z.transform(&camera.transform.rotation_matrix());
            assert_eq!(camera.transform.position, position);
            assert!(forward.dot((target - position).normalize()) > 0.9999);
        }
    }
    #[test]
    fn a_mounted_player_keeps_its_camera_and_a_detached_one_keeps_its_direction() {
        let settings = ViewportSettings::default();
        let mut camera = ViewportCamera::new(ViewportRect::new(0, 0, 512, 512), &settings);
        camera.transform.set_euler(Vector3::new(0.4, 0.83, 0.));
        camera.transform.position = Vector3::new(3., 6., 9.);
        let before = camera.transform;
        let bounds = Some(BoundingBox::around(Vector3::new(50., 5., 3.), Vector3::splat(2.)));
        assert!(!Orbit::default().place(&mut camera, [640, 480], None, &settings, "map", false).unwrap());
        for editor in ["animation", "tae", "lua", ed_havok::bank::BEHAVIOR] {
            assert!(!Orbit::default().place(&mut camera, [640, 480], bounds, &settings, editor, false).unwrap());
            assert_eq!(camera.transform.position, before.position);
            assert_eq!(camera.transform.euler(), before.euler());
        }
        for (editor, detached) in [("tae", true), ("gparam", false)] {
            camera.transform = before;
            assert!(Orbit::default().place(&mut camera, [640, 480], bounds, &settings, editor, detached).unwrap());
            assert_ne!(camera.transform.position, before.position);
            assert_eq!(camera.transform.euler(), before.euler());
        }
        assert!(Orbit { position: Some(Vector3::ZERO), ..Default::default() }.specified());
    }

    #[test]
    fn yaw_and_distance_orbit_the_current_focus_point() {
        let settings = ViewportSettings::default();
        let mut camera = ViewportCamera::new(ViewportRect::new(0, 0, 512, 512), &settings);
        let target = Vector3::new(7., 0., -3.);
        camera.frame_position(target, 10., &settings);
        let orbit = Orbit { pitch: Some(30.), yaw: Some(45.), distance: Some(8.), ..Default::default() };
        assert!(!orbit.place(&mut camera, [512, 512], None, &settings, "map", false).unwrap());
        assert!(orbit.relative(Some(BoundingBox::around(target, Vector3::UNIT_X))).is_none());
        orbit.relative(None).unwrap().place(&mut camera, &settings).unwrap();
        let forward = Vector3::UNIT_Z.transform(&camera.transform.rotation_matrix());
        assert!(forward.y < 0.);
        assert!((camera.transform.position + forward * 8.).distance(target) < 0.0001);
    }
}
